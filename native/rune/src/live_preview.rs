//! Fixture state travels through the same State JSON envelope as Electron.
//! Scene selection is instrumentation for the fake peer, never an IPC argument.

use crate::{Route, Shell, action, body, player_preview, subdued, theme as t};
use peaks_rune::bridge_client::BridgeError;
use peaks_rune::native_match_view as shared;
use rune::{El, Tx, col, el, row, text};
use serde_json::Value;
use std::sync::Arc;

#[path = "live_reorder.rs"]
mod reorder;
pub(crate) use reorder::OrderState;
use reorder::{DragSource, Notice, Scope as OrderScope, Step};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Scene {
    #[default]
    Idle,
    Valorant,
    League,
    Tft,
}
impl Scene {
    const ACTIVE: [Self; 3] = [Self::Valorant, Self::League, Self::Tft];
    pub fn from_u8(s: u8) -> Self {
        match s {
            1 => Self::Valorant,
            2 => Self::League,
            3 => Self::Tft,
            _ => Self::Idle,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Valorant => "valorant",
            Self::League => "league",
            Self::Tft => "tft",
        }
    }
    pub fn fixture(self) -> Option<Value> {
        (self != Self::Idle).then(|| {
            let scenes: Value =
                serde_json::from_str(include_str!("../fixtures/live-scenarios.json"))
                    .expect("build fixture");
            let mut scene = scenes[self.key()].clone();
            if self == Self::Valorant {
                annotate_valorant_fixture_parties(&mut scene);
            }
            scene
        })
    }
    fn game(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Valorant => "VALORANT",
            Self::League => "League of Legends",
            Self::Tft => "Teamfight Tactics",
        }
    }
    fn button(self) -> &'static str {
        match self {
            Self::Idle => "live-idle",
            Self::Valorant => "live-val",
            Self::League => "live-lol",
            Self::Tft => "live-tft",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Player {
    name: String,
    agent: Option<String>,
    rank: Option<String>,
    own: bool,
    alias_index: usize,
    source_slot: usize,
    party: Option<usize>,
    hidden: bool,
    metrics: [Option<u32>; 15],
    recent: [Option<u32>; 15],
    recent_count: Option<u32>,
    recent_loading: bool,
    match_score_reported: bool,
    match_score_kda: Option<[u32; 3]>,
    units: Vec<String>,
}
fn profile_allowed(player: &Player, private: bool) -> bool {
    !private && !player.hidden && !player.name.is_empty()
}

pub(crate) const SCOPE: &str = "live-native-roster";

#[derive(Clone, Copy)]
pub(crate) struct Origin {
    row: usize,
    source_slot: usize,
}

impl Origin {
    fn key(self) -> String {
        format!("live-player-profile-{}", self.row)
    }

    fn matches(self, live: &Live, expected: &str, private: bool) -> bool {
        live.scene == Scene::Valorant
            && live
                .teams
                .iter()
                .flat_map(|t| &t.rows)
                .find(|p| p.source_slot == self.source_slot)
                .is_some_and(|p| profile_allowed(p, private) && p.name == expected)
    }

    pub(crate) fn focus_key(self, s: &Shell, expected: &str) -> Option<String> {
        let live = s.live.as_deref()?;
        if s.route != Route::Current
            || s.live_scene != Scene::Valorant
            || s.is_locked()
            || !self.matches(live, expected, s.accounts.private_mode())
        {
            return None;
        }
        let current = if s.live_reorder.matches(live.reorder_scope.as_ref()) {
            s.live_reorder.anchor(self.source_slot)?
        } else {
            live.teams
                .iter()
                .flat_map(|t| &t.rows)
                .position(|p| p.source_slot == self.source_slot)?
        };
        Some(
            Self {
                row: current,
                ..self
            }
            .key(),
        )
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Team {
    score: Option<u32>,
    rows: Vec<Player>,
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Live {
    pub scene: Scene,
    map: Option<String>,
    duration: Option<String>,
    mode: Option<String>,
    stale: bool,
    teams: Vec<Team>,
    reorder_scope: Option<Arc<OrderScope>>,
}
impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Live")
            .field("scene", &self.scene)
            .field("team_count", &self.teams.len())
            .finish()
    }
}
const KEYS: [&str; 15] = [
    "kills",
    "deaths",
    "assists",
    "roundsPlayed",
    "combatScore",
    "damage",
    "headshots",
    "bodyshots",
    "legshots",
    "standing",
    "health",
    "boardUnits",
    "level",
    "gold",
    "minions",
];
fn bounded(x: &Value) -> Result<Option<String>, BridgeError> {
    match x {
        Value::Null => Ok(None),
        Value::String(s) if s.chars().count() <= 96 && !s.chars().any(char::is_control) => {
            Ok((!s.trim().is_empty()).then(|| s.clone()))
        }
        _ => Err(BridgeError::InvalidResponse),
    }
}
fn number(x: &Value) -> Option<u32> {
    let n = x.as_u64().or_else(|| {
        let v = x.as_str()?;
        if v.len() > 8 || !v.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        v.parse().ok()
    })?;
    (n <= 100_000_000).then_some(n as u32)
}
// The Electron web demo populates each VALORANT team's first two slots with
// partyId before role alignment (bridge.ts: valorantMatchTeams). This historical
// bridge-only fixture omits the field, so restore those four source entries here,
// and never infer or backfill party IDs on payloads received from a worker.
fn annotate_valorant_fixture_parties(scene: &mut Value) {
    for (team, ids, group) in [
        (0, ["Aurélïne#EUW", "dusk#EU"], "party-1"),
        (1, ["nova#ACE", "calm#000"], "party-2"),
    ] {
        if let Some(players) = scene["teams"][team]["players"].as_array_mut() {
            for player in players {
                if player["riotId"]
                    .as_str()
                    .or(player["name"].as_str())
                    .is_some_and(|id| ids.contains(&id))
                    && player["partyId"].is_null()
                {
                    player["partyId"] = Value::String(group.into());
                }
            }
        }
    }
}

fn party_id(player: &Value) -> Option<&str> {
    let value = player["partyId"].as_str()?;
    (!value.trim().is_empty()
        && value.chars().count() <= 96
        && !value.chars().any(char::is_control))
    .then_some(value)
}

fn restorable_party_numbers<'a>(teams: &[&'a Value]) -> std::collections::HashMap<&'a str, usize> {
    // Match useMatchRoster: own team first, then raw roster order, singleton
    // IDs ignored. Retain only an ordinal in the view model.
    let mut groups = Vec::<(&str, usize)>::new();
    for team in teams {
        if let Some(players) = team["players"].as_array() {
            for id in players.iter().filter_map(party_id) {
                if let Some((_, count)) = groups.iter_mut().find(|(key, _)| *key == id) {
                    *count += 1;
                } else {
                    groups.push((id, 1));
                }
            }
        }
    }
    groups
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .enumerate()
        .map(|(index, (id, _))| (id, index + 1))
        .collect()
}

impl Live {
    pub fn project(scene: Scene, payload: &Value) -> Result<Self, BridgeError> {
        let bad = BridgeError::InvalidResponse;
        if payload["gameDetected"].as_bool() != Some(true)
            || payload["locked"].as_bool() != Some(false)
        {
            return Err(bad);
        }
        let m = &payload["currentMatch"];
        if m["game"].as_str() != Some(scene.game())
            || m["phase"].as_str().unwrap_or("live") != "live"
        {
            return Err(bad);
        }
        let mut teams = Vec::new();
        let groups = m["teams"]
            .as_array()
            .filter(|t| !t.is_empty() && t.len() <= 16)
            .ok_or(bad)?;

        // Preserve the data provider's row order for party numbering, with
        // the allies always first. Role alignment below cannot renumber badges.
        let mut groups: Vec<_> = groups.iter().collect();
        groups.sort_by_key(|team| {
            !team["players"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|row| row["self"].as_bool() == Some(true)))
        });
        let party_numbers = if scene == Scene::Valorant {
            restorable_party_numbers(&groups)
        } else {
            Default::default()
        };

        let reorderable_fixture = scene == Scene::Valorant
            && groups.len() == 2
            && m["map"].as_str() == Some("Abyss")
            && m["mode"].as_str() == Some("Competitive")
            && !m["completed"].as_bool().unwrap_or(false)
            && !m["isStale"].as_bool().unwrap_or(false)
            && !m["freeForAll"].as_bool().unwrap_or(false)
            && m["teamMode"].is_null();
        let mut order_teams = Vec::new();
        let mut alias_index = 0;
        for g in groups {
            let players = g["players"]
                .as_array()
                .filter(|p| !p.is_empty() && p.len() <= 16)
                .ok_or(bad)?;
            let mut rows = Vec::new();
            for p in players {
                let hidden = p["hidden"].as_bool().unwrap_or(false);
                let name = if hidden {
                    String::new()
                } else {
                    bounded(p.get("riotId").unwrap_or(&p["name"]))?.ok_or(bad)?
                };
                let units = if let Some(items) = p["composition"]["units"].as_array() {
                    if items.len() > 20 {
                        return Err(bad);
                    }
                    items
                        .iter()
                        .map(|u| bounded(&u["id"]))
                        .collect::<Result<Vec<_>, _>>()?
                        .into_iter()
                        .flatten()
                        .collect()
                } else {
                    Vec::new()
                };
                rows.push(Player {
                    name,
                    hidden,
                    own: p["self"].as_bool().unwrap_or(false),
                    alias_index,
                    source_slot: alias_index,
                    party: party_id(p).and_then(|id| party_numbers.get(id).copied()),
                    agent: bounded(&p["agent"])?,
                    rank: if hidden {
                        None
                    } else {
                        bounded(p.get("currentRank").unwrap_or(&p["rank"]))?
                    },
                    metrics: KEYS.map(|key| number(&p["stats"][key])),
                    recent: KEYS.map(|key| number(&p["overallStats"][key])),
                    recent_count: number(&p["overallStats"]["matchesPlayed"]),
                    recent_loading: !hidden && p["statsLoading"].as_bool().unwrap_or(false),
                    match_score_reported: score_text(&p["score"]).is_some(),
                    match_score_kda: score_text(&p["score"]).and_then(score_kda),
                    units,
                });
                alias_index += 1;
            }
            if reorderable_fixture && let Ok(Some(team)) = bounded(&g["name"]) {
                let roster = rows
                    .iter()
                    .map(|p| (p.name.clone(), p.own))
                    .collect::<Vec<_>>();
                let unique: std::collections::BTreeSet<_> =
                    roster.iter().map(|(id, _)| id).collect();
                if (2..=5).contains(&rows.len())
                    && unique.len() == rows.len()
                    && rows.iter().all(|p| profile_allowed(p, false))
                {
                    order_teams.push((team, roster));
                }
            }
            teams.push(Team {
                score: number(&g["score"]),
                rows,
            });
        }

