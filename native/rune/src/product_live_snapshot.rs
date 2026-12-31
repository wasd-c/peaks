//! Last live match received in an authorized state ACK, never a polling command.
//! Projects only source-verified layouts, ordinals and current counters.
use crate::native_match_view::{CombatMetrics, LiveFormat};
use serde_json::{Map, Value};

#[derive(Default)]
pub(crate) enum LiveState {
    #[default]
    Unavailable,
    Empty,
    #[cfg(feature = "daily")]
    Waiting,
    Ready(Board),
    #[cfg(feature = "daily")]
    Lobby(Board),
}

pub(crate) struct Board {
    #[cfg(feature = "daily")]
    pub phase: &'static str,
    #[cfg(feature = "daily")]
    pub party: [Option<u32>; 2],
    #[cfg(feature = "daily")]
    pub mode: Option<String>,
    #[cfg(feature = "daily")]
    pub elapsed: Option<String>,
    pub format: LiveFormat,
    pub map: Option<&'static str>,
    pub stale: bool,
    pub teams: Vec<Team>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TeamKind {
    Team,
    Standings,
    Duo(u8),
    Unassigned,
}

pub(crate) struct Team {
    pub kind: TeamKind,
    pub score: Option<u16>,
    pub players: Vec<Player>,
}

pub(crate) struct Player {
    pub number: u8,
    pub own: bool,
    #[cfg(feature = "dev-vault")]
    pub display: Option<String>,
    #[cfg(feature = "dev-vault")]
    pub character: Option<crate::native_portrait_catalog::Id>,
    pub hidden: bool,
    pub stats: Stats,
    #[cfg(feature = "daily")]
    pub profile: Option<Profile>,
}

#[cfg(feature = "daily")]
pub(crate) struct Profile {
    pub ranks: [Option<crate::product_watchlist::Rank>; 2],
    pub party: Option<u8>,
    pub level: Option<u32>,
    pub ready: Option<bool>,
    pub leader: bool,
    pub loading: bool,
    pub games: Option<u32>,
    pub history: Stats,
}

#[cfg(feature = "daily")]
impl Profile {
    fn project(format: LiveFormat, p: &Value, row: &Object) -> Self {
        use crate::product_watchlist::{Rank, legacy_rank};
        let rank = |tier: &str, name: &str| {
            if format == LiveFormat::Valorant
                && let Some(t) = count(row, tier, 0, 27)
                && (tier != "rankTier" || t != 0)
            {
                return Rank::valorant(t as u8);
            }
            legacy_rank(game(format), &p[name], true)
        };
        let current = rank("currentRankTier", "currentRank").or_else(|| rank("rankTier", "rank"));
        Self {
            ranks: [current, rank("peakRankTier", "peakRank")],
            // Only the bridge's per-match party ordinal is displayable.
            party: p["partyId"].as_str().and_then(|id| id.strip_prefix("party-"))
                .and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=20).contains(n)),
            level: count(row, "accountLevel", 1, 100_000),
            ready: p["ready"].as_bool(),
            leader: p["leader"] == true,
            loading: p["statsLoading"] == true,
            games: p["overallStats"]
                .as_object()
                .and_then(|s| count(s, "matchesPlayed", 1, 100_000)),
            history: Stats::project(format, row.get("overallStats")),
        }
    }
}

#[cfg(feature = "daily")]
fn game(format: LiveFormat) -> crate::product_bridge::MatchGame {
    use crate::product_bridge::MatchGame;
    match format {
        LiveFormat::Valorant => MatchGame::Valorant,
        LiveFormat::League => MatchGame::League,
        LiveFormat::Tft => MatchGame::Tft,
    }
}

#[cfg(feature = "daily")]
fn elapsed(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let (minutes, seconds) = text.split_once(':')?;
    (matches!(minutes.len(), 1..=4)
        && seconds.len() == 2
        && minutes
            .bytes()
            .chain(seconds.bytes())
            .all(|c| c.is_ascii_digit())
        && seconds < "60")
        .then(|| text.to_owned())
}

#[derive(Default)]
pub(crate) enum Stats {
    #[default]
    Missing,
    Valorant(CombatMetrics),
    League {
        kda: [Option<f64>; 3],
        level: Option<u32>,
        cs: Option<u32>,
        gold: Option<u32>,
    },
    Tft {
        standing: Option<u32>,
        health: Option<f64>,
        units: Option<u32>,
    },
}

const VALORANT_MAPS: [&str; 14] = [
    "Abyss", "Ascent", "Bind", "Breeze", "Corrode", "Fracture", "Haven", "Icebox", "Lotus",
    "Pearl", "Split", "Sunset", "District", "Piazza",
];
const LEAGUE_MAPS: [&str; 2] = ["Summoner's Rift", "Howling Abyss"];

type Object = Map<String, Value>;

fn counter(raw: &Object, key: &str, max: f64) -> Option<f64> {
    raw.get(key)?.as_f64().filter(|n| (0. ..=max).contains(n))
}

