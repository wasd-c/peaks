//! Presentation-only watchlist. The backend already includes it in state.
//! Never expose the persistent account ID, provider identifiers, URLs,
//! arbitrary rank copy, detailed matches, or a mutation ticket.
use crate::product_match_contract::MatchGame;
use serde_json::Value;

const MAX_PLAYERS: usize = 100; // Bridge._load_database: list_followed(limit=100)

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rank {
    pub game: MatchGame,
    pub tier: usize,
    pub division: Option<&'static str>,
    pub rating: Option<u32>,
    pub leaderboard: Option<u32>,
}

#[cfg(feature = "product-read-ui")]
impl Rank {
    pub(crate) fn valorant(tier: u8) -> Option<Self> {
        let (tier, division) = match tier {
            0..=2 => (0, None),
            3..=26 => {
                let group = usize::from((tier - 3) / 3) + 1;
                (
                    if group >= 6 { group + 1 } else { group },
                    Some(["1", "2", "3"][usize::from((tier - 3) % 3)]),
                )
            }
            27 => (13, None),
            _ => return None,
        };
        Some(Rank {
            game: MatchGame::Valorant,
            tier,
            division,
            rating: None,
            leaderboard: None,
        })
    }
}

pub(crate) const TIERS: [[&str; 3]; 14] = [
    ["Unranked", "Non classé", "랭크 없음"],
    ["Iron", "Fer", "아이언"],
    ["Bronze", "Bronze", "브론즈"],
    ["Silver", "Argent", "실버"],
    ["Gold", "Or", "골드"],
    ["Platinum", "Platine", "플래티넘"],
    ["Emerald", "Émeraude", "에메랄드"],
    ["Diamond", "Diamant", "다이아몬드"],
    ["Ascendant", "Ascendant", "초월자"],
    ["Immortal", "Immortel", "불멸"],
    ["Master", "Maître", "마스터"],
    ["Grandmaster", "Grand maître", "그랜드마스터"],
    ["Challenger", "Challenger", "챌린저"],
    ["Radiant", "Radiant", "레디언트"],
];

#[derive(PartialEq)]
pub(crate) struct FollowedPlayer {
    #[cfg(feature="dev-vault")]
    pub recent:Vec<crate::product_bridge::MatchDetail>,
    pub label: String,
    pub region: Option<String>,
    pub games: Vec<MatchGame>,
    pub ranks: Vec<Rank>,
    pub primary_rank: Option<Rank>,
    pub peak_rank: Option<Rank>,
}

fn game(value: &Value) -> Option<MatchGame> {
    Some(match value.as_str()? {
        "VALORANT" => MatchGame::Valorant,
        "League of Legends" => MatchGame::League,
        "Teamfight Tactics" => MatchGame::Tft,
        _ => return None,
    })
}

pub(super) fn player_label(value: &Value) -> Option<&str> {
    bounded_riot_label(value.as_str()?)
}

pub(super) fn bounded_riot_label(value: &str) -> Option<&str> {
    // Older saved rows can have only the game name. Allow meaningful public
    // Unicode labels, but not raw links, steering controls, or multiline copy.
    let safe_part = |s: &str| {
        !s.trim().is_empty()
            && s.chars()
                .all(|c| safe_display_char(c) && !matches!(c, '<' | '>' | '/' | '\\' | ':' | '@'))
    };
    if value.len() > 256 || value.chars().count() > 72 || value.trim() != value {
        return None;
    }
    let mut parts = value.split('#');
    let player = parts.next()?;
    if safe_part(player) && parts.next().is_none_or(safe_part) && parts.next().is_none() {
        Some(value)
    } else {
        None
    }
}

pub(super) fn safe_display_char(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
            | '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}')
}

fn tier_index(tier: &str) -> Option<usize> {
    TIERS
        .iter()
        .position(|label| label[0].eq_ignore_ascii_case(tier))
}