        if scene == Scene::Valorant
            && teams.len() == 2
            && teams[0].rows.len() == teams[1].rows.len()
            && teams[0].rows.len() <= 5
        {
            let (left, right) = teams.split_at_mut(1);
            align_valorant(&mut left[0].rows, &mut right[0].rows);
        }
        if scene == Scene::Valorant {
            assign_valorant_preview_aliases(&mut teams);
        }
        // An unknown optional match identity disables the extra affordance;
        // it must not make the regular read-only roster unavailable.
        let scope_id = bounded(&m["id"]).ok();
        Ok(Live {
            scene,
            teams,
            map: bounded(&m["map"])?,
            duration: bounded(&m["elapsed"])?,
            mode: bounded(&m["mode"])?,
            stale: m["isStale"].as_bool().unwrap_or(false),
            reorder_scope: scope_id.filter(|_| order_teams.len() == 2).map(|match_id| {
                Arc::new(OrderScope {
                    match_id,
                    map: "Abyss".into(),
                    mode: "Competitive".into(),
                    teams: order_teams,
                })
            }),
        })
    }
    pub fn title(&self) -> &str {
        self.map.as_deref().unwrap_or(self.scene.game())
    }
    pub fn short_mode(&self, language: usize) -> &str {
        match self.mode.as_deref() {
            Some("Competitive") => [
                "Competitive",
                "Comp\u{e9}tition",
                "\u{ACBD}\u{C7C1}\u{C804}",
            ][language],
            Some("ranked_solo_5x5") => "Ranked Solo / Duo",
            Some(mode) => mode,
            None => self.scene.game(),
        }
    }
    fn score(&self) -> Option<(u32, u32)> {
        if self.scene == Scene::Tft || self.teams.len() != 2 {
            return None;
        }
        Some((self.teams[0].score?, self.teams[1].score?))
    }
}
// Mirrors matchCardOrder.ts: stable own role order and bounded matching of
// opponent roles. Lexicographic score keeps an exact role match ahead of
// mirrored agents or an otherwise convenient row rearrangement.
fn agent_role(agent: Option<&str>) -> u8 {
    match agent.unwrap_or_default().to_ascii_lowercase().as_str() {
        "jett" | "raze" | "neon" | "waylay" | "yoru" | "hush" => 0,
        "phoenix" | "reyna" | "iso" => 1,
        "breach" | "sova" | "skye" | "kay/o" | "kayo" | "fade" | "gekko" | "tejo" => 2,
        "brimstone" | "viper" | "omen" | "astra" | "harbor" | "clove" | "miks" => 3,
        "sage" | "cypher" | "killjoy" | "chamber" | "deadlock" | "vyse" | "veto" => 4,
        _ => 5,
    }
}
fn align_valorant(anchor: &mut [Player], opponents: &mut [Player]) {
    const IDENTITY: [usize; 5] = [0, 1, 2, 3, 4];
    anchor.sort_by_key(|p| agent_role(p.agent.as_deref()));
    let left: &[Player] = anchor;
    let right: &[Player] = opponents;
    fn score(left: &[Player], right: &[Player], order: &[usize; 5]) -> [i32; 4] {
        let mut total = [0; 4];
        for (i, &j) in order[..right.len()].iter().enumerate() {
            total[3] -= i.abs_diff(j) as i32;
            let (a, b) = (left[i].agent.as_deref(), right[j].agent.as_deref());
            let (x, y) = (agent_role(a), agent_role(b));
            total[0] += i32::from(x == y && x < 5);
            total[1] += i32::from(x < 2 && y < 2);
            total[2] += i32::from(
                x < 5 && y < 5 && a.zip(b).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b)),
            );
        }
        total
    }
    fn pick(
        left: &[Player],
        right: &[Player],
        used: u8,
        slot: usize,
        work: &mut [usize; 5],
        best: &mut ([i32; 4], [usize; 5]),
    ) {
        if slot == right.len() {
            let value = score(left, right, work);
            if value > best.0 {
                *best = (value, *work);
            }
            return;
        }
        for j in 0..right.len() {
            if used & (1 << j) == 0 {
                work[slot] = j;
                pick(left, right, used | (1 << j), slot + 1, work, best);
            }
        }
    }
    let mut best = (score(left, right, &IDENTITY), IDENTITY);
    let mut work = IDENTITY;
    pick(left, right, 0, 0, &mut work, &mut best);
    let mut current = IDENTITY;
    for i in 0..opponents.len() {
        let j = (i..opponents.len())
            .find(|&j| current[j] == best.1[i])
            .expect("permutation");
        opponents.swap(i, j);
        current.swap(i, j);
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ValorantSources {
    current: bool,
    recent: bool,
}

impl ValorantSources {
    fn from_teams(teams: &[Team]) -> Self {
        let mut sources = Self::default();
        for player in teams.iter().flat_map(|team| &team.rows) {
            // Count real values (including zero), not metadata such as match count.
            sources.current |=
                player.match_score_reported || player.metrics[..9].iter().any(Option::is_some);
            sources.recent |=
                player.recent_loading || player.recent[..9].iter().any(Option::is_some);
        }
        sources
    }

    fn show_stats(&self) -> bool {
        self.current || self.recent
    }

    fn compare(&self) -> bool {
        self.current && self.recent
    }

    fn use_recent(&self, preferred_recent: bool) -> bool {
        self.recent && (!self.current || preferred_recent)
    }
}

fn score_text(value: &Value) -> Option<&str> {
    let score = value.as_str()?.trim();
    (!score.is_empty() && score.len() <= 64 && !matches!(score, "-" | "–" | "—")).then_some(score)
}

fn score_kda(score: &str) -> Option<[u32; 3]> {
    let mut parts = score.split('/');
    let mut next = || {
        let number = parts.next()?.trim();
        if !number.is_empty() && number.bytes().all(|n| n.is_ascii_digit()) {
            number.parse::<u32>().ok()
        } else {
            None
        }
    };
    let kda = [next()?, next()?, next()?];
    parts.next().is_none().then_some(kda)
}

fn recent_kda(player: &Player) -> String {
    if player.recent[..3].iter().all(Option::is_none) {
        return cell(None);
    }
    [player.recent[0], player.recent[1], player.recent[2]]
        .map(|value| {
            if let (Some(value), Some(count)) = (value, player.recent_count.filter(|c| *c > 1)) {
                format!("{:.1}", value as f64 / count as f64)
                    .trim_end_matches(".0")
                    .to_owned()
            } else {
                cell(value)
            }
        })
        .join(" / ")
}

fn current_kda(player: &Player) -> String {
    if player.metrics[..3].iter().all(Option::is_none)
        && let Some([kills, deaths, assists]) = player.match_score_kda
    {
        return format!("{kills} / {deaths} / {assists}");
    }
    kda(&player.metrics)
}

fn cell(value: Option<u32>) -> String {
    value.map_or_else(|| "—".into(), |n| n.to_string())
}
fn kda(values: &[Option<u32>; 15]) -> String {
    if values[..3].iter().all(Option::is_none) {
        return "—".into();
    }
    format!(
        "{} / {} / {}",
        cell(values[0]),
        cell(values[1]),
        cell(values[2])
    )
}
fn per(total: Option<u32>, rounds: Option<u32>) -> Option<u32> {
    let (total, rounds) = (total?, rounds?);
    if rounds == 0 {
        return None;
    }
    Some((total + rounds / 2) / rounds)
}
fn headshot(stats: &[Option<u32>; 15]) -> Option<u32> {
    let (head, body, leg) = (stats[6]? as u64, stats[7]? as u64, stats[8]? as u64);
    let sum = head + body + leg;
    if sum == 0 {
        return None;
    }
    Some(((100 * head + sum / 2) / sum) as u32)
}
// Electron's preview seeds its aliases from Accounts and Watchlist (the two
// recent searches duplicate seeded names), then assigns unmatched aliases in
// *displayed* role order. Keep this explicit to the synthetic VAL snapshot;
// real session aliasing must be owned by the shared privacy projection.
fn assign_valorant_preview_aliases(teams: &mut [Team]) {
    let mut aliases: std::collections::BTreeMap<String, usize> = [
        "Aurélïne#EUW",
        "peaks#0001",
        "serein#quiet",
        "quietly#EUW",
        "lumen#soft",
        "nori#000",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, id)| (id.to_lowercase(), index))
    .collect();
    let mut next = aliases.len();
    for player in teams.iter_mut().flat_map(|team| &mut team.rows) {
        if player.hidden {
            // Hidden identities have no raw handle with which to deduplicate.
            player.alias_index = next;
            next += 1;
        } else {
            player.alias_index = *aliases
                .entry(player.name.trim().to_lowercase())
                .or_insert_with(|| {
                    let index = next;
                    next += 1;
                    index
                });
        }
    }
}

fn display_name(p: &Player, private: bool, l: usize) -> String {
    if p.hidden || private {
        return format!(
            "{} {}",
            ["Player", "Joueur", "플레이어"][l],
            p.alias_index + 1
        );
    }
    p.name.clone()
}