fn count(raw: &Object, key: &str, min: u32, max: u32) -> Option<u32> {
    let value = u32::try_from(raw.get(key)?.as_u64()?).ok()?;
    (min..=max).contains(&value).then_some(value)
}

fn flag(raw: &Object, key: &str) -> Option<bool> {
    match raw.get(key) {
        None | Some(Value::Null) => Some(false),
        Some(value) => value.as_bool(),
    }
}

impl Stats {
    fn project(format: LiveFormat, raw: Option<&Value>) -> Self {
        let Some(raw) = raw.and_then(Value::as_object) else {
            return Self::Missing;
        };
        let metric = |key| counter(raw, key, 100_000_000.);
        let kda = [metric("kills"), metric("deaths"), metric("assists")];
        match format {
            LiveFormat::Valorant => Self::Valorant(CombatMetrics {
                kills: kda[0],
                deaths: kda[1],
                assists: kda[2],
                combat_score: metric("combatScore"),
                damage: metric("damage"),
                rounds: metric("roundsPlayed"),
                headshots: metric("headshots"),
                bodyshots: metric("bodyshots"),
                legshots: metric("legshots"),
            }),
            LiveFormat::League => Self::League {
                kda,
                level: count(raw, "level", 0, 100),
                cs: count(raw, "minions", 0, 100_000_000),
                gold: count(raw, "gold", 0, 100_000_000),
            },
            LiveFormat::Tft => Self::Tft {
                // Current standings are not final placement. They can be unknown even
                // when another field (including an actual zero HP) is already known.
                standing: count(raw, "standing", 1, 32),
                health: counter(raw, "health", 1_000.),
                units: count(raw, "boardUnits", 0, 64),
            },
        }
    }

    pub fn valorant_present(&self) -> bool {
        let Self::Valorant(stats) = self else {
            return false;
        };
        [stats.kills, stats.deaths, stats.assists]
            .into_iter()
            .any(|n| n.is_some())
            || (stats.rounds.is_some_and(|n| n > 0.)
                && (stats.combat_score.is_some() || stats.damage.is_some()))
            || matches!((stats.headshots, stats.bodyshots, stats.legshots),
                (Some(h), Some(b), Some(l)) if h + b + l > 0.)
    }
}

fn score(value: &Value) -> Option<u16> {
    let score = value.as_f64().or_else(|| {
        let text = value.as_str()?;
        if !(1..=4).contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse::<u16>().ok().map(f64::from)
    })?;
    ((0. ..=9999.).contains(&score) && score.fract() == 0.).then_some(score as u16)
}