fn division(game: MatchGame, raw: Option<&str>) -> Option<&'static str> {
    match (game, raw) {
        (MatchGame::Valorant, Some("1" | "I")) => Some("1"),
        (MatchGame::Valorant, Some("2" | "II")) => Some("2"),
        (MatchGame::Valorant, Some("3" | "III")) => Some("3"),
        (MatchGame::League | MatchGame::Tft, Some("1" | "I")) => Some("I"),
        (MatchGame::League | MatchGame::Tft, Some("2" | "II")) => Some("II"),
        (MatchGame::League | MatchGame::Tft, Some("3" | "III")) => Some("III"),
        (MatchGame::League | MatchGame::Tft, Some("4" | "IV")) => Some("IV"),
        _ => None,
    }
}

pub(crate) fn project_rank(row: &Value, games: &[MatchGame]) -> Option<Rank> {
    let game = game(&row["game"])?;
    if !games.contains(&game) {
        return None;
    }
    let tier = tier_index(row["tier"].as_str()?)?;
    let rating = row["rating"]
        .as_u64()
        .filter(|n| *n <= 1_000_000)
        .map(|n| n as u32);
    Some(Rank {
        game,
        tier,
        division: division(game, row["division"].as_str()),
        rating,
        leaderboard: None,
    })
}

/// B7 exposes a display label for a saved peak, and for some older
/// primary ranks. Parse a closed grammar for the explicitly declared game.
/// No unchecked backend text is emitted and no other queue is inferred.
pub(crate) fn legacy_rank(game: MatchGame, text: &Value, allow_board: bool) -> Option<Rank> {
    let raw = text.as_str()?;
    if raw.len() > 64 || raw.trim() != raw || raw.chars().any(|c| !safe_display_char(c)) {
        return None;
    }
    let (label, points) = raw
        .split_once(" · ")
        .map_or((raw, None), |(l, r)| (l, Some(r)));
    let mut words = label.split(' ');
    let tier = tier_index(words.next()?)?;
    let decoration = words.next();
    if words.next().is_some() {
        return None;
    }
    let (division, leaderboard) = match decoration {
        None => (None, None),
        Some(raw)
            if allow_board
                && game == MatchGame::Valorant
                && matches!(TIERS[tier][0], "Radiant" | "Immortal")
                && points.is_none()
                && raw.starts_with('#') =>
        {
            (
                None,
                Some(bounded_points(raw.strip_prefix('#')?).filter(|n| *n > 0)?),
            )
        }
        Some(raw) => (Some(division(game, Some(raw))?), None),
    };
    let rating = if let Some(points) = points {
        let suffix = if game == MatchGame::Valorant {
            " RR"
        } else {
            " LP"
        };
        Some(bounded_points(points.strip_suffix(suffix)?)?)
    } else {
        None
    };
    Some(Rank {
        game,
        tier,
        division,
        rating,
        leaderboard,
    })
}

fn bounded_points(raw: &str) -> Option<u32> {
    if !(1..=7).contains(&raw.len()) || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok().filter(|n| *n <= 1_000_000)
}

pub(super) fn project_ranks(row: &Value, games: &[MatchGame]) -> Vec<Rank> {
    let mut ranks = Vec::new();
    for candidate in row["ranks"]
        .as_array()
        .into_iter()
        .flatten()
        .take(3)
        .filter_map(|row| project_rank(row, games))
    {
        // Never borrow a single legacy label for another game's queue.
        if !ranks.iter().any(|old: &Rank| old.game == candidate.game) {
            ranks.push(candidate);
        }
    }
    ranks
}