// Sources match the bundled Electron artwork, scaled once on first live use.
pub(crate) struct Art {
    league: std::collections::BTreeMap<&'static str, rune::Image>,
    portraits: std::collections::BTreeMap<&'static str, rune::Image>,
    ranks: std::collections::BTreeMap<&'static str, rune::Image>,
    mark: Option<rune::Image>,
}
impl Default for Art {
    fn default() -> Self {
        let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
        let load = |bytes: &'static [u8], side: f32| {
            let image = cache.load_scaled(bytes, side, 2.0);
            image.wait().is_ok().then_some(image)
        };
        let portraits = [
            ("Cypher", "117ed9e3-49f3-6512-3ccf-0cada7e3823b"),
            ("Sova", "320b2a48-4d9b-a075-30f1-1f93a9b638fa"),
            ("Sage", "569fdd95-4d10-43ab-ca70-79becc718b46"),
            ("Breach", "5f8d3a7f-467b-97f3-062c-13acf203c006"),
            ("Viper", "707eab51-4836-f488-046a-cda6bf494859"),
            ("Omen", "8e253930-4c05-31dd-1b6c-968525494517"),
            ("Reyna", "a3bfb853-43b2-7238-a4f1-ad90e9e46bcc"),
            ("Jett", "add6443a-41bd-e414-f6ad-e58d267f4e95"),
            ("Fade", "dade69b4-4f5a-8528-247b-219e5a1facd6"),
            ("Raze", "f94c3b30-42be-e959-889c-5aa313dba261"),
        ]
        .into_iter()
        .filter_map(|(name, id)| {
            load(
                peaks_rune::native_portrait_catalog::square_agent_bytes(id)?,
                56.0,
            )
            .map(|im| (name, im))
        })
        .collect();
        let ranks = [
            (
                "Ascendant 1",
                peaks_rune::native_rank_art::RankArt::ValAscendant1.bytes(),
            ),
            (
                "Ascendant 2",
                peaks_rune::native_rank_art::RankArt::ValAscendant2.bytes(),
            ),
            (
                "Ascendant 3",
                peaks_rune::native_rank_art::RankArt::ValAscendant3.bytes(),
            ),
            (
                "Diamond 1",
                peaks_rune::native_rank_art::RankArt::ValDiamond1.bytes(),
            ),
            (
                "Diamond 2",
                peaks_rune::native_rank_art::RankArt::ValDiamond2.bytes(),
            ),
            (
                "Diamond 3",
                peaks_rune::native_rank_art::RankArt::ValDiamond3.bytes(),
            ),
        ]
        .into_iter()
        .filter_map(|(name, bytes)| load(bytes, 32.0).map(|im| (name, im)))
        .collect();
        let league = [
            "Ahri", "Vi", "Jinx", "Thresh", "Ornn", "Lucian", "Braum", "Garen", "Lux", "Warwick",
        ]
        .into_iter()
        .filter_map(|name| {
            load(
                peaks_rune::native_portrait_catalog::square_champion_bytes(name)?,
                44.,
            )
            .map(|image| (name, image))
        })
        .collect();
        Self {
            league,
            portraits,
            ranks,
            mark: load(
                peaks_rune::native_preview_art::PreviewArt::ValGameMark.bytes(),
                36.0,
            ),
        }
    }
}
fn icon(image: Option<&rune::Image>, size: f32, label: Option<&str>) -> El {
    let mut tile = row().size(size, size).center();
    if let Some(image) = image {
        tile = tile.pixels_fit(image.pixels(), rune::SurfaceFit::Fit);
    }
    if let Some(label) = label {
        tile = tile.role("img").label(label);
    }
    tile
}
// Paint exact original transparent avatar with CSS-equivalent cover and
// lower-right clipped corner. No identity data or alternate portraits.
fn valorant_portrait(
    image: Option<&rune::Image>,
    label: Option<&str>,
    width: f32,
    wash: rune::Color,
    row_color: rune::Color,
    ink: rune::Color,
) -> El {
    let mut tile = row().size(width, 56.).shrink_by(0.).center().gradient(
        if wash == rune::Color::srgb(0x132723) {
            rune::Color::srgb(0x326454)
        } else {
            rune::Color::srgb(0x653041)
        },
        wash,
    );
    if let Some(image) = image {
        tile = tile.pixels_fit(image.pixels(), rune::SurfaceFit::Fill);
    } else {
        tile = tile.child(peaks_rune::native_shell_glyphs::icon(
            peaks_rune::native_shell_glyphs::Glyph::User,
            24.,
            ink,
        ));
    }
    if let Some(label) = label {
        tile = tile.role("img").label(label);
    }
    let h = 13.;
    let w = width * 0.26;
    tile.child(
        el().absolute(width - w, 56. - h)
            .size(w, h)
            .a11y_hidden()
            .shape(rune::Shape::new().fill_svg(&format!("M{w} 0V{h}H0Z"), row_color)),
    )
}
pub(crate) fn game_icon(s: &Shell, game: &Live) -> Option<El> {
    if game.scene == Scene::Valorant {
        Some(icon(
            s.live_art.as_ref().and_then(|a| a.mark.as_ref()),
            36.,
            Some("VALORANT"),
        ))
    } else {
        let game_index = match game.scene {
            Scene::League => 0,
            Scene::Tft => 2,
            _ => return None,
        };
        Some(crate::account_view::profile_icon(s, Some(game_index), 32.))
    }
}

// The renderer has a 14px root (0.875rem). These are *team container*
// breakpoints, not a viewport or a streamer setting.
const HS_COLUMN_MIN: f32 = 34.0 * 14.0;
const ADR_COLUMN_MIN: f32 = 30.0 * 14.0;
const COMPACT_ROSTER_MAX: f32 = 66.0 * 14.0;
const VAL_MAIN_GUTTER: f32 = 40.0;
const VAL_NARROW_GUTTER: f32 = 24.0;
const VAL_ROW_GAP: f32 = 6.0;
const VAL_REDUCED_GUTTER_AT: f32 = 23.0 * 14.0;

fn valorant_gutter(width: Option<f32>) -> f32 {
    if width.is_some_and(|w| w <= VAL_REDUCED_GUTTER_AT) {
        VAL_NARROW_GUTTER
    } else {
        VAL_MAIN_GUTTER
    }
}

static VAL_DISCLOSURE_DOWN: rune::Icon = rune::Icon {
    name: "peaks-live-disclosure-down",
    view: 24.0,
    body: r#"<path d="m6 9 6 6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static VAL_DISCLOSURE_UP: rune::Icon = rune::Icon {
    name: "peaks-live-disclosure-up",
    view: 24.0,
    body: r#"<path d="m6 15 6-6 6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A changed/missing roster invalidates manual order, cached focus bindings
/// and a selected move, before the next snapshot can become visible.
pub(crate) fn sync_order(state: &mut OrderState, live: &Live) -> bool {
    let same = state.matches(live.reorder_scope.as_ref());
    let roles = if live.reorder_scope.is_some() {
        live.teams
            .iter()
            .map(|t| t.rows.iter().map(|p| p.source_slot).collect())
            .collect()
    } else {
        Vec::new()
    };
    state.sync(live.reorder_scope.as_ref(), roles);
    same
}

fn live_order_allowed(s: &Shell) -> bool {
    !s.is_locked()
        && s.route == Route::Current
        && s.player_profile.is_none()
        && s.live
            .as_deref()
            .is_some_and(|live| s.live_reorder.matches(live.reorder_scope.as_ref()))
}

fn announce_order(tx: &mut Tx, notice: Notice, locale: usize) {
    let label = match (notice, locale) {
        (Notice::Selected(n), 1) => format!(
            "Joueur sélectionné à la position {n}. Utilise les flèches, Entrée pour placer ou Échap pour annuler."
        ),
        (Notice::Selected(n), 2) => format!(
            "{n}번 자리의 플레이어를 선택했습니다. 방향키로 이동하고 Enter로 배치하거나 Esc로 취소하세요."
        ),
        (Notice::Selected(n), _) => format!(
            "Player selected at position {n}. Use arrow keys to move, Enter to place, or Escape to cancel."
        ),
        (Notice::Placed(n), 1) => format!("Joueur placé à la position {n}."),
        (Notice::Placed(n), 2) => format!("{n}번 자리에 배치했습니다."),
        (Notice::Placed(n), _) => format!("Player placed at position {n}."),
        (Notice::Moved(n, total), 1) => format!("Joueur déplacé à la position {n} sur {total}."),
        (Notice::Moved(n, total), 2) => format!("{total}개 중 {n}번 자리로 이동했습니다."),
        (Notice::Moved(n, total), _) => format!("Player moved to position {n} of {total}."),
        (Notice::Cancelled, 1) => "Déplacement annulé. Ordre précédent rétabli.".into(),
        (Notice::Cancelled, 2) => "이동을 취소했습니다. 이전 순서로 복원했습니다.".into(),
        (Notice::Cancelled, _) => "Move cancelled. Previous order restored.".into(),
        (Notice::Reset, 1) => "Ordre proposé rétabli.".into(),
        (Notice::Reset, 2) => "추천 순서로 복원했습니다.".into(),
        (Notice::Reset, _) => "Suggested order restored.".into(),
    };
    tx.announce(label, rune::LiveRegion::Polite);
}

static LIVE_ORDER_ICON: rune::Icon = rune::Icon {
    name: "peaks-live-order-grip",
    view: 24.0,
    body: r#"<path d="M9 5h.02M15 5h.02M9 12h.02M15 12h.02M9 19h.02M15 19h.02" fill="none" stroke="currentColor" stroke-width="3.3" stroke-linecap="round"/>"#,
};

fn order_control(s: &Shell, team: usize, p: &Player, name: &str, anchor: usize, width: f32) -> El {
    let raw = p.source_slot;
    let (position, count) = s
        .live_reorder
        .position(team, raw)
        .expect("authorized roster control");
    let n = position + 1;
    let l = s.language;
    let caption = match l {
        1 => format!("Réordonner {name}, position {n} sur {count}"),
        2 => format!("{name} 순서 변경, {count}개 중 {n}번"),
        _ => format!("Reorder {name}, position {n} of {count}"),
    };
    let instruction = [
        "Drag within the team. Or press Enter or Space to select, arrows to move, Enter to place, or Escape to cancel.",
        "Glisse dans la même équipe. Ou utilise Entrée ou Espace pour sélectionner, les flèches pour déplacer, Entrée pour placer ou Échap pour annuler.",
        "같은 팀 안에서 끌어서 옮깁니다. Enter 또는 Space로 선택하고, 화살표로 이동하며, Enter로 놓거나 Esc로 취소합니다.",
    ][l];
    let selected = s.live_reorder.selected(team, raw);
    let source = s
        .live_reorder
        .drag_source(team, raw)
        .expect("authorized drag source");
    let payload_source = source.clone();
    row()
        .key(format!("live-reorder-{anchor}"))
        .role("button")
        .label(caption)
        .help(instruction)
        .cursor(rune::Cursor::Grab)
        .checked(selected)
        .w(width)
        .h(32.0)
        .center()
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .child(
            rune::icon(&LIVE_ORDER_ICON, 13.0)
                .color(if selected {
                    t::accent()
                } else {
                    t::secondary()
                })
                .a11y_hidden(),
        )
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            if live_order_allowed(s)
                && let Some(notice) = s.live_reorder.toggle(team, raw)
            {
                announce_order(tx, notice, s.language);
            }
        })
        .on_drag_payload(move |s: &Shell| {
            (live_order_allowed(s) && s.live_reorder.can_start_drag(&payload_source))
                .then(|| rune::DragPayload::new(payload_source.clone()))
        })
        .drag_preview_label(["Move within team", "Déplacer dans l’équipe", "팀 내 이동"][l])
        .on_payload_drag_start(|s: &mut Shell, payload, _| {
            if live_order_allowed(s)
                && let Some(source) = payload.downcast_ref::<DragSource>()
            {
                s.live_reorder.start_drag(source);
            }
        })
        .on_payload_drag_end(move |s: &mut Shell, outcome, tx| {
            if s.live_reorder.finish_drag(&source)
                && live_order_allowed(s)
                && outcome == rune::PayloadDragOutcome::Escaped
            {
                announce_order(tx, Notice::Cancelled, s.language);
            }
        })
        .on_key(move |s: &mut Shell, ev: &rune::KeyEvent, tx: &mut Tx| {
            if !live_order_allowed(s)
                || !s.live_reorder.selected(team, raw)
                || ev.mods.shift
                || ev.mods.alt
                || ev.mods.cmd
                || ev.mods.ctrl
            {
                return false;
            }
            let step = match ev.key {
                rune::Key::Left | rune::Key::Up => Step::Previous,
                rune::Key::Right | rune::Key::Down => Step::Next,
                rune::Key::Home => Step::First,
                rune::Key::End => Step::Last,
                rune::Key::Escape => Step::Cancel,
                _ => return false,
            };
            if let Some(notice) = s.live_reorder.step(team, raw, step) {
                announce_order(tx, notice, s.language);
                tx.focus_when_shown_in(SCOPE, format!("live-reorder-{anchor}"), true);
            }
            true
        })
}

