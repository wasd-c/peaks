//! Preview-only provider for the versioned demo report.
//! Product reports never compile or access this fixture.
use crate::preview_rating_tags::Tags;
use peaks_rune::native_match_view::{CombatMetric, CombatMetrics};
use serde_json::Value;
use std::sync::OnceLock;

const FALLBACK: &str = "—";

fn fixture() -> Option<&'static Value> {
    static DATA: OnceLock<Option<Value>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../fixtures/valorant-abyss-report.json")).ok()
    })
    .as_ref()
}
pub(crate) fn subject_fixture() -> Option<&'static Value> {
    fixture()?["teams"]
        .as_array()?
        .iter()
        .flat_map(|t| t["players"].as_array().into_iter().flatten())
        .find(|p| p["self"] == true && p["hidden"] != true)
}
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stats(CombatMetrics);

fn count(v: &Value, key: &str) -> Option<u32> {
    v[key].as_u64().and_then(|n| u32::try_from(n).ok())
}

impl Stats {
    fn read(value: &Value) -> Self {
        let n = |key| count(value, key).map(f64::from);
        Self(CombatMetrics {
            kills: n("kills"),
            deaths: n("deaths"),
            assists: n("assists"),
            combat_score: n("combatScore"),
            damage: n("damage"),
            rounds: n("roundsPlayed"),
            headshots: n("headshots"),
            bodyshots: n("bodyshots"),
            legshots: n("legshots"),
        })
    }

    pub(crate) fn kda(self) -> String {
        self.0
            .kda(" / ")
            .map(|line| line.replace("-", FALLBACK))
            .unwrap_or_else(|| format!("{FALLBACK} / {FALLBACK} / {FALLBACK}"))
    }

    pub(crate) fn display(self, metric: CombatMetric, l: usize) -> String {
        self.0
            .display(metric, l == 1)
            .unwrap_or_else(|| FALLBACK.into())
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Member {
    pub(crate) nick: Option<&'static str>,
    pub(crate) agent: &'static str,
    pub(crate) level: Option<u32>,
    pub(crate) own: bool,
    pub(crate) current: &'static str,
    pub(crate) peak: &'static str,
    pub(crate) season: &'static str,
    pub(crate) party: bool,
    pub(crate) recent: Stats,
    pub(crate) stats: Stats,
    pub(crate) tags: Tags,
}
#[derive(Clone, Copy)]
pub(crate) struct Team {
    pub(crate) score: u32,
    pub(crate) won: bool,
    pub(crate) roster: [Member; 5],
}
fn short(v: &'static Value, key: &str) -> Option<&'static str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 96 && !s.chars().any(char::is_control))
}
fn member(v: &'static Value) -> Member {
    let hidden = v["hidden"] == true;
    Member {
        nick: (!hidden).then(|| short(v, "riotId")).flatten(),
        agent: short(v, "agent").unwrap_or(FALLBACK),
        level: count(v, "accountLevel"),
        own: v["self"] == true,
        current: short(v, "currentRank").unwrap_or(FALLBACK),
        peak: short(v, "peakRank").unwrap_or(FALLBACK),
        season: short(v, "peakRankSeason").unwrap_or(FALLBACK),
        party: v["partyId"]
            .as_str()
            .is_some_and(|id| matches!(id, "party-1" | "party-2")),
        recent: Stats::read(&v["overallStats"]),
        stats: Stats::read(&v["stats"]),
        tags: Tags::project(v),
    }
}
pub(crate) fn dataset() -> Option<&'static [Team; 2]> {
    static DATA: OnceLock<Option<[Team; 2]>> = OnceLock::new();
    DATA.get_or_init(|| {
        let v = fixture()?;
        if v["id"] != "v-1"
            || v["game"] != "VALORANT"
            || v["map"] != "Abyss"
            || v["duration"] != "34:12"
        {
            return None;
        }
        let teams: &[Value; 2] = v["teams"].as_array()?.as_slice().try_into().ok()?;
        let team = |v: &'static Value| {
            let rows: &[Value; 5] = v["players"].as_array()?.as_slice().try_into().ok()?;
            Some(Team {
                score: count(v, "score")?,
                won: v["won"].as_bool()?,
                roster: std::array::from_fn(|i| member(&rows[i])),
            })
        };
        Some([team(&teams[0])?, team(&teams[1])?])
    })
    .as_ref()
}