pub(super) fn project_public_player(row: &Value) -> Option<FollowedPlayer> {
    let label = player_label(&row["riotId"])?;
    let region = row["region"].as_str().filter(|region| {
        (1..=12).contains(&region.len())
            && region
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    });
    let mut games = Vec::with_capacity(3);
    for candidate in std::iter::once(&row["game"])
        .chain(row["games"].as_array().into_iter().flatten().take(3))
        .filter_map(game)
    {
        if !games.contains(&candidate) {
            games.push(candidate);
        }
    }
    let ranks = project_ranks(row, &games);
    let (primary_rank, peak_rank) = if let Some(primary) = game(&row["game"]) {
        (
            ranks
                .iter()
                .find(|r| r.game == primary)
                .copied()
                .or_else(|| legacy_rank(primary, &row["currentRank"], false)),
            legacy_rank(primary, &row["peakRank"], true),
        )
    } else {
        (
            match ranks.as_slice() {
                [rank] => Some(*rank),
                _ => None,
            },
            None,
        )
    };
    Some(FollowedPlayer {
        #[cfg(feature="dev-vault")]
        recent:row["matches"].as_array().into_iter().flatten().take(60)
            .filter_map(|m|crate::product_bridge::MatchDetail::project(m.as_object()?).ok()).collect(),
        label: label.to_owned(),
        region: region.map(str::to_owned),
        games,
        ranks,
        primary_rank,
        peak_rank,
    })
}

/// None denotes unavailable/malformed. Some(empty) denotes a real empty list.
/// A malformed list must not be presented as an authoritative partial list.
pub(crate) fn project(state: &Value) -> Option<Vec<FollowedPlayer>> {
    let rows = state["followed"]
        .as_array()
        .filter(|rows| rows.len() <= MAX_PLAYERS)?;
    rows.iter()
        .map(|row| {
            (row["followed"] == true)
                .then(|| project_public_player(row))
                .flatten()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn peak_requires_a_known_game_and_does_not_accept_provider_copy() {
        let row = |peak: &str| json!({"riotId":"Example#EUW","game":"VALORANT","peakRank":peak});
        let valid = project_public_player(&row("Radiant #418")).unwrap();
        assert_eq!(valid.peak_rank.and_then(|r| r.leaderboard), Some(418));
        for value in [
            "look at this",
            "Radiant #418\n",
            "Radiant #0",
            "Immortal 2 · 32 LP",
            "Radiant #418 · 40 RR",
        ] {
            assert!(
                project_public_player(&row(value))
                    .unwrap()
                    .peak_rank
                    .is_none()
            );
        }
        assert!(
            project_public_player(&json!({"riotId":"Example#EUW","peakRank":"Radiant"}))
                .unwrap()
                .peak_rank
                .is_none()
        );
    }

    #[test]
    fn shows_only_explicit_public_fields_and_never_guesses_a_queue() {
        let rows = project(&json!({"followed":[{"id":"do-not-use","puuid":"do-not-use",
            "riotId":"플레이어#EUW","followed":true,"region":"EUW","games":["League of Legends","Teamfight Tactics"],
            "game":"League of Legends","currentRank":"looks like a rank",
            "ranks":[{"game":"League of Legends","tier":"diamond","division":"IV","rating":0},
                     {"game":"VALORANT","tier":"radiant","rating":99},
                     {"game":"Teamfight Tactics","tier":"gold","rating":false}]}]})).unwrap();
        assert_eq!(rows[0].label, "플레이어#EUW");
        assert_eq!(rows[0].region.as_deref(), Some("EUW"));
        assert_eq!(rows[0].games, [MatchGame::League, MatchGame::Tft]);
        assert_eq!(rows[0].ranks.len(), 2);
        assert_eq!(rows[0].ranks[0].rating, Some(0));
        assert_eq!(rows[0].ranks[1].rating, None);
    }

    #[test]
    fn distinguishes_no_list_and_rejects_malformed_rows_and_directional_controls() {
        assert!(project(&json!({"followed":[]})).unwrap().is_empty());
        for value in [
            json!({}),
            json!({"followed":null}),
            json!({"followed":[null]}),
            json!({"followed":vec![json!({});101]}),
        ] {
            assert!(project(&value).is_none());
        }
        for label in [
            "x#y#z",
            "name#",
            "https://x",
            "valid\nname",
            "Valid\u{202e}name",
            "a@b",
            " valid",
            "good\u{2066}name",
        ] {
            assert!(project(&json!({"followed":[{"riotId":label,"followed":true}]})).is_none());
        }
    }
}