fn order_drop_target(el: El, team: usize, target: usize) -> El {
    el.accepts_payload(move |s: &Shell, p| {
        live_order_allowed(s)
            && p.downcast_ref::<DragSource>()
                .is_some_and(|source| s.live_reorder.can_drop(source, team, target))
    })
    .on_payload_hover(move |s: &mut Shell, hover, _| {
        if live_order_allowed(s)
            && let Some(source) = hover.downcast_ref::<DragSource>()
        {
            s.live_reorder
                .hover_drag(source, team, target, hover.left());
        }
    })
    .on_payload_drop_as(move |s: &mut Shell, source: &DragSource, _, tx| {
        if live_order_allowed(s)
            && let Some(notice) = s.live_reorder.drop_at(source, team, target)
        {
            announce_order(tx, notice, s.language);
            if let Some(anchor) = s.live_reorder.anchor(source.player()) {
                tx.focus_when_shown_in(SCOPE, format!("live-reorder-{anchor}"), false);
            }
        }
    })
}

fn valorant_disclosure_label(name: &str, expanded: bool, locale: usize) -> String {
    match (locale, expanded) {
        (1, false) => format!("Afficher les statistiques de {name}"),
        (1, true) => format!("Masquer les statistiques de {name}"),
        (2, false) => format!("{name} 통계 펼치기"),
        (2, true) => format!("{name} 통계 접기"),
        (_, false) => format!("Show statistics for {name}"),
        (_, true) => format!("Hide statistics for {name}"),
    }
}

fn toggle_row(s: &mut Shell, row: usize) {
    s.live_selected = if s.live_selected == Some(row) {
        None
    } else {
        Some(row)
    };
}

