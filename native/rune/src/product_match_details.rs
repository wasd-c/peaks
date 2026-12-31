//! Identity-free players and personal rounds from a correlated match reply.
//! This is a leaf: the bridge gate owns freshness and account authorization.
//! A slot is only a displayed order in *this* report, never a player handle.
use crate::native_report_portrait::Agent;
use crate::product_match_contract::{MatchContractError, MatchField};
use serde_json::{Map, Value};

const MAX_TEAMS: usize = 20;
const MAX_PLAYERS: usize = 20;
const MAX_ROUNDS: usize = 128;
const MAX_ROUND_EVENTS: usize = 66;
const MAX_COUNTER: f64 = 100_000_000.0;

type Row = Map<String, Value>;
type Projected<T> = Result<T, MatchContractError>;

#[derive(Clone, Debug, PartialEq)]
pub struct AnonymousDetails {
    pub teams: MatchField<Vec<AnonymousTeam>>,
    pub timeline: MatchField<Vec<ValorantRound>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnonymousTeam {
    /// One-based position in the wire response; never a source team ID.
    pub slot: u8,
    pub score: MatchField<TeamScore>,
    pub won: MatchField<bool>,
    pub grouping: MatchField<TftGrouping>,
    pub players: MatchField<Vec<AnonymousPlayer>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TeamScore {
    Count(f64),
    Pair(u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TftGrouping {
    Duo,
    Unassigned,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnonymousPlayer {
    /// One-based global position, valid only within this report.
    pub slot: u8,
    #[cfg(feature="dev-vault")]
    pub display: Option<String>,
    pub hidden: bool,
    pub is_self: bool,
    #[cfg(feature = "dev-vault")]
    pub(crate) character: Option<crate::native_portrait_catalog::Id>,
    pub rank_tier: MatchField<u8>,
    pub valorant: Option<ValorantPresentation>,
    pub stats: MatchField<PlayerStats>,
    pub tft_board: MatchField<TftBoardSummary>,
}

/// Only bounded public character and numeric game metadata; no player handles.
#[derive(Clone, Debug, PartialEq)]
pub struct ValorantPresentation {
    pub agent: Option<Agent>,
    pub level: Option<u32>,
    pub current_tier: Option<u8>,
    pub peak_tier: Option<u8>,
    pub recent_stats: Option<ValorantStats>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerStats {
    Valorant(ValorantStats),
    League(LeagueStats),
    Tft(TftStats),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValorantStats {
    pub kda: Kda,
    pub performance_score: Option<u16>,
    pub combat_score: MatchField<f64>,
    pub damage: MatchField<f64>,
    pub rounds_played: MatchField<f64>,
    pub headshots: MatchField<f64>,
    pub bodyshots: MatchField<f64>,
    pub legshots: MatchField<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeagueStats {
    pub kda: Kda,
    pub damage: MatchField<f64>,
    pub gold: MatchField<f64>,
    pub minions: MatchField<f64>,
    pub vision: MatchField<f64>,
    pub level: MatchField<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TftStats {
    pub placement: MatchField<u8>,
    pub damage: MatchField<f64>,
    pub gold: MatchField<f64>,
    pub eliminations: MatchField<f64>,
    pub level: MatchField<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kda {
    pub kills: MatchField<f64>,
    pub deaths: MatchField<f64>,
    pub assists: MatchField<f64>,
}

/// Structural preview of the final board. Artwork needs separately validated
/// local catalogue resolution; wire strings are never treated as asset IDs.
#[derive(Clone, Debug, PartialEq)]
pub struct TftBoardSummary {
    pub set_number: MatchField<u16>,
    pub units: MatchField<Vec<TftUnitSummary>>,
    pub traits: MatchField<Vec<TftTraitSummary>>,
    pub augment_count: MatchField<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TftUnitSummary {
    #[cfg(feature = "dev-vault")]
    pub(crate) tile: Option<crate::daily_art::Tile>,
    #[cfg(feature = "dev-vault")]
    pub(crate) items: [Option<crate::daily_art::Tile>; 6],
    pub stars: u8,
    pub item_count: MatchField<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TftTraitSummary {
    #[cfg(feature = "dev-vault")]
    pub(crate) tile: Option<crate::daily_art::Tile>,
    pub units: u8,
    pub tier: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValorantRound {
    pub won: MatchField<bool>,
    pub events: Vec<RoundEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundEvent {
    Kill,
    Headshot,
    Plant,
    Defuse,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Game {
    Valorant,
    League,
    Tft,
}

pub(crate) fn project(row: &Row) -> Projected<AnonymousDetails> {
    let game = match row.get("game").and_then(Value::as_str) {
        Some("VALORANT") => Game::Valorant,
        Some("League of Legends") => Game::League,
        Some("Teamfight Tactics") => Game::Tft,
        _ => {
            return Ok(AnonymousDetails {
                teams: MatchField::Missing,
                timeline: MatchField::Missing,
            });
        }
    };
    let ffa = bool_field(row, "freeForAll")? == MatchField::Value(true);
    let duos =
        game == Game::Tft && !ffa && row.get("teamMode").and_then(Value::as_str) == Some("duos");
    let teams = project_teams(row, game, duos)?;
    let timeline = if game == Game::Valorant && !ffa {
        list_field(row, "roundTimeline", MAX_ROUNDS, project_round)?
    } else {
        MatchField::Missing
    };
    Ok(AnonymousDetails { teams, timeline })
}

fn project_teams(row: &Row, game: Game, duos: bool) -> Projected<MatchField<Vec<AnonymousTeam>>> {
    let mut slot = 0;
    let mut owner_markers = 0;
    let mut team_slot = 0;
    let mut teams = list_field(row, "teams", MAX_TEAMS, |raw| {
        let row = object(raw)?;
        team_slot += 1;
        let players = list_field(row, "players", MAX_PLAYERS, |raw| {
            let row = object(raw)?;
            slot += 1;
            if slot > MAX_PLAYERS {
                return invalid();
            }
            let hidden = bool_field(row, "hidden")? == MatchField::Value(true);
            let owner = bool_field(row, "self")? == MatchField::Value(true);
            owner_markers += usize::from(owner);
            Ok(AnonymousPlayer {
                slot: slot as u8,
                #[cfg(feature="dev-vault")]
                display:if hidden{None}else{crate::product_watchlist::player_label(&raw["dailyName"]).map(str::to_owned)},
                hidden,
                is_self: owner && !hidden,
                #[cfg(feature = "dev-vault")]
                character: if !hidden {
                    use crate::native_portrait_catalog as catalog;
                    let kind = match game {
                        Game::Valorant => Some(catalog::Game::Valorant),
                        Game::League => Some(catalog::Game::League),
                        _ => None,
                    };
                    kind.and_then(|kind| {
                        let name = row.get("agent")?.as_str()?;
                        if name.is_empty() || name.len() > 64 {
                            return None;
                        }
                        catalog::Id::from_history(kind, name)
                    })
                } else {
                    None
                },
                rank_tier: if game == Game::Valorant && !hidden {
                    field(row, "rankTier", |value| Ok(integer(value, 0, 27)? as u8))?
                } else {
                    MatchField::Missing
                },
                valorant: (game == Game::Valorant && !hidden).then(|| valorant_presentation(row)),
                stats: if hidden {
                    MatchField::Missing
                } else {
                    field(row, "stats", |v| project_stats(object(v)?, game))?
                },
                tft_board: if game == Game::Tft && !hidden {
                    field(row, "composition", |v| project_board(object(v)?))?
                } else {
                    MatchField::Missing
                },
            })
        })?;
        let grouping = if duos {
            match row.get("grouping") {
                None => MatchField::Missing,
                Some(Value::Null) => MatchField::Null,
                Some(grouping) => match grouping.as_str() {
                    Some("duo") if matches!(&players, MatchField::Value(players) if players.len() == 2) => {
                        MatchField::Value(TftGrouping::Duo)
                    }
                    Some("duo") => MatchField::Missing,
                    Some("unassigned") => MatchField::Value(TftGrouping::Unassigned),
                    _ => return invalid(),
                },
            }
        } else {
            MatchField::Missing
        };
        Ok(AnonymousTeam {
            slot: team_slot,
            score: team_score(row)?,
            won: bool_field(row, "won")?,
            grouping,
            players,
        })
    })?;
    if owner_markers != 1
        && let MatchField::Value(teams) = &mut teams
    {
        for team in teams {
            if let MatchField::Value(players) = &mut team.players {
                for player in players {
                    player.is_self = false;
                }
            }
        }
    }
    Ok(teams)
}

fn team_score(row: &Row) -> Projected<MatchField<TeamScore>> {
    match row.get("score") {
        None => Ok(MatchField::Missing),
        Some(Value::Null) => Ok(MatchField::Null),
        Some(Value::String(value)) => {
            fn parse_count(value: &str) -> Option<u32> {
                let value = value.trim();
                if value.is_empty() || value.len() > 9 || !value.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                value.parse().ok().filter(|n| *n <= MAX_COUNTER as u32)
            }
            // Legacy string scores may be arbitrary labels. Never retain them.
            let value = value.trim();
            let score = parse_count(value)
                .map(|count| TeamScore::Count(f64::from(count)))
                .or_else(|| {
                    let (left, right) = value.split_once([':', '-'])?;
                    Some(TeamScore::Pair(parse_count(left)?, parse_count(right)?))
                });
            Ok(score.map_or(MatchField::Missing, MatchField::Value))
        }
        Some(value) => counter(value).map(|n| MatchField::Value(TeamScore::Count(n))),
    }
}

fn valorant_presentation(row: &Row) -> ValorantPresentation {
    let optional = |key, max| row.get(key).and_then(|v| integer(v, 0, max).ok());
    // The existing bridge marks these as recent histories calculated from
    // authenticated client data. Other scopes/sources are not comparable.
    let recent_stats = row
        .get("overallStats")
        .and_then(Value::as_object)
        .filter(|v| {
            v.get("scope").and_then(Value::as_str) == Some("recent")
                && v.get("source").and_then(Value::as_str) == Some("authenticated-client-history")
                && v.get("matchesPlayed")
                    .is_some_and(|count| integer(count, 1, 5).is_ok())
        })
        .and_then(|v| match project_stats(v, Game::Valorant).ok()? {
            PlayerStats::Valorant(stats) => Some(stats),
            _ => None,
        });
    ValorantPresentation {
        agent: row
            .get("agent")
            .and_then(Value::as_str)
            .and_then(Agent::resolve),
        level: optional("accountLevel", 100_000).map(|n| n as u32),
        current_tier: optional("currentRankTier", 27).map(|n| n as u8),
        peak_tier: optional("peakRankTier", 27).map(|n| n as u8),
        recent_stats,
    }
}

fn project_stats(row: &Row, game: Game) -> Projected<PlayerStats> {
    let n = |key| field(row, key, counter);
    let kda = || -> Projected<Kda> {
        Ok(Kda {
            kills: n("kills")?,
            deaths: n("deaths")?,
            assists: n("assists")?,
        })
    };
    Ok(match game {
        Game::Valorant => PlayerStats::Valorant(ValorantStats {
            kda: kda()?,
            performance_score:row.get("performanceScore").and_then(Value::as_f64).filter(|n|(0.0..=500.0).contains(n)).map(|n|n.round() as u16),
            combat_score: n("combatScore")?,
            damage: n("damage")?,
            rounds_played: n("roundsPlayed")?,
            headshots: n("headshots")?,
            bodyshots: n("bodyshots")?,
            legshots: n("legshots")?,
        }),
        Game::League => PlayerStats::League(LeagueStats {
            kda: kda()?,
            damage: n("damage")?,
            gold: n("gold")?,
            minions: n("minions")?,
            vision: n("vision")?,
            level: n("level")?,
        }),
        Game::Tft => PlayerStats::Tft(TftStats {
            // The producer transports a numeric value before it knows the
            // final placement. Zero/partial values do not erase other stats.
            placement: match n("placement")? {
                MatchField::Value(n) if n.fract() == 0.0 && (1.0..=8.0).contains(&n) => {
                    MatchField::Value(n as u8)
                }
                MatchField::Null => MatchField::Null,
                _ => MatchField::Missing,
            },
            damage: n("damage")?,
            gold: n("gold")?,
            eliminations: n("playersEliminated")?,
            level: n("level")?,
        }),
    })
}

fn counter(value: &Value) -> Projected<f64> {
    value
        .as_f64()
        .filter(|n| (0.0..=MAX_COUNTER).contains(n))
        .ok_or(MatchContractError::InvalidShape)
}
fn integer(value: &Value, low: u64, high: u64) -> Projected<u64> {
    value
        .as_u64()
        .filter(|n| (low..=high).contains(n))
        .ok_or(MatchContractError::InvalidShape)
}

fn project_board(row: &Row) -> Projected<TftBoardSummary> {
    #[cfg(feature = "dev-vault")]
    let tile = |kind: &str, v: &Value| {
        crate::daily_art::Tile::resolve(
            kind,
            v.as_str()?,
            row.get("setNumber")
                .and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok()),
        )
    };
    Ok(TftBoardSummary {
        set_number: field(row, "setNumber", |v| Ok(integer(v, 1, 1000)? as u16))?,
        units: list_field(row, "units", 32, |v| {
            let unit = object(v)?;
            Ok(TftUnitSummary {
                #[cfg(feature = "dev-vault")]
                tile: unit.get("id").and_then(|v| tile("champion", v)),
                #[cfg(feature = "dev-vault")]
                items: std::array::from_fn(|i| tile("item", unit.get("items")?.get(i)?)),
                stars: integer(required(unit, "stars")?, 1, 4)? as u8,
                item_count: field(unit, "items", |v| string_count(v, 6))?,
            })
        })?,
        traits: list_field(row, "traits", 32, |v| {
            let trait_row = object(v)?;
            Ok(TftTraitSummary {
                #[cfg(feature = "dev-vault")]
                tile: trait_row.get("id").and_then(|v| tile("trait", v)),
                units: integer(required(trait_row, "count")?, 0, 32)? as u8,
                tier: integer(required(trait_row, "tier")?, 0, 10)? as u8,
            })
        })?,
        augment_count: field(row, "augments", |v| string_count(v, 8))?,
    })
}

fn string_count(value: &Value, max: usize) -> Projected<usize> {
    let strings = array(value, max)?;
    if !strings.iter().all(Value::is_string) {
        return invalid();
    }
    Ok(strings.len())
}

fn project_round(raw: &Value) -> Projected<ValorantRound> {
    let row = object(raw)?;
    let events = array(required(row, "events")?, MAX_ROUND_EVENTS)?
        .iter()
        .map(|event| match event.as_str() {
            Some("kill") => Ok(RoundEvent::Kill),
            Some("headshot") => Ok(RoundEvent::Headshot),
            Some("plant") => Ok(RoundEvent::Plant),
            Some("defuse") => Ok(RoundEvent::Defuse),
            _ => invalid(),
        })
        .collect::<Projected<Vec<_>>>()?;
    Ok(ValorantRound {
        won: bool_field(row, "won")?,
        events,
    })
}

fn invalid<T>() -> Projected<T> {
    Err(MatchContractError::InvalidShape)
}
fn object(v: &Value) -> Projected<&Row> {
    v.as_object().ok_or(MatchContractError::InvalidShape)
}
fn required<'a>(row: &'a Row, key: &str) -> Projected<&'a Value> {
    row.get(key).ok_or(MatchContractError::InvalidShape)
}
fn array(v: &Value, max: usize) -> Projected<&[Value]> {
    v.as_array()
        .filter(|values| values.len() <= max)
        .map(Vec::as_slice)
        .ok_or(MatchContractError::InvalidShape)
}
fn bool_field(row: &Row, key: &str) -> Projected<MatchField<bool>> {
    field(row, key, |v| {
        v.as_bool().ok_or(MatchContractError::InvalidShape)
    })
}
fn field<T>(
    row: &Row,
    key: &str,
    f: impl FnOnce(&Value) -> Projected<T>,
) -> Projected<MatchField<T>> {
    match row.get(key) {
        None => Ok(MatchField::Missing),
        Some(Value::Null) => Ok(MatchField::Null),
        Some(v) => f(v).map(MatchField::Value),
    }
}
fn list_field<T>(
    row: &Row,
    key: &str,
    limit: usize,
    f: impl FnMut(&Value) -> Projected<T>,
) -> Projected<MatchField<Vec<T>>> {
    field(row, key, |v| array(v, limit)?.iter().map(f).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ABYSS: &str = include_str!("../fixtures/valorant-abyss-report.json");
    const HISTORY: &str = include_str!("../fixtures/player-history.json");

    fn field_value<T>(field: &MatchField<T>) -> &T {
        match field {
            MatchField::Value(value) => value,
            _ => panic!("missing requested synthetic field"),
        }
    }

    fn details(value: &Value) -> Projected<AnonymousDetails> {
        project(value.as_object().unwrap())
    }

    #[test]
    fn abyss_team_and_player_order_is_stable_without_inventing_a_timeline() {
        let baseline: Value = serde_json::from_str(ABYSS).unwrap();
        let data = details(&baseline).unwrap();
        let teams = field_value(&data.teams);
        assert_eq!(teams.len(), 2);
        assert_eq!(teams[0].score, MatchField::Value(TeamScore::Count(13.0)));
        assert_eq!(teams[1].score, MatchField::Value(TeamScore::Count(8.0)));
        assert_eq!(teams[0].won, MatchField::Value(true));
        assert_eq!(teams[1].won, MatchField::Value(false));
        let slots: Vec<_> = teams
            .iter()
            .flat_map(|team| field_value(&team.players))
            .map(|p| p.slot)
            .collect();
        assert_eq!(slots, (1..=10).collect::<Vec<_>>());
        let local: Vec<_> = teams
            .iter()
            .flat_map(|team| field_value(&team.players))
            .filter(|p| p.is_self)
            .collect();
        assert_eq!(local.len(), 1);
        let PlayerStats::Valorant(stats) = field_value(&local[0].stats) else {
            panic!("wrong game")
        };
        assert_eq!(stats.kda.kills, MatchField::Value(24.0));
        assert_eq!(stats.kda.deaths, MatchField::Value(13.0));
        assert_eq!(stats.kda.assists, MatchField::Value(6.0));
        assert_eq!(data.timeline, MatchField::Missing);
    }

    #[test]
    fn partial_rounds_preserve_position_event_order_and_unknown_outcomes() {
        let baseline = json!({"game":"VALORANT","teams":null,"roundTimeline":[
            {"won":true,"events":["plant","headshot","kill"]},
            {"won":null,"events":["defuse"]},
            {"events":[]},
            {"won":false,"events":[]},
        ]});
        let data = details(&baseline).unwrap();
        assert_eq!(data.teams, MatchField::Null);
        let rounds = field_value(&data.timeline);
        assert_eq!(
            rounds.iter().map(|r| r.won).collect::<Vec<_>>(),
            vec![
                MatchField::Value(true),
                MatchField::Null,
                MatchField::Missing,
                MatchField::Value(false)
            ]
        );
        assert_eq!(
            rounds[0].events,
            [RoundEvent::Plant, RoundEvent::Headshot, RoundEvent::Kill]
        );
        assert_eq!(rounds[1].events, [RoundEvent::Defuse]);
        assert!(rounds[2].events.is_empty());
        assert_eq!(
            details(&json!({"game":"VALORANT","roundTimeline":null}))
                .unwrap()
                .timeline,
            MatchField::Null
        );
        assert_eq!(
            details(&json!({"game":"VALORANT","roundTimeline":[]}))
                .unwrap()
                .timeline,
            MatchField::Value(Vec::new())
        );
    }

    #[test]
    fn all_three_history_games_keep_only_their_own_stats() {
        let history: Vec<Value> = serde_json::from_str(HISTORY).unwrap();
        let mut game_counts = [0; 3];
        for report in history {
            let data = details(&report).unwrap();
            let players = field_value(&data.teams)
                .iter()
                .flat_map(|t| field_value(&t.players));
            for player in players {
                if let MatchField::Value(stats) = &player.stats {
                    match stats {
                        PlayerStats::Valorant(_) => game_counts[0] += 1,
                        PlayerStats::League(league) => {
                            assert!(matches!(league.minions, MatchField::Value(_)));
                            game_counts[1] += 1;
                        }
                        PlayerStats::Tft(tft) => {
                            assert!(matches!(tft.placement, MatchField::Value(1..=8)));
                            game_counts[2] += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(game_counts, [30, 3, 3]);
    }

    #[cfg(feature = "dev-vault")]
    #[test]
    fn catalogue_resolves_saved_characters_and_final_board() {
        use crate::product_read_view::Locale;
        let rows = if let Ok(path) = std::env::var("PEAKS_CATALOGUE_FIXTURE") {
            serde_json::from_slice::<Vec<Value>>(&std::fs::read(path).unwrap()).unwrap()
        } else {
            vec![
                json!({"game":"League of Legends","teams":[{"players":[{"self":true,"agent":"17"}]}]}),
                json!({"game":"VALORANT","teams":[{"players":[{"self":true,"agent":"Waylay"}]}]}),
                json!({"game":"Teamfight Tactics","teams":[{"players":[{"self":true,"composition":{"setNumber":18,"units":[{"id":"DA_18_Elise","stars":3,"items":["DA_WarmogsArmor"]}],"traits":[{"id":"DA_18_Defender","count":2,"tier":1}]}}]}]}),
            ]
        };
        let mut counts = [0usize; 7];
        let mut missing = std::collections::BTreeSet::new();
        for row in rows {
            let data = details(&row).unwrap();
            let player = &field_value(&field_value(&data.teams)[0].players)[0];
            if row["game"] == "Teamfight Tactics" {
                let board = field_value(&player.tft_board);
                counts[0] += 1;
                for (i, u) in field_value(&board.units).iter().enumerate() {
                    counts[1] += 1;
                    if u.tile.and_then(|t| t.art).is_some() {
                        counts[2] += 1;
                    } else {
                        missing.insert(
                            row["teams"][0]["players"][0]["composition"]["units"][i]["id"]
                                .to_string(),
                        );
                    }
                    if let MatchField::Value(n) = u.item_count {
                        counts[3] += n;
                    }
                    counts[4] += u.items.iter().flatten().filter(|t| t.art.is_some()).count();
                }
                assert!(crate::daily_art::strip(Locale::Fr, board, |_| None, Some(416.),"test").is_some());
            } else {
                if row["teams"][0]["players"][0]["agent"] == "Agent unavailable" {
                    assert!(player.character.is_none());
                    continue;
                }
                counts[5] += 1;
                if player.character.is_some() {
                    counts[6] += 1;
                } else {
                    missing.insert(row["teams"][0]["players"][0]["agent"].to_string());
                }
            }
        }
        eprintln!("Catalog coverage {counts:?}, unknown game assets {missing:?}");
        assert_eq!(counts[1], counts[2]);
        assert_eq!(counts[5], counts[6]);
        assert!(counts[4] > 0);
    }

    #[test]
    fn double_up_and_tft_board_have_structure_but_no_raw_art_keys() {
        let data = details(&json!({"game":"Teamfight Tactics","teamMode":"duos","teams":[
            {"grouping":"duo","name":"never-retain","players":[
                {"self":true,"composition":{"setNumber":17,
                    "units":[{"id":"never-retain","stars":3,"items":["never-retain"]}, {"id":"never-retain","stars":1,"items":[]}],
                    "traits":[{"id":"never-retain","count":3,"tier":0}],"augments":["never-retain"]},
                    "stats":{"placement":2,"gold":0,"level":null}},
                {"name":"never-retain"}]},
            {"grouping":"duo","players":[{"name":"never-retain"}]},
            {"grouping":"unassigned","players":[]}
        ]})).unwrap();
        let teams = field_value(&data.teams);
        assert_eq!(teams[0].grouping, MatchField::Value(TftGrouping::Duo));
        assert_eq!(teams[1].grouping, MatchField::Missing);
        assert_eq!(
            teams[2].grouping,
            MatchField::Value(TftGrouping::Unassigned)
        );
        let player = &field_value(&teams[0].players)[0];
        let PlayerStats::Tft(stats) = field_value(&player.stats) else {
            panic!("wrong game")
        };
        assert_eq!(stats.gold, MatchField::Value(0.0));
        assert_eq!(stats.level, MatchField::Null);
        assert_eq!(stats.damage, MatchField::Missing);
        let board = field_value(&player.tft_board);
        assert_eq!(board.set_number, MatchField::Value(17));
        assert_eq!(
            field_value(&board.units)[0],
            TftUnitSummary {
                #[cfg(feature = "dev-vault")]
                tile: None,
                #[cfg(feature = "dev-vault")]
                items: [None; 6],
                stars: 3,
                item_count: MatchField::Value(1)
            }
        );
        assert_eq!(
            field_value(&board.units)[1],
            TftUnitSummary {
                #[cfg(feature = "dev-vault")]
                tile: None,
                #[cfg(feature = "dev-vault")]
                items: [None; 6],
                stars: 1,
                item_count: MatchField::Value(0)
            }
        );
        assert_eq!(
            field_value(&board.traits)[0],
            TftTraitSummary {
                #[cfg(feature = "dev-vault")]
                tile: None,
                units: 3,
                tier: 0
            }
        );
        assert_eq!(board.augment_count, MatchField::Value(1));
        assert!(!format!("{data:?}").contains("never-retain"));
    }

    #[test]
    fn nonterminal_numeric_tft_placements_do_not_drop_the_board_or_other_counters() {
        let data = details(&json!({"game":"Teamfight Tactics","teams":[{"players":[
            {"stats":{"placement":0,"gold":0},"composition":{"setNumber":17}},
            {"stats":{"placement":3.5,"gold":7}},
            {"stats":{"placement":9}},
            {"stats":{"placement":null}},
            {"stats":{"placement":8}}
        ]}]}))
        .unwrap();
        let players = field_value(&field_value(&data.teams)[0].players);
        let stats: Vec<_> = players
            .iter()
            .map(|player| {
                let PlayerStats::Tft(stats) = field_value(&player.stats) else {
                    panic!("TFT stats required")
                };
                stats
            })
            .collect();
        assert_eq!(
            field_value(&players[0].tft_board).set_number,
            MatchField::Value(17)
        );
        assert_eq!(stats[0].gold, MatchField::Value(0.0));
        assert_eq!(stats[1].gold, MatchField::Value(7.0));
        assert_eq!(
            stats
                .iter()
                .map(|stats| stats.placement)
                .collect::<Vec<_>>(),
            [
                MatchField::Missing,
                MatchField::Missing,
                MatchField::Missing,
                MatchField::Null,
                MatchField::Value(8),
            ]
        );
    }

    #[test]
    fn hidden_or_ambiguous_self_cannot_be_an_identity_or_highlight() {
        let data = details(&json!({"game":"VALORANT","teams":[{"name":"never-retain","score":"never-retain","players":[
            {"name":"never-retain","riotId":"never-retain","puuid":"never-retain","rankTier":10,
                "hidden":true,"self":true,"stats":{"kills":12345}},
            {"name":"never-retain","self":true,"stats":{"kills":0,"deaths":null}}
        ]}],"roundTimeline":[{"won":true,"events":["kill"],"puuid":"never-retain"}]})).unwrap();
        let teams = field_value(&data.teams);
        assert_eq!(teams[0].score, MatchField::Missing);
        let players = field_value(&teams[0].players);
        assert!(players[0].hidden);
        assert_eq!(players[0].stats, MatchField::Missing);
        assert_eq!(players[0].rank_tier, MatchField::Missing);
        assert!(!players.iter().any(|p| p.is_self));
        let PlayerStats::Valorant(stats) = field_value(&players[1].stats) else {
            panic!("wrong game")
        };
        assert_eq!(stats.kda.kills, MatchField::Value(0.0));
        assert_eq!(stats.kda.deaths, MatchField::Null);
        assert_eq!(stats.kda.assists, MatchField::Missing);
        let display = format!("{data:?}");
        assert!(!display.contains("never-retain"));
        assert!(!display.contains("12345"));
    }

    #[test]
    fn cross_game_and_free_for_all_never_surface_stale_rounds() {
        for fixture in [
            json!({"game":"League of Legends","teamMode":"duos","teams":[{"grouping":"duo","players":[{},{}]}],
                "roundTimeline":[{"won":true,"events":["kill"]}]}),
            json!({"game":"VALORANT","freeForAll":true,"roundTimeline":[{"won":true,"events":["kill"]}]}),
            json!({"game":"stale","teams":[{"players":[{"stats":{"kills":2}}]}],"roundTimeline":[{"won":true,"events":["kill"]}]}),
        ] {
            let data = details(&fixture).unwrap();
            assert_eq!(data.timeline, MatchField::Missing);
            if let MatchField::Value(teams) = data.teams {
                assert!(
                    teams
                        .iter()
                        .all(|team| team.grouping == MatchField::Missing)
                );
            }
        }
    }

    #[test]
    fn protocol_bounds_are_exact_and_malformed_shapes_fail_without_partial_projection() {
        let full = json!({"game":"VALORANT","teams":vec![json!({"players":[{}]});20],
            "roundTimeline":vec![json!({"won":null,"events":vec!["kill";66]});128]});
        let exact = details(&full).unwrap();
        assert_eq!(field_value(&exact.teams).len(), 20);
        assert_eq!(field_value(&exact.timeline).len(), 128);
        for fixture in [
            json!({"game":"VALORANT","teams":vec![json!({"players":[]});21]}),
            json!({"game":"VALORANT","teams":[{"players":vec![json!({});15]}, {"players":vec![json!({});6]}]}),
            json!({"game":"VALORANT","teams":[{"players":[{"hidden":"false"}]}]}),
            json!({"game":"VALORANT","teams":[{"players":[{"stats":{"kills":false}}]}]}),
            json!({"game":"VALORANT","roundTimeline":vec![json!({"events":[]});129]}),
            json!({"game":"VALORANT","roundTimeline":[{"events":vec!["kill";67]}]}),
            json!({"game":"VALORANT","roundTimeline":[{"won":1,"events":[]}]}),
            json!({"game":"VALORANT","roundTimeline":[{"events":["kill"]},{"events":["unknown"]}]}),
            json!({"game":"VALORANT","roundTimeline":[{"won":false}]}),
            json!({"game":"Teamfight Tactics","teams":[{"players":[{"stats":{"placement":false}}]}]}),
            json!({"game":"Teamfight Tactics","teams":[{"players":[{"composition":{"units":[{"stars":5}]}}]}]}),
        ] {
            assert_eq!(details(&fixture), Err(MatchContractError::InvalidShape));
        }
    }
}