fn board(state: &Value, active: &Object) -> Option<Board> {
    #[cfg(feature = "dev-vault")]
    let daily = state["desktop"].is_object() || state["lockPreview"] == true;
    let phase = match active.get("phase").and_then(Value::as_str) {
        Some("live") => "live",
        #[cfg(feature = "daily")]
        None if daily && !active.contains_key("phase") => "live",
        #[cfg(feature = "daily")]
        Some(name) if state["desktop"].is_object() => ["lobby", "matchmaking", "readycheck", "pregame"]
            .into_iter()
            .find(|&p| p == name)?,
        _ => return None,
    };
    if state["gameDetected"] != true || flag(active, "completed")? {
        return None;
    }
    // The provider attaches the renderer-minted handle when it binds the
    // snapshot to the detected game subject. An app-active account alone is
    // not proof that a stale/mismatched match belongs to that account.
    let owner = state["activeAccountId"].as_str()?;
    if owner.is_empty() || Some(owner) != active.get("accountId").and_then(Value::as_str) {
        return None;
    }
    let format = match active.get("game")?.as_str()? {
        "VALORANT" => LiveFormat::Valorant,
        "League of Legends" => LiveFormat::League,
        "Teamfight Tactics" => LiveFormat::Tft,
        _ => return None,
    };
    let ffa = flag(active, "freeForAll")?;
    let duos = match active.get("teamMode") {
        None | Some(Value::Null) => false,
        Some(value) if value.as_str() == Some("duos") => true,
        _ => return None,
    };
    let rows: &[Value] = match active.get("teams") {
        Some(Value::Array(rows)) => rows,
        None | Some(Value::Null) if phase != "live" => &[],
        _ => return None,
    };
    let (team_limit, player_limit) = match format {
        #[cfg(feature = "daily")]
        _ if phase != "live" && !duos => (8, 16),
        #[cfg(feature = "daily")]
        LiveFormat::Valorant if daily && !duos => (16, 16),
        #[cfg(feature = "daily")]
        LiveFormat::League if daily && !duos => (8, 8),
        LiveFormat::League | LiveFormat::Valorant if !ffa && !duos => (2, 5),
        LiveFormat::Tft if duos && !ffa => (5, 8),
        LiveFormat::Tft if !duos => (1, 8),
        _ => return None,
    };
    if rows.len() > team_limit || (phase == "live" && rows.is_empty()) {
        return None;
    }

    let mut projected = Vec::with_capacity(rows.len());
    let mut next = 0u8;
    let mut has_owner = false;
    let mut duo_index = 0u8;
    let mut unassigned = false;
    for team in rows {
        let players = team["players"].as_array()?;
        if (phase != "live" || cfg!(feature="daily") && state["desktop"].is_object()) && players.is_empty() {
            continue;
        }
        if !(1..=player_limit).contains(&players.len()) {
            return None;
        }
        let kind = if duos {
            match team["grouping"].as_str()? {
                "duo" if (players.len() == 2 || (cfg!(feature="daily") && state["desktop"].is_object() && players.len() == 1)) && duo_index < 4 => {
                    duo_index += 1;
                    TeamKind::Duo(duo_index)
                }
                "unassigned" if !unassigned => {
                    unassigned = true;
                    TeamKind::Unassigned
                }
                _ => return None,
            }
        } else if format == LiveFormat::Tft || ffa {
            TeamKind::Standings
        } else {
            TeamKind::Team
        };
        let mut members = Vec::with_capacity(players.len());
        for p in players {
            let row = p.as_object()?;
            next += 1;
            if next > 16 || (format == LiveFormat::Tft && next > 8) {
                return None;
            }
            let hidden = flag(row, "hidden")?;
            let own = flag(row, "self")?;
            if own && has_owner {
                return None;
            }
            has_owner |= own;
            let stats = if hidden {
                Stats::Missing
            } else {
                Stats::project(format, row.get("stats"))
            };
            members.push(Player {
                #[cfg(feature = "daily")]
                profile: (!hidden && state["desktop"].is_object())
                    .then(|| Profile::project(format, p, row)),
                number: next,
                #[cfg(feature = "dev-vault")]
                character: if hidden || !daily {
                    None
                } else {
                    use crate::native_portrait_catalog::{Game, Id};
                    let source = match format {
                        LiveFormat::Valorant => Some(Game::Valorant),
                        LiveFormat::League => Some(Game::League),
                        _ => None,
                    };
                    source.and_then(|g| Id::from_history(g, p["agent"].as_str()?))
                },
                #[cfg(feature = "dev-vault")]
                display: if hidden {
                    None
                } else {
                    crate::product_watchlist::player_label(&p["dailyName"]).map(str::to_owned)
                },
                own: own && !hidden,
                hidden,
                stats,
            });
        }
        projected.push(Team {
            kind,
            score: if format == LiveFormat::Tft {
                None
            } else {
                score(&team["score"])
            },
            players: members,
        });
    }

    let maps = match format {
        LiveFormat::Valorant => VALORANT_MAPS.as_slice(),
        LiveFormat::League => LEAGUE_MAPS.as_slice(),
        LiveFormat::Tft => &[],
    };
    let map = active
        .get("map")
        .and_then(Value::as_str)
        .and_then(|wire| maps.iter().copied().find(|known| *known == wire));
    Some(Board {
        #[cfg(feature = "daily")]
        phase,
        #[cfg(feature = "daily")]
        party: [
            count(active, "partySize", 1, 64),
            count(active, "partyMax", 1, 64),
        ],
        #[cfg(feature = "daily")]
        mode: ["mode", "queue"]
            .iter()
            .find_map(|k| crate::product_bridge::known_label(game(format), true, active.get(*k)?)),
        #[cfg(feature = "daily")]
        elapsed: elapsed(&state["currentMatch"]["elapsed"]),
        format,
        map,
        stale: flag(active, "isStale")?,
        teams: projected,
    })
}

impl LiveState {
    pub fn project(state: &Value) -> Self {
        let Some(active) = state["currentMatch"].as_object() else {
            return Self::Unavailable;
        };
        if active.is_empty() && state["gameDetected"] == false {
            return Self::Empty;
        }
        #[cfg(feature = "daily")]
        if state["desktop"].is_object() && active.get("completed") == Some(&Value::Bool(true)) {
            return Self::Empty;
        }
        #[cfg(feature = "daily")]
        if state["desktop"].is_object() && state["gameDetected"] == true
            && state["activeAccountId"].as_str().is_some_and(|id| !id.is_empty()
                && active.get("accountId").and_then(Value::as_str) == Some(id))
            && matches!(active.get("game").and_then(Value::as_str), Some("VALORANT" | "League of Legends" | "Teamfight Tactics"))
            && active.get("phase").is_none_or(|phase|phase=="live")
            && active.get("teams").is_none_or(|teams|teams.is_null() || teams.as_array().is_some_and(|rows|
                rows.iter().all(|t|t["players"].as_array().is_some_and(Vec::is_empty)))) {
            return Self::Waiting;
        }
        match board(state, active) {
            #[cfg(feature = "daily")]
            Some(data) if data.phase != "live" => Self::Lobby(data),
            Some(data) => Self::Ready(data),
            None => Self::Unavailable,
        }
    }
}