fn valorant_disclosure_glyph(gutter: f32, expanded: bool) -> El {
    let glyph = if expanded {
        &VAL_DISCLOSURE_UP
    } else {
        &VAL_DISCLOSURE_DOWN
    };
    row()
        .key("live-row-disclosure-glyph")
        .w(gutter - VAL_ROW_GAP)
        .h(32.0)
        .center_y()
        .justify_end()
        .pr(4.0)
        .child(rune::icon(glyph, 13.0).color(t::secondary()).a11y_hidden())
        .a11y_hidden()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ShownMetrics {
    hs: bool,
    adr: bool,
}

impl ShownMetrics {
    const COMPACT: Self = Self {
        hs: false,
        adr: false,
    };
    fn for_team(width: f32) -> Self {
        Self {
            hs: width > HS_COLUMN_MIN,
            adr: width > ADR_COLUMN_MIN,
        }
    }
    fn visible_columns(self) -> usize {
        3 + usize::from(self.adr) + usize::from(self.hs)
    }
}

static PARTY_ICON: rune::Icon = rune::Icon {
    name: "peaks-valorant-party",
    view: 24.0,
    body: r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2m20 0v-2a4 4 0 0 0-3-3.9M15 3a4 4 0 0 1 0 8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><circle cx="9" cy="7" r="4" fill="none" stroke="currentColor" stroke-width="1.8"/>"#,
};
fn party_badge(number: usize, language: usize) -> El {
    let color = rune::Color::srgb([0xf3cf63, 0xb38bf5, 0xbfdbfe][(number - 1) % 3]);
    let label = match language {
        1 => format!("Groupe {number}"),
        2 => format!("파티 {number}"),
        _ => format!("Party {number}"),
    };
    row()
        .key("live-party")
        .role("img")
        .label(label)
        .gap(2.0)
        .center_y()
        .child(rune::icon(&PARTY_ICON, 12.0).color(color).a11y_hidden())
        .child(
            text(number.to_string())
                .font(rune::tok::TextStyle::new(10.0, 500.0))
                .color(color)
                .a11y_hidden(),
        )
}

fn format(game: Scene) -> shared::LiveFormat {
    match game {
        Scene::Valorant => shared::LiveFormat::Valorant,
        Scene::League => shared::LiveFormat::League,
        _ => shared::LiveFormat::Tft,
    }
}
fn table_line(game: Scene, cells: Vec<String>, header: bool) -> El {
    if game != Scene::Valorant {
        return shared::live_metric_cells(cells, format(game).widths(), header);
    }
    let wide = cells.len() > 3;
    // Keep trailing disclosure lane stationary. Allocate the extra compact
    // metric room to KDA, matching Electron's 96/108pt rail rather than
    // pushing the rank badge toward the middle of the row.
    let widths = [1., if wide { 112. } else { 96. }, 38., 38., 38.];
    cells.into_iter().zip(&widths).enumerate().fold(
        row().gap(4.).center_y(),
        |line, (index, (value, w))| {
            let style = if header {
                rune::tok::TextStyle::new(12., 500.).tracking(0.35)
            } else if index == 1 {
                display_style(16.)
            } else {
                rune::tok::TextStyle::new(12., if index == 2 { 700. } else { 450. })
            };
            let mut metric = row().w(*w).px(if index >= 2 { 10. } else { 4. }).center_y();
            if index == 1 && header {
                metric = metric.center();
            }
            if index >= 2 {
                metric = metric.justify_end();
            }
            if !header && index == 1 && value.contains(" / ") {
                let mut visual = row().gap(2.).center_y().a11y_hidden();
                for (i, piece) in value.split(" / ").enumerate() {
                    if i > 0 {
                        visual = visual.child(copy("/", 12., 400., t::secondary()));
                    }
                    visual = visual.child(text(piece).font(style).color(t::primary()));
                }
                // Preserve a single accessible combined numeric label. Decorative
                // glyphs introduce no duplicate focus targets or exposed values.
                let measure = text(value).font(style).color(rune::Color::srgba(0));
                metric = metric.child(
                    row()
                        .center()
                        .child(measure)
                        .child(visual.absolute(0., 0.).w_full().h_full().center()),
                );
            } else {
                metric = metric.child(text(value).font(style).color(if header {
                    t::secondary()
                } else {
                    t::primary()
                }));
            }
            line.child(metric)
        },
    )
}
fn display_style(size: f32) -> rune::tok::TextStyle {
    rune::tok::TextStyle::new(size, 800.).family(rune::tok::Family::Named("Barlow Condensed"))
}
fn copy(value: impl Into<String>, size: f32, weight: f32, color: rune::Color) -> El {
    text(value.into())
        .font(rune::tok::TextStyle::new(size, weight))
        .color(color)
}
const ALLY: u32 = 0x99f6e4;
const ENEMY: u32 = 0xff6776;
fn team_side(active: &Live, team: &Team) -> Option<bool> {
    if team.rows.iter().any(|p| p.own) {
        Some(true)
    } else if active.teams.len() == 2 && active.teams.iter().any(|t| t.rows.iter().any(|p| p.own)) {
        Some(false)
    } else {
        None
    }
}
fn team_ink(side: Option<bool>) -> rune::Color {
    match side {
        Some(true) => rune::Color::srgb(ALLY),
        Some(false) => rune::Color::srgb(ENEMY),
        None => t::secondary(),
    }
}
fn separator() -> El {
    el().w_full()
        .h(1.)
        .fill(rune::Color::srgb(0x28292b))
        .a11y_hidden()
}
static WATCH_ICON: rune::Icon = rune::Icon {
    name: "peaks-live-clock",
    view: 24.,
    body: r#"<circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="1.7" fill="none"/><path d="M12 7v5l3 2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" fill="none"/>"#,
};
static HEART_ICON: rune::Icon = rune::Icon {
    name: "peaks-live-heart",
    view: 24.,
    body: r#"<path d="M20.8 4.7a5.6 5.6 0 0 0-7.9 0l-.9.9-.9-.9a5.6 5.6 0 1 0-7.9 7.9l.9.9L12 21l7.9-7.5.9-.9a5.6 5.6 0 0 0 0-7.9Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>"#,
};
pub(crate) fn score_header(active: &Live) -> Option<El> {
    let (a, b) = active.score()?;
    Some(
        row()
            .gap(4.)
            .center()
            .child(
                text(a.to_string())
                    .font(display_style(28.))
                    .color(team_ink(team_side(active, &active.teams[0]))),
            )
            .child(text(":").font(display_style(28.)).color(t::secondary()))
            .child(
                text(b.to_string())
                    .font(display_style(28.))
                    .color(team_ink(team_side(active, &active.teams[1]))),
            ),
    )
}
pub(crate) fn telemetry(active: &Live, l: usize) -> El {
    let mut group = row().gap(8.).center_y();
    if let Some(duration) = active.duration.as_deref().filter(|v| *v != "Live") {
        group = group
            .child(
                rune::icon(&WATCH_ICON, 13.)
                    .color(t::secondary())
                    .a11y_hidden(),
            )
            .child(subdued(duration));
    }
    let players = active.teams.iter().flat_map(|t| &t.rows);
    let count = players.clone().count();
    let health = players
        .map(|p| if p.hidden { None } else { p.metrics[10] })
        .collect::<Option<Vec<_>>>();
    let (amount, glyph) = if active.scene == Scene::Tft
        && count >= 8
        && let Some(hp) = health
    {
        (
            format!("{}/{}", hp.iter().filter(|v| **v > 0).count(), count),
            &HEART_ICON,
        )
    } else {
        (count.to_string(), &PARTY_ICON)
    };
    let mut group = group
        .child(rune::icon(glyph, 14.).color(t::secondary()).a11y_hidden())
        .child(subdued(amount))
        .child(el().w(1.).h(18.).fill(t::edge()));
    let status = if active.stale {
        rune::Color::srgb(0xcfb887)
    } else {
        rune::Color::srgb(0x8ab7a0)
    };
    group = group.child(el().size(6., 6.).radius(3.).fill(status).a11y_hidden());
    if active.stale {
        group = group.child(copy(
            [
                "Awaiting update",
                "En attente de mise à jour",
                "업데이트 대기 중",
            ][l],
            12.,
            500.,
            status,
        ));
    }
    group
}
pub(crate) fn controls(s: &Shell) -> El {
    let mut group = row().gap(4.0).center_y();
    if s.live_picker {
        for scene in std::iter::once(Scene::Idle).chain(Scene::ACTIVE) {
            let label = if scene == Scene::Idle {
                ["Idle", "Au repos", "대기"][s.language]
            } else {
                scene.game()
            };
            group = group.child(
                action(scene.button(), label)
                    .h(32.0)
                    .child(subdued(label))
                    .on_press(move |s: &mut Shell| s.select_live(scene)),
            );
        }
    }
    let label = ["Live demo", "Démo live", "라이브 데모"][s.language];
    group.child(
        action("live-scenes", label)
            .h(32.0)
            .child(subdued(label))
            .on_press(|s: &mut Shell| s.live_picker = !s.live_picker),
    )
}

// League currently uses PlayerMatchCards in Electron. The old native table
// obscured champions and attributes that the existing preview already has.
fn league_cards(s: &Shell, active: &Live, mut view: El, shown_recent: bool) -> El {
    let l = s.language;
    let private = s.accounts.private_mode();
    let width = rune::memo::layout_with(SCOPE, |r| r[2])
        .unwrap_or(770.)
        .max(1.);
    let mut index = 0;
    for (team_index, team) in active.teams.iter().enumerate() {
        let side = team_side(active, team);
        let title = match side {
            Some(true) => ["Your team", "Ton équipe", "내 팀"][l],
            Some(false) => ["Opponents", "Adversaires", "상대 팀"][l],
            None => ["Team", "Équipe", "팀"][l],
        };
        let mut header = row()
            .h(28.)
            .w_full()
            .center_y()
            .gap(10.)
            .child(copy(title, 16., 650., t::primary()))
            .child(subdued(format!(
                "{} {}",
                team.rows.len(),
                ["players", "joueurs", "플레이어"][l]
            )))
            .child(el().grow(1.));
        if let Some(score) = team.score {
            header = header.child(copy(score.to_string(), 18., 700., t::primary()));
        }
        let mut group = col()
            .key(format!("live-team-{team_index}"))
            .w_full()
            .role("list")
            .label(title)
            .gap(12.)
            .child(header);
        let cols = (((width + 12.) / 192.).floor().max(1.) as usize)
            .min(team.rows.len())
            .min(6)
            .max(1);
        let card_width = (width - 12. * (cols - 1) as f32) / cols as f32;
        for chunk in team.rows.chunks(cols) {
            let mut cards = row().w_full().gap(12.);
            let mut selected = None;
            for p in chunk {
                let i = index;
                index += 1;
                let name = display_name(p, private, l);
                let st = if shown_recent { &p.recent } else { &p.metrics };
                let (side_label, ink, wash) = if p.hidden {
                    (
                        ["PRIVATE PLAYER", "JOUEUR MASQUÉ", "숨긴 플레이어"][l],
                        t::secondary(),
                        t::card(),
                    )
                } else if p.own {
                    (
                        ["YOU", "TOI", "나"][l],
                        rune::Color::srgb(0x9cc7fc),
                        rune::Color::srgb(0x132635),
                    )
                } else if side == Some(true) {
                    (
                        ["ALLY", "ALLIÉ", "아군"][l],
                        team_ink(side),
                        rune::Color::srgb(0x142824),
                    )
                } else if side == Some(false) {
                    (
                        ["OPPONENT", "ADVERSAIRE", "상대"][l],
                        team_ink(side),
                        rune::Color::srgb(0x311e23),
                    )
                } else {
                    (
                        ["PLAYER", "JOUEUR", "플레이어"][l],
                        t::secondary(),
                        t::card(),
                    )
                };
                let mut identity = row().w_full().center_y().gap(8.);
                if let Some(agent) = p.agent.as_deref() {
                    identity = identity.child(icon(
                        s.live_art.as_ref().and_then(|a| a.league.get(agent)),
                        42.,
                        Some(agent),
                    ));
                }
                identity = identity.child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .child(
                            copy(
                                name.split('#').next().unwrap_or(&name),
                                16.,
                                700.,
                                t::primary(),
                            )
                            .truncate(),
                        )
                        .child(subdued(p.agent.as_deref().unwrap_or("—")).truncate()),
                );
                let mut card = col()
                    .key(format!("live-row-{i}"))
                    .role("button")
                    .label(name.clone())
                    .focusable(true)
                    .press_on_return()
                    .focus_border(t::accent())
                    .w(card_width.max(1.))
                    .h(225.)
                    .shrink_by(0.)
                    .gap(8.)
                    .px(12.)
                    .py(12.)
                    .fill(wash)
                    .border(1., t::edge())
                    .hover_fill(t::muted())
                    .on_press(move |s: &mut Shell| toggle_row(s, i))
                    .child(copy(side_label, 11., 700., ink))
                    .child(identity)
                    .child(separator());
                if let Some(rank) = &p.rank {
                    card = card.child(subdued(rank));
                }
                card = card.child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(subdued("K/D/A"))
                        .child(copy(kda(st), 16., 700., t::primary())),
                );
                for (title, v) in [
                    (["Level", "Niv.", "레벨"][l], st[12]),
                    ("CS", st[14]),
                    (["Gold", "Or", "골드"][l], st[13]),
                ] {
                    card = card.child(
                        row()
                            .w_full()
                            .h(18.)
                            .center_y()
                            .justify_between()
                            .child(subdued(title))
                            .child(copy(cell(v), 13., 650., t::primary())),
                    );
                }
                cards = cards.child(card);
                if s.live_selected == Some(i) {
                    selected = Some((p, name));
                }
            }
            group = group.child(cards);
            if let Some((p, name)) = selected {
                group = group.child(nonval_detail(s, active, p, &name, shown_recent));
            }
        }
        view = view.child(group);
    }
    view
}
fn detail_values(name:&str, first:String, second:String)->El {
    row().min_w(0.).gap(8.).center_y().role("group")
        .label(format!("{name}, {first}, {second}"))
        .child(body(name).min_w(0.).truncate_fade())
        .child(row().px(6.).h(22.).radius(6.).center_y().fill(t::muted())
            .child(subdued(first).min_w(0.).truncate_fade()))
        .child(subdued(second).grow(1.).min_w(0.).truncate_fade())
}

fn nonval_detail(s: &Shell, active: &Live, p: &Player, name: &str, shown_recent: bool) -> El {
    let st = if shown_recent { &p.recent } else { &p.metrics };
    let detail = if active.scene == Scene::Tft {
        detail_values(name, format!("{} HP", cell(st[10])), p.units.join(", "))
    } else {
        detail_values(name, p.agent.as_deref().unwrap_or("—").to_owned(), kda(st))
    };
    let mut line = row()
        .key("live-roster-detail")
        .role("status")
        .w_full()
        .h(44.)
        .center_y()
        .px(12.)
        .gap(8.)
        .fill(t::card())
        .child(detail.grow(1.).min_w(0.));
    if profile_allowed(p, s.accounts.private_mode()) {
        let source = p.name.clone();
        let label = ["Profile", "Profil", "프로필"][s.language];
        line = line.child(
            action("live-open-player", label)
                .h(32.)
                .child(body(label))
                .on_press(move |s: &mut Shell| s.open_player_preview(&source)),
        );
    }
    line
}
fn tft_ladder(s: &Shell, active: &Live, mut view: El, shown_recent: bool) -> El {
    let l = s.language;
    let private = s.accounts.private_mode();
    let width = rune::memo::layout_with(SCOPE, |r| r[2])
        .unwrap_or(770.)
        .max(1.);
    let hp_width = (width * 0.30).clamp(94., 250.);
    let board_width = (width * 0.13).clamp(68., 120.);
    let min = if active
        .mode
        .as_deref()
        .is_some_and(|m| m == "Hyper Roll" || m == "ranked_tft_turbo")
    {
        20
    } else {
        100
    };
    let scale = active
        .teams
        .iter()
        .flat_map(|t| &t.rows)
        .filter(|p| !p.hidden)
        .filter_map(|p| p.metrics[10])
        .fold(min, u32::max);
    let mut index = 0;
    for (team_idx, team) in active.teams.iter().enumerate() {
        let mut group = col()
            .key(format!("live-team-{team_idx}"))
            .role("list")
            .label(["Standings", "Classement", "순위"][l])
            .w_full()
            .fill(t::surface())
            .radius(8.)
            .border(1., t::edge())
            .clip_rounded(8.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center_y()
                    .gap(8.)
                    .px(10.)
                    .fill(rune::Color::srgb(0x1b1712))
                    .child(row().w(42.).center().child(subdued("#")))
                    .child(subdued(["Player", "Joueur", "플레이어"][l]).grow(1.))
                    .child(
                        row()
                            .w(hp_width)
                            .center()
                            .child(subdued(["HP", "PV", "체력"][l])),
                    )
                    .child(
                        row()
                            .w(board_width)
                            .center()
                            .child(subdued(["Board", "Plateau", "필드"][l])),
                    )
                    .child(el().w(22.)),
            );
        for p in &team.rows {
            let i = index;
            index += 1;
            let name = display_name(p, private, l);
            let st = if shown_recent { &p.recent } else { &p.metrics };
            let (standing, hp, units) = if p.hidden {
                (None, None, None)
            } else {
                (st[9], st[10], st[11])
            };
            let color = rune::Color::srgb(match standing {
                Some(1) => 0xf1d792,
                Some(2) => 0xe9eff6,
                Some(3) => 0xdfaf79,
                _ => 0xa5a8b0,
            });
            let expanded = s.live_selected == Some(i);
            let mut identity = col().grow(1.).min_w(0.).child(
                copy(
                    name.split('#').next().unwrap_or(&name),
                    13.,
                    650.,
                    if hp == Some(0) {
                        t::secondary()
                    } else {
                        t::primary()
                    },
                )
                .truncate(),
            );
            if p.own {
                identity = identity.child(copy(
                    ["You", "Toi", "나"][l],
                    11.,
                    650.,
                    rune::Color::srgb(0xf1d792),
                ));
            }
            if let Some(rank) = p.rank.as_deref() {
                identity = identity.child(subdued(rank));
            }
            let mut health = row()
                .w(hp_width)
                .shrink_by(0.)
                .center_y()
                .gap(8.)
                .child(copy(cell(hp), 12., 650., t::primary()).w(38.));
            if let Some(hp) = hp {
                let bar = (hp_width - 46.).max(1.);
                health = health.child(
                    row()
                        .w(bar)
                        .h(6.)
                        .radius(3.)
                        .clip_rounded(3.)
                        .fill(rune::Color::srgb(0x404040))
                        .a11y_hidden()
                        .child(el().w(bar * hp as f32 / scale as f32).h(6.).fill(
                            rune::Color::srgb(if hp > 0 && hp <= scale / 4 {
                                0xcfb887
                            } else {
                                0x90c9a3
                            }),
                        )),
                );
            }
            let line = row()
                .key(format!("live-row-{i}"))
                .role("button")
                .label(name.clone())
                .w_full()
                .h(42.)
                .px(10.)
                .gap(8.)
                .center_y()
                .focusable(true)
                .press_on_return()
                .focus_border(t::accent())
                .fill(if p.own || expanded {
                    rune::Color::srgb(0x29251a)
                } else {
                    t::surface()
                })
                .hover_fill(t::muted())
                .on_press(move |s: &mut Shell| toggle_row(s, i))
                .child(
                    row()
                        .w(42.)
                        .center()
                        .child(text(cell(standing)).font(display_style(20.)).color(color)),
                )
                .child(identity)
                .child(health)
                .child(row().w(board_width).center().child(copy(
                    cell(units),
                    13.,
                    650.,
                    t::primary(),
                )))
                .child(
                    rune::icon(
                        if expanded {
                            &VAL_DISCLOSURE_UP
                        } else {
                            &VAL_DISCLOSURE_DOWN
                        },
                        13.,
                    )
                    .color(t::secondary())
                    .a11y_hidden(),
                );
            group = group.child(separator()).child(line);
            if expanded {
                group = group.child(nonval_detail(s, active, p, &name, shown_recent));
            }
        }
        view = view.child(group);
    }
    view
}

pub(crate) fn view(s: &Shell, active: &Live) -> El {
    let l = s.language;
    let private = s.accounts.private_mode();
    let valorant = active.scene == Scene::Valorant;
    let reorderable = valorant && s.live_reorder.matches(active.reorder_scope.as_ref());
    let sources = ValorantSources::from_teams(&active.teams);
    let legacy_recent = !valorant
        && active
            .teams
            .iter()
            .any(|team| team.rows.iter().any(|p| p.recent_count.unwrap_or(0) > 0));
    let compare = if valorant {
        sources.compare()
    } else {
        legacy_recent
    };
    let show_stats = !valorant || sources.show_stats();
    let shown_recent = if valorant {
        sources.use_recent(s.live_recent)
    } else {
        s.live_recent && legacy_recent
    };
    let table_format = format(active.scene);
    let dims = table_format.row_height();
    let labels: &[&str] = match active.scene {
        Scene::Valorant => &["", "K/D/A", "ACS", "ADR", "HS%"],
        Scene::League => &["Champion", "K/D/A", "Niv.", "CS", "Gold"],
        _ => &["#", "HP", "Board"],
    };
    let mut info = row().h(35.).gap(4.).center_y();
    if valorant && shown_recent && !compare {
        let avg = [
            "Averages from recent games",
            "Moyennes des parties récentes",
            "최근 게임 평균",
        ][l];
        info = info
            .child(el().grow(1.0))
            .child(subdued(avg).key("live-stats-recent-only"));
    }
    if compare {
        info = info.child(el().grow(1.0));
        for (is_recent, key, label) in [
            (false, "live-stats-match", ["Match", "Partie", "경기"][l]),
            (
                true,
                "live-stats-recent",
                ["Recent games", "Parties récentes", "최근 경기"][l],
            ),
        ] {
            let selected = shown_recent == is_recent;
            info = info.child(
                peaks_rune::native_ui::selected_action(key, label, selected)
                    .h(32.0)
                    .checked(selected)
                    .child(text(label).color(t::selected_foreground(selected)))
                    .on_press(move |s: &mut Shell| {
                        crate::mark_qa(5);
                        s.live_recent = is_recent;
                        if !valorant {
                            s.live_selected = None;
                        }
                    }),
            );
        }
    }
    if reorderable && s.live_reorder.changed() {
        let reset = ["Reset order", "Réinitialiser l’ordre", "순서 초기화"][l];
        info = info.child(
            action("live-reorder-reset", reset)
                .h(32.0)
                .child(body(reset))
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    if live_order_allowed(s)
                        && let Some(notice) = s.live_reorder.reset()
                    {
                        let ring = tx.focus_visible();
                        announce_order(tx, notice, s.language);
                        tx.focus_when_shown(SCOPE, ring);
                    }
                }),
        );
    }
    let mut result = col().key(SCOPE).w_full().gap(12.0);
    if compare || (valorant && shown_recent) || (reorderable && s.live_reorder.changed()) {
        result = result.child(info);
    }
    if !valorant {
        let content = if active.scene == Scene::League {
            league_cards(s, active, result, shown_recent)
        } else {
            tft_ladder(s, active, result, shown_recent)
        };
        return col()
            .key("live-roster-scroll")
            .grow(1.)
            .w_full()
            .min_h(0.)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .child(content);
    }
    if valorant {
        // Programmatic fallback if a returning player left the roster, not
        // another Tab stop while the two row actions are present.
        result = result
            .role("region")
            .label(["Scoreboard", "Tableau des scores", "점수판"][l])
            .focusable(true)
            .tab_index(-1);
    }
    let side_by_side = active.scene == Scene::Valorant && active.teams.len() == 2;

    let gap_is_compact =
        rune::memo::layout_with(SCOPE, |r| r[2] <= COMPACT_ROSTER_MAX).unwrap_or(true);
    let mut paired = shared::live_paired(gap_is_compact);

    let mut idx = 0;
    for (team_index, team) in active.teams.iter().enumerate() {
        let label = if active.scene == Scene::Tft {
            ["Standings", "Classement", "순위"][l]
        } else if team.rows.iter().any(|p| p.own) {
            ["Your team", "Ton équipe", "아군"][l]
        } else if active.teams.iter().any(|t| t.rows.iter().any(|p| p.own)) {
            ["Opponents", "Adversaires", "적군"][l]
        } else {
            ["Team", "Équipe", "팀"][l]
        };
        let tone = if side_by_side {
            if team.rows.iter().any(|r| r.own) {
                rune::Color::srgb(0x132723)
            } else {
                rune::Color::srgb(0x301a1f)
            }
        } else {
            t::muted()
        };

        let team_key = format!("live-team-{team_index}");
        let inline_width = if valorant {
            // Borderless Electron roster; only the outer screen has a frame.
            rune::memo::layout_with(&team_key, |r| (r[2] - 2.).max(0.))
        } else {
            None
        };
        let gutter = if reorderable {
            VAL_MAIN_GUTTER
        } else if valorant {
            valorant_gutter(inline_width)
        } else {
            0.0
        };
        let shown = if valorant {
            inline_width
                .map(ShownMetrics::for_team)
                .unwrap_or(ShownMetrics::COMPACT)
        } else {
            ShownMetrics {
                hs: true,
                adr: true,
            }
        };
        let labels = if active.scene == Scene::Valorant {
            &labels[..shown.visible_columns()]
        } else {
            labels
        };

        let ink = team_ink(team_side(active, team));
        let mut group = col()
            .key(team_key)
            .w_full()
            .role("list")
            .label(label)
            .fill(t::card())
            .child(el().w_full().h(1.).fill(ink))
            .child(
                row()
                    .w_full()
                    .h(table_format.team_heading() - 1.)
                    .center_y()
                    .px(16.)
                    .fill(tone)
                    .child(
                        text(label.to_uppercase())
                            .font(display_style(20.))
                            .color(ink),
                    ),
            );
        if show_stats {
            let mut columns = row()
                .w_full()
                .h(table_format.metric_heading())
                .fill(t::surface())
                .center_y()
                .px(8.0)
                .child(el().grow(1.0))
                .child(table_line(
                    active.scene,
                    labels.iter().map(|s| s.to_string()).collect(),
                    true,
                ));
            if valorant {
                columns = columns.child(el().w(gutter));
            }
            group = group.child(columns);
        }
        if side_by_side {
            group = group.w(0.0).grow(1.0).min_w(0.0);
        }
        let shown_rows = if reorderable {
            s.live_reorder
                .team(team_index)
                .expect("authorized team")
                .iter()
                .map(|&raw| {
                    team.rows
                        .iter()
                        .find(|p| p.source_slot == raw)
                        .expect("authorized row")
                })
                .collect::<Vec<_>>()
        } else {
            team.rows.iter().collect()
        };
        for p in shown_rows {
            let i = if reorderable {
                s.live_reorder.anchor(p.source_slot).unwrap_or(idx)
            } else {
                idx
            };
            idx += 1;
            let name = display_name(p, private, l);
            let st = if shown_recent { &p.recent } else { &p.metrics };
            let shown_kda = if active.scene == Scene::Valorant {
                if shown_recent {
                    recent_kda(p)
                } else {
                    current_kda(p)
                }
            } else {
                kda(st)
            };
            let mut values = match active.scene {
                Scene::Valorant => vec![
                    String::new(),
                    shown_kda.clone(),
                    cell(per(st[4], st[3])),
                    cell(per(st[5], st[3])),
                    headshot(st).map_or_else(|| "—".into(), |n| format!("{n}%")),
                ],
                Scene::League => vec![
                    p.agent.clone().unwrap_or_default(),
                    kda(st),
                    cell(st[12]),
                    cell(st[14]),
                    cell(st[13]),
                ],
                _ => vec![cell(st[9]), cell(st[10]), cell(st[11])],
            };
            if active.scene == Scene::Valorant {
                values.truncate(shown.visible_columns());
            }
            let mut btn = row()
                .key(format!("live-row-{i}"))
                .w_full()
                .role(if valorant { "group" } else { "button" })
                .label(&name)
                .h(dims)
                .pl(if side_by_side { 1. } else { 6. })
                .pr(6.)
                .center_y()
                .gap(VAL_ROW_GAP)
                .hover_fill(t::muted());
            if side_by_side && p.own {
                btn = btn.fill(rune::Color::srgb(0x172a27));
            }
            let mut person = col().grow(1.0).min_w(0.0).child(
                copy(
                    name.split('#').next().unwrap_or(&name),
                    14.,
                    650.,
                    t::primary(),
                )
                .w_full()
                .truncate(),
            );

            let mut secondary = row().key("live-player-secondary").gap(6.0).center_y();
            let show_agent = !side_by_side
                || p.agent.as_deref().is_none_or(|a| {
                    s.live_art
                        .as_ref()
                        .is_none_or(|art| !art.portraits.contains_key(a))
                });
            if show_agent {
                if let Some(a) = &p.agent {
                    secondary = secondary.child(subdued(a));
                }
            }
            if p.own {
                secondary = secondary.child(copy(["YOU", "TOI", "\u{B098}"][l], 11., 700., ink));
            }
            if let Some(number) = p.party {
                secondary = secondary.child(party_badge(number, l));
            }
            if p.own || p.party.is_some() || (show_agent && p.agent.is_some()) {
                person = person.child(secondary);
            }

            if valorant {
                let origin = Origin {
                    row: i,
                    source_slot: p.source_slot,
                };
                let mut identity = row().grow(1.0).min_w(0.0).h(dims).gap(8.).center_y();
                if side_by_side {
                    let agent = p.agent.as_deref();
                    let width = if inline_width.is_some_and(|w| w > 420.) {
                        48.
                    } else {
                        44.
                    };
                    identity = identity.child(valorant_portrait(
                        agent.and_then(|a| s.live_art.as_ref()?.portraits.get(a)),
                        agent,
                        width,
                        tone,
                        if p.own {
                            rune::Color::srgb(0x172a27)
                        } else {
                            t::card()
                        },
                        ink,
                    ));
                }
                if profile_allowed(p, private) {
                    let expected = p.name.clone();
                    identity = identity
                        .key(origin.key())
                        .role("button")
                        .label(&name)
                        .focusable(true)
                        .press_on_return()
                        .focus_border(t::accent())
                        .on_press(move |s: &mut Shell, tx: &mut Tx| {
                            player_preview::open_from_live(s, tx, &expected, origin);
                        });
                }
                btn = btn.child(identity.child(person));
            } else {
                btn = btn.child(person);
            }
            if side_by_side {
                let rank = p.rank.as_deref();
                if inline_width.is_none_or(|w| w > 322.) {
                    let slot = if inline_width.is_some_and(|w| w > 420.) {
                        48.
                    } else {
                        38.
                    };
                    btn = btn.child(row().w(slot).shrink_by(0.).center().child(icon(
                        rank.and_then(|r| s.live_art.as_ref()?.ranks.get(r)),
                        32.,
                        rank,
                    )));
                }
            }
            if show_stats {
                btn = btn.child(table_line(active.scene, values, false));
            }
            let expanded = s.live_selected == Some(i);
            let btn = if valorant {
                let lane_width = gutter - VAL_ROW_GAP;
                let half = if reorderable {
                    lane_width / 2.0
                } else {
                    lane_width
                };
                let chevron = row()
                    .key(format!("live-disclosure-{i}"))
                    .role("button")
                    .label(valorant_disclosure_label(&name, expanded, l))
                    .w(half)
                    .h(32.0)
                    .center()
                    .focusable(true)
                    .press_on_return()
                    .focus_border(t::accent())
                    .child(valorant_disclosure_glyph(half + VAL_ROW_GAP, expanded))
                    .on_press(move |s: &mut Shell| toggle_row(s, i));
                let lane = row()
                    .key("live-actions-gutter")
                    .w(lane_width)
                    .h(32.0)
                    .center_y();
                let lane = if reorderable {
                    lane.child(order_control(s, team_index, p, &name, i, half))
                } else {
                    lane
                };
                btn.child(lane.child(chevron))
            } else {
                btn.focusable(true)
                    .press_on_return()
                    .focus_border(t::accent())
                    .on_press(move |s: &mut Shell| toggle_row(s, i))
            };
            let drop_here = reorderable && s.live_reorder.is_drag_target(team_index, p.source_slot);
            let mut line = el()
                .key(format!("live-row-separator-{i}"))
                .w_full()
                .h(1.0)
                .fill(rune::Color::srgb(0x28292b));
            if drop_here {
                line = line.child(
                    el().key("live-reorder-drop-indicator")
                        .a11y_hidden()
                        .w_full()
                        .h(1.0)
                        .fill(t::accent()),
                );
            }
            let btn = if reorderable {
                order_drop_target(btn, team_index, p.source_slot)
            } else {
                btn
            };
            group = group.child(line).child(btn);
            if s.live_selected == Some(i) {
                let detail = match active.scene {
                    Scene::Tft => detail_values(&name, format!("{} HP",cell(st[10])),p.units.join(", ")),
                    _ => detail_values(&name,p.agent.as_deref().unwrap_or("—").to_owned(),shown_kda),
                };
                let mut detail_row = row()
                    .key("live-roster-detail")
                    .role("status")
                    .h(38.0)
                    .center_y()
                    .px(12.0)
                    .gap(8.0)
                    .child(detail.grow(1.).min_w(0.));

                if active.scene == Scene::Valorant && show_stats {
                    if !shown.adr {
                        detail_row = detail_row.child(
                            subdued(format!("ADR {}", cell(per(st[5], st[3]))))
                                .key("live-adr-detail"),
                        );
                    }
                    if !shown.hs {
                        let value = headshot(st).map_or_else(|| "—".into(), |n| format!("{n}%"));
                        detail_row =
                            detail_row.child(subdued(format!("HS% {value}")).key("live-hs-detail"));
                    }
                }

                if !valorant && profile_allowed(p, private) {
                    let source = p.name.clone();
                    let profile = ["Profile", "Profil", "\u{D504}\u{B85C}\u{D544}"][l];
                    detail_row = detail_row.child(
                        action("live-open-player", profile)
                            .h(32.0)
                            .child(body(profile))
                            .on_press(move |s: &mut Shell| s.open_player_preview(&source)),
                    );
                }
                group = group.child(detail_row);
            }
        }
        if side_by_side {
            paired = paired.child(group);
        } else {
            result = result.child(group);
        }
    }
    let result = if side_by_side {
        result.child(paired)
    } else {
        result
    };
    col()
        .key("live-roster-scroll")
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_match_keys_and_unknown_fields() {
        let v = Scene::Valorant.fixture().unwrap();
        let state = json!({"gameDetected":true,"locked":false,"currentMatch":v});
        let live = Live::project(Scene::Valorant, &state).unwrap();
        assert_eq!(live.title(), "Abyss");
        assert_eq!(live.teams[0].rows.len(), 5);
        assert_eq!(
            live.teams[0]
                .rows
                .iter()
                .map(|r| r.agent.as_deref())
                .collect::<Vec<_>>(),
            vec![
                Some("Jett"),
                Some("Raze"),
                Some("Sova"),
                Some("Omen"),
                Some("Sage")
            ]
        );
        assert_eq!(
            live.teams[1]
                .rows
                .iter()
                .map(|r| r.agent.as_deref())
                .collect::<Vec<_>>(),
            vec![
                Some("Reyna"),
                Some("Breach"),
                Some("Fade"),
                Some("Viper"),
                Some("Cypher")
            ]
        );

        assert!(live.score().is_none());
        assert!(!format!("{live:?}").contains("dusk"));
        assert!(Live::project(Scene::Tft, &state).is_err());
    }
    #[test]
    fn streamer_reference_18_preserves_role_order_seeds_and_ten_scorelines() {
        let v = Scene::Valorant.fixture().unwrap();
        let state = json!({"gameDetected":true,"locked":false,"currentMatch":v});
        let live = Live::project(Scene::Valorant, &state).unwrap();
        let rows: Vec<_> = live.teams.iter().flat_map(|team| &team.rows).collect();
        let projection: Vec<_> = rows
            .iter()
            .map(|p| {
                (
                    p.alias_index + 1,
                    kda(&p.metrics),
                    per(p.metrics[4], p.metrics[3]),
                    per(p.metrics[5], p.metrics[3]),
                )
            })
            .collect();
        let expected = [
            (7, "14 / 11 / 3", 259, 165),
            (8, "12 / 11 / 5", 275, 176),
            (9, "11 / 9 / 11", 224, 145),
            (1, "18 / 8 / 5", 315, 190),
            (5, "6 / 9 / 12", 146, 96),
            (10, "16 / 12 / 3", 290, 185),
            (11, "10 / 11 / 10", 211, 141),
            (12, "8 / 12 / 6", 180, 116),
            (13, "11 / 12 / 8", 222, 151),
            (14, "3 / 14 / 2", 64, 40),
        ];
        assert_eq!(
            projection,
            expected.map(|(i, k, a, d)| (i, k.to_owned(), Some(a), Some(d)))
        );
        assert_eq!(
            rows.iter()
                .filter(|p| p.own)
                .map(|p| display_name(p, true, 1))
                .collect::<Vec<_>>(),
            ["Joueur 1"]
        );
        assert!(
            rows.iter()
                .all(|p| display_name(p, true, 1).starts_with("Joueur ")
                    && !display_name(p, true, 1).contains("#"))
        );
    }

    #[test]
    fn streamer_parties_follow_bridge_fixture_membership_not_sorted_positions() {
        let v = Scene::Valorant.fixture().unwrap();
        let state = json!({"gameDetected":true,"locked":false,"currentMatch":v});
        let live = Live::project(Scene::Valorant, &state).unwrap();
        let parties: Vec<_> = live
            .teams
            .iter()
            .flat_map(|team| {
                team.rows
                    .iter()
                    .filter_map(|row| row.party.map(|n| (row.alias_index + 1, n)))
            })
            .collect();
        assert_eq!(parties, [(9, 1), (1, 1), (10, 2), (14, 2)]);
        let mut unknown = state;
        for player in unknown["currentMatch"]["teams"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .flat_map(|team| team["players"].as_array_mut().unwrap())
        {
            player.as_object_mut().unwrap().remove("partyId");
        }
        unknown["currentMatch"]["teams"][0]["players"][1]["partyId"] = json!("singleton");
        let live = Live::project(Scene::Valorant, &unknown).unwrap();
        assert!(
            live.teams
                .iter()
                .flat_map(|team| &team.rows)
                .all(|row| row.party.is_none())
        );
    }

    #[test]
    fn valorant_compact_columns_remain_available_via_disclosure() {
        for (width, compact_columns) in
            [(400.0, 3), (420.0, 3), (420.01, 4), (476.0, 4), (476.01, 5)]
        {
            assert_eq!(
                ShownMetrics::for_team(width).visible_columns(),
                compact_columns
            );
        }
        let v = Scene::Valorant.fixture().unwrap();
        let live = Live::project(
            Scene::Valorant,
            &json!({"gameDetected":true,"locked":false,"currentMatch":v}),
        )
        .unwrap();
        let omen = &live.teams[0].rows[3];
        assert_eq!(per(omen.metrics[5], omen.metrics[3]), Some(190));
        assert_eq!(headshot(&omen.metrics), Some(35));
    }

    #[test]
    fn valorant_profile_origin_rejects_private_hidden_and_replaced_roster_rows() {
        let v = Scene::Valorant.fixture().unwrap();
        let state = json!({"gameDetected": true, "locked": false, "currentMatch": v});
        let mut live = Live::project(Scene::Valorant, &state).unwrap();
        let origin = Origin {
            row: 0,
            source_slot: live.teams[0].rows[0].source_slot,
        };
        let original = live.teams[0].rows[0].name.clone();
        assert_eq!(original, "zephyr#WIND");
        assert!(origin.matches(&live, &original, false));
        assert!(!origin.matches(&live, &original, true));
        assert!(!origin.matches(&live, "Joueur 7", false));
        live.teams[0].rows[0].hidden = true;
        assert!(!origin.matches(&live, &original, false));
        live.teams[0].rows.swap(0, 1);
        assert!(!origin.matches(&live, &original, false));
        assert_eq!(
            valorant_disclosure_label("Joueur 7", true, 1),
            "Masquer les statistiques de Joueur 7"
        );
    }

    #[test]
    fn valorant_controls_align_with_header_without_forcing_a_wide_gutter() {
        assert_eq!(valorant_gutter(None), 40.0);
        assert_eq!(valorant_gutter(Some(378.0)) - VAL_ROW_GAP, 34.0);
        assert_eq!(valorant_gutter(Some(474.0)) - VAL_ROW_GAP, 34.0);
        assert_eq!(valorant_gutter(Some(322.0)) - VAL_ROW_GAP, 18.0);
    }

    #[test]
    fn valorant_sources_choose_real_current_or_recent_data_not_placeholders() {
        let v = Scene::Valorant.fixture().unwrap();
        let state = json!({"gameDetected": true, "locked": false, "currentMatch": v});
        let mut live = Live::project(Scene::Valorant, &state).unwrap();
        let both = ValorantSources::from_teams(&live.teams);
        assert!(
            both.compare(),
            "reference 17 still starts with both sources"
        );
        assert!(!both.use_recent(false));
        assert!(both.use_recent(true));

        for p in live.teams.iter_mut().flat_map(|t| &mut t.rows) {
            p.metrics = [None; 15];
            p.match_score_reported = false;
            p.match_score_kda = None;
        }
        let history_only = ValorantSources::from_teams(&live.teams);
        assert_eq!(
            history_only,
            ValorantSources {
                current: false,
                recent: true
            }
        );
        assert!(
            history_only.use_recent(false),
            "default cannot select an unavailable match"
        );
        assert!(!history_only.compare());

        for p in live.teams.iter_mut().flat_map(|t| &mut t.rows) {
            p.recent = [None; 15];
            p.recent_loading = false;
            p.recent_count = Some(10);
        }
        let missing = ValorantSources::from_teams(&live.teams);
        assert!(
            !missing.show_stats(),
            "matchesPlayed alone is not a displayed stat"
        );
        assert!(!missing.use_recent(true));

        live.teams[0].rows[0].metrics[0] = Some(0);
        let zero = ValorantSources::from_teams(&live.teams);
        assert_eq!(
            zero,
            ValorantSources {
                current: true,
                recent: false
            }
        );
        assert!(
            !zero.use_recent(true),
            "real zero stays current even with a previous recent preference"
        );

        live.teams[0].rows[0].recent_loading = true;
        assert!(
            ValorantSources::from_teams(&live.teams).compare(),
            "a pending visible history is a real source"
        );
    }

    #[test]
    fn valorant_score_and_recent_kda_keep_zero_and_absence_distinct() {
        let v = Scene::Valorant.fixture().unwrap();
        let state = json!({"gameDetected": true, "locked": false, "currentMatch": v});
        let mut live = Live::project(Scene::Valorant, &state).unwrap();
        let p = &mut live.teams[0].rows[0];
        p.metrics = [None; 15];
        p.match_score_kda = score_kda(" 12 / 0 / 4 ");
        assert_eq!(current_kda(p), "12 / 0 / 4");
        p.metrics[0] = Some(0);
        assert_eq!(
            current_kda(p),
            format!("0 / {} / {}", cell(None), cell(None))
        );
        assert_eq!(score_kda("12/0/4/1"), None);
        assert_eq!(score_kda("+12/0/4"), None);
        assert_eq!(score_kda("12/0/"), None);

        p.recent = [None; 15];
        assert_eq!(recent_kda(p), cell(None));
        (p.recent[0], p.recent[1], p.recent[2], p.recent_count) =
            (Some(106), Some(73), Some(32), Some(5));
        assert_eq!(recent_kda(p), "21.2 / 14.6 / 6.4");
        (p.recent[0], p.recent[1], p.recent[2]) = (Some(10), Some(0), None);
        assert_eq!(recent_kda(p), format!("2 / 0 / {}", cell(None)));
        p.recent_count = None;
        assert_eq!(recent_kda(p), format!("10 / 0 / {}", cell(None)));
    }

    #[test]
    fn privacy_and_missing_stats_do_not_fabricate_values() {
        let p = Player {
            name: "synthetic#DEMO".into(),
            agent: None,
            rank: None,
            own: false,
            hidden: false,
            alias_index: 6,
            source_slot: 0,
            party: None,
            metrics: [None; 15],
            recent: [None; 15],
            recent_count: None,
            recent_loading: false,
            match_score_reported: false,
            match_score_kda: None,
            units: vec![],
        };
        assert_eq!(display_name(&p, true, 1), "Joueur 7");
        assert_eq!(kda(&p.metrics), "—");
        assert_eq!(per(Some(400), Some(0)), None);
        assert_eq!(headshot(&p.metrics), None);
    }
}
