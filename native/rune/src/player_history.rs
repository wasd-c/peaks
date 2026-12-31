//! Bounded projection of the player's existing search reply; no second protocol.
use serde_json::Value;
use std::{cmp::Reverse, collections::HashSet, fmt, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Game {
    Valorant,
    League,
    Tft,
}
impl Game {
    const ALL: [Self; 3] = [Self::Valorant, Self::League, Self::Tft];
    fn parse(value: &Value) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|g| value.as_str() == Some(g.name()))
    }
    fn name(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT",
            Self::League => "League of Legends",
            Self::Tft => "Teamfight Tactics",
        }
    }
    fn short(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT",
            Self::League => "LoL",
            Self::Tft => "TFT",
        }
    }
}
const LIMIT: usize = 100;
fn field(value: &Value) -> Option<String> {
    let candidate = value.as_str()?.trim();
    (!candidate.is_empty()
        && candidate.chars().count() <= 128
        && candidate.chars().all(|c| !c.is_control()))
    .then(|| candidate.to_owned())
}
fn visible(value: &Value, key: &str) -> String {
    field(&value[key]).unwrap_or_default()
}
fn duration(value: &Value) -> Option<String> {
    field(&value["duration"]).or_else(|| {
        value["durationSeconds"]
            .as_u64()
            .filter(|n| (1..=86400).contains(n))
            .map(|n| format!("{}:{:02}", n / 60, n % 60))
    })
}
fn id_matches(name: &str, exact: &str) -> bool {
    name.trim().to_lowercase() == exact
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Member {
    label: Option<String>,
    character: String,
    score: String,
    stats: Vec<(&'static str, u32)>,
    subject: bool,
}
impl Member {
    fn parse(value: &Value, exact: &str) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        if value["hidden"].as_bool() == Some(true) {
            return Some(Self {
                label: None,
                character: String::new(),
                score: String::new(),
                stats: vec![],
                subject: false,
            });
        }
        let label = field(&value["riotId"]).or_else(|| field(&value["name"]))?;
        let subject = id_matches(&label, exact);
        const STATS: [&str; 11] = [
            "kills",
            "deaths",
            "assists",
            "combatScore",
            "roundsPlayed",
            "damage",
            "minions",
            "gold",
            "vision",
            "level",
            "placement",
        ];
        Some(Self {
            label: Some(label),
            character: visible(value, "agent"),
            score: visible(value, "score"),
            stats: STATS
                .into_iter()
                .filter_map(|s| {
                    u32::try_from(value["stats"][s].as_u64()?)
                        .ok()
                        .map(|n| (s, n))
                })
                .collect(),
            subject,
        })
    }
    fn stat(&self, key: &str) -> Option<u32> {
        self.stats
            .iter()
            .find_map(|(k, v)| (*k == key).then_some(*v))
    }
    fn short_score(&self) -> String {
        if !self.score.is_empty() {
            return self.score.clone();
        }
        if let Some(rank) = self.stat("placement") {
            return format!("#{rank}");
        }
        match (
            self.stat("kills"),
            self.stat("deaths"),
            self.stat("assists"),
        ) {
            (Some(k), Some(d), Some(a)) => format!("{k} / {d} / {a}"),
            _ => String::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Team {
    label: String,
    players: Vec<Member>,
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Match {
    game: Game,
    result: String,
    delta: String,
    map: String,
    mode: String,
    score: String,
    played_at: String,
    timestamp: Option<u64>,
    duration: Option<String>,
    teams: Vec<Team>,
}
impl fmt::Debug for Match {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryMatch")
            .field("game", &self.game.name())
            .finish_non_exhaustive()
    }
}
impl Match {
    pub(crate) fn poster_summary(&'static self) -> Option<crate::match_poster_preview::Summary> {
        use crate::match_poster_preview::{Outcome, Summary};
        if self.game != Game::Valorant || self.map != "Abyss" {
            return None;
        }
        let player = self.subject()?;
        let mut points = self
            .score
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty());
        let score = [points.next()?.parse().ok()?, points.next()?.parse().ok()?];
        if points.next().is_some() {
            return None;
        }
        let ratio = |k| {
            player
                .stat(k)
                .zip(player.stat("roundsPlayed"))
                .filter(|(_, r)| *r > 0)
                .and_then(|(n, r)| u16::try_from(n.saturating_add(r / 2) / r).ok())
        };
        Some(Summary {
            game: self.game.name(),
            result: match self.result.as_str() {
                "Win" | "Victory" => Outcome::Win,
                "Loss" | "Defeat" => Outcome::Loss,
                "Tie" | "Draw" => Outcome::Draw,
                _ => return None,
            },
            map: Some(self.map.as_str()),
            mode: self.mode.as_str(),
            score,
            player: player.label.as_deref(),
            character: Some(player.character.as_str()),
            kda: ["kills", "deaths", "assists"]
                .map(|k| player.stat(k).and_then(|n| u16::try_from(n).ok()))
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .and_then(|v| v.try_into().ok()),
            combat_score: ratio("combatScore"),
            damage_per_round: ratio("damage"),
            tags: crate::preview_abyss_fixture::subject_fixture()
                .filter(|value| {
                    completed_abyss().is_some_and(|known| std::ptr::eq(self, known))
                        && value["riotId"].as_str() == player.label.as_deref()
                        && value["agent"].as_str() == Some(player.character.as_str())
                })
                .map_or(
                    crate::preview_rating_tags::Tags::EMPTY,
                    crate::preview_rating_tags::Tags::project,
                ),
        })
    }
    fn subject(&self) -> Option<&Member> {
        self.teams
            .iter()
            .flat_map(|t| &t.players)
            .find(|p| p.subject)
    }
    fn parse(value: &Value, exact: &str) -> Option<Self> {
        let game = Game::parse(&value["game"])?;
        let result = field(&value["result"])?;
        let mut teams = Vec::new();
        if let Some(raw) = value["teams"].as_array() {
            if raw.len() > 16 {
                return None;
            }
            for team in raw {
                let players = team["players"].as_array()?;
                if players.len() > 32 {
                    return None;
                }
                teams.push(Team {
                    label: visible(team, "name"),
                    players: players
                        .iter()
                        .filter_map(|p| Member::parse(p, exact))
                        .collect(),
                });
            }
        }
        // A populated roster comes with exact identity evidence. Never take
        // another participant's "self" marker as the selected Riot ID.
        if !teams.is_empty()
            && teams
                .iter()
                .flat_map(|t| &t.players)
                .filter(|p| p.subject)
                .count()
                != 1
        {
            return None;
        }
        Some(Self {
            game,
            result,
            delta: visible(value, "delta"),
            map: visible(value, "map"),
            mode: visible(value, "mode"),
            score: visible(value, "score"),
            played_at: visible(value, "playedAt"),
            timestamp: value["playedAtTimestamp"].as_u64().filter(|v| *v > 0),
            duration: duration(value),
            teams,
        })
    }
}

/// Search returns the owned/selected player's summary rows; rosters with the
/// wrong or ambiguous exact identity are ignored, even when marked self.
pub(crate) fn project(hit: &Value, exact: &str) -> Arc<[Match]> {
    let Some(rows) = hit["matches"].as_array().filter(|r| r.len() <= LIMIT) else {
        return Arc::default();
    };
    let exact = exact.trim().to_lowercase();
    let mut keys = HashSet::new();
    let mut matches: Vec<_> = rows
        .iter()
        .filter_map(|v| {
            let entry = Match::parse(v, &exact)?;
            let key = if let Some(id) = field(&v["id"]) {
                (entry.game, true, id)
            } else {
                // Same fallback fields as mergeRiotProfile; keep game in the key.
                (
                    entry.game,
                    false,
                    serde_json::json!([v["playedAt"], v["map"], v["mode"], v["score"], v["agent"]])
                        .to_string(),
                )
            };
            keys.insert(key).then_some(entry)
        })
        .collect();
    matches.sort_by_key(|m| Reverse(m.timestamp));
    Arc::from(matches)
}

pub(crate) fn completed_abyss() -> Option<&'static Match> {
    static ABYSS: std::sync::OnceLock<Option<Match>> = std::sync::OnceLock::new();
    ABYSS
        .get_or_init(|| {
            let source: Value =
                serde_json::from_str(include_str!("../fixtures/player-history.json")).ok()?;
            let first = source.as_array()?.iter().find(|row| row["id"] == "v-1")?;
            Match::parse(first, "aurélïne#euw")
        })
        .as_ref()
}

pub(crate) fn add_to_fixture(rows: &Value, hit: &mut Value) {
    let Some(id) = hit["riotId"].as_str().map(str::to_lowercase) else {
        return;
    };
    let Some(rows) = rows.as_array() else {
        return;
    };
    // These are exact participants in Electron's literal demo declarations.
    // No browser fallback that relabels another player's entire history.
    if !matches!(id.as_str(), "aurélïne#euw" | "lumen#soft") {
        return;
    }
    let history: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["teams"].as_array().is_some_and(|teams| {
                teams.iter().any(|team| {
                    team["players"].as_array().is_some_and(|roster| {
                        roster.iter().any(|p| {
                            p["riotId"]
                                .as_str()
                                .or(p["name"].as_str())
                                .is_some_and(|s| id_matches(s, &id))
                        })
                    })
                })
            })
        })
        .cloned()
        .collect();
    hit["matches"] = Value::Array(history);
    if id == "lumen#soft" {
        // The base match delta/W/L is for Aurélène. For Lumen, retain the
        // verified team outcome, but do not attribute another player's RR.
        if let Some(history) = hit["matches"].as_array_mut() {
            for row in history {
                row.as_object_mut().unwrap().remove("delta");
                // The second demo replay reports Loss while its shared team
                // template's "won" says true. The owner's stored verdict wins;
                // these exact two participants share that team in all 3 rows.
                // We display the match's stored verdict, not the team template's won flag.
            }
        }
    }
}

use crate::{Shell, action, body, panel, subdued, theme as t};
use rune::{El, row, text};
const TITLE: [&str; 3] = ["Recent matches", "Parties récentes", "최근 경기"];
const ALL: [&str; 3] = ["All games", "Tous les jeux", "모든 게임"];
const EMPTY: [&str; 3] = [
    "No verified demo history",
    "Aucun historique de démo vérifié",
    "확인된 데모 기록 없음",
];
const BACK: [&str; 3] = [
    "Back to history",
    "Retour à l’historique",
    "경기 기록으로 돌아가기",
];
const UNAVAILABLE: [&str; 3] = [
    "Players unavailable",
    "Joueurs indisponibles",
    "플레이어 정보 없음",
];
const UNKNOWN: [&str; 3] = ["Hidden player", "Joueur masqué", "숨겨진 플레이어"];

#[derive(Default)]
pub(crate) struct Selection {
    game: Option<Game>,
    picked: Option<usize>,
}
fn text_label(m: &Match, lang: usize) -> &str {
    match m.result.as_str() {
        "Win" | "Victory" => ["Victory", "Victoire", "승리"][lang],
        "Loss" | "Defeat" => ["Defeat", "Défaite", "패배"][lang],
        "Placement" => ["Placement", "Classement", "순위"][lang],
        "Top 4" => "Top 4",
        other => other,
    }
}
fn name(m: &Match) -> &str {
    if m.map.is_empty() {
        m.game.name()
    } else {
        &m.map
    }
}
fn h3(label: &str) -> El {
    text(label)
        .role("heading")
        .level(3)
        .font(rune::tok::TextStyle::new(17., 600.))
        .color(t::primary())
}
fn pushed_button(id: impl Into<String>, label: &str, selected: bool) -> El {
    history_button(id, label)
        .fill(if selected { t::muted() } else { t::card() })
        .child(body(label))
}
fn history_button(id: impl Into<String>, label: impl Into<String>) -> El {
    row()
        .key(id.into())
        .label(label.into())
        .role("button")
        .focusable(true)
        .press_on_return()
        .h(t::step(10.0))
        .px(t::step(3.0))
        .center_y()
        .radius(t::step(2.0))
        .fill(t::card())
        .hover_fill(t::muted())
}
pub(crate) fn view(rows: &[Match], state: &Selection, l: usize) -> El {
    if let Some((index, m)) = state.picked.and_then(|i| rows.get(i).map(|m| (i, m))) {
        return detail(index, m, l);
    }
    let mut tabs = row().gap(8.).child(
        pushed_button("player-history-all", ALL[l], state.game.is_none()).on_press(
            |s: &mut Shell| {
                if let Some(p) = s.player_profile.as_mut() {
                    p.history.game = None;
                }
            },
        ),
    );
    for (index, g) in Game::ALL.into_iter().enumerate() {
        if rows.iter().any(|m| m.game == g) {
            tabs = tabs.child(
                pushed_button(
                    format!("player-history-game-{index}"),
                    g.short(),
                    state.game == Some(g),
                )
                .on_press(move |s: &mut Shell| {
                    if let Some(p) = s.player_profile.as_mut() {
                        p.history.game = Some(g);
                    }
                }),
            );
        }
    }
    let mut list = panel()
        .key("player-history-list")
        .gap(7.)
        .w_full()
        .child(h3(TITLE[l]));
    if rows.is_empty() {
        return list.child(subdued(EMPTY[l]).role("status"));
    }
    list = list.child(tabs);
    for (i, m) in rows
        .iter()
        .enumerate()
        .filter(|(_, row)| state.game.is_none_or(|g| g == row.game))
    {
        let subject = m.subject().map(Member::short_score).unwrap_or_default();
        let delta = if m.delta.is_empty() { "" } else { &m.delta };
        let shown_score = if m.score.is_empty() {
            &subject
        } else {
            &m.score
        };
        let label = format!(
            "{} · {} · {} · {} {}",
            m.game.short(),
            name(m),
            text_label(m, l),
            shown_score,
            delta
        );
        let mode = if m.mode.is_empty() { "" } else { &m.mode };
        list = list.child(
            history_button(format!("player-history-match-{i}"), label)
                .w_full()
                .h(49.)
                .gap(14.)
                .center_y()
                .child(body(text_label(m, l)))
                .child(body(shown_score))
                .child(subdued(delta))
                .child(subdued(name(m)))
                .child(subdued(mode))
                .child(rune::el().grow(1.0))
                .child(subdued(m.game.short()))
                .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                    if let Some(p) = s.player_profile.as_mut() {
                        p.history.picked = Some(i);
                        tx.scroll_to_instant("player-profile-scroll", 0.0, 0.0);
                        tx.focus("player-history-back", true);
                    }
                }),
        );
    }
    list
}
pub(crate) fn performance(m: &Match, l: usize) -> El {
    let mut out = panel()
        .key("completed-match-performance")
        .w_full()
        .gap(12.)
        .px(12.)
        .py(12.);
    let Some(p) = m.subject() else {
        return out.child(subdued(UNAVAILABLE[l]));
    };
    out = out.child(h3([
        "Match performance",
        "Performances de la partie",
        "경기 성적",
    ][l]));
    let divider = [
        "Average combat score",
        "Score de combat moyen",
        "평균 전투 점수",
    ][l];
    let acs = p
        .stat("combatScore")
        .zip(p.stat("roundsPlayed"))
        .filter(|(_, r)| *r > 0)
        .map(|(n, r)| n / r);
    for (label, value) in [
        ("K/D/A", p.short_score()),
        (divider, acs.map(|n| n.to_string()).unwrap_or_default()),
        (
            ["Damage", "Dégâts", "피해량"][l],
            p.stat("damage").map(|n| n.to_string()).unwrap_or_default(),
        ),
    ] {
        if !value.is_empty() {
            out = out.child(
                row()
                    .gap(10.)
                    .center_y()
                    .child(subdued(label))
                    .child(body(value)),
            );
        }
    }
    out
}

fn detail(index: usize, m: &Match, l: usize) -> El {
    let report = panel()
        .key("player-history-report")
        .w_full()
        .gap(9.)
        .child(
            row()
                .gap(12.)
                .center_y()
                .child(
                    action("player-history-back", BACK[l])
                        .child(body(BACK[l]))
                        .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                            if let Some(p) = s.player_profile.as_mut() {
                                p.history.picked = None;
                                tx.focus(format!("player-history-match-{index}"), true);
                            }
                        }),
                )
                .child(h3(name(m))),
        )
        .child(
            row()
                .gap(12.)
                .center_y()
                .child(body(text_label(m, l)))
                .child(body(&m.score))
                .child(subdued(&m.delta))
                .child(subdued(m.duration.as_deref().unwrap_or("-")))
                .child(subdued(&m.played_at)),
        );
    report.child(scoreboard(m, l))
}

pub(crate) fn scoreboard(m: &Match, l: usize) -> El {
    let mut report = panel()
        .key("completed-match-scoreboard")
        .w_full()
        .gap(6.)
        .px(12.)
        .py(12.);
    if m.teams.is_empty() {
        return report.child(subdued(UNAVAILABLE[l]).role("status"));
    }
    for (team_no, team) in m.teams.iter().enumerate() {
        let label = match team.label.as_str() {
            "Your team" => ["Team 1", "Équipe 1", "1팀"][l],
            "Opponents" => ["Team 2", "Équipe 2", "2팀"][l],
            "Lobby" => ["Lobby", "Salon", "로비"][l],
            other => other,
        };
        report = report.child(h3(label));
        for (i, p) in team.players.iter().enumerate() {
            report = report.child(
                row()
                    .key(format!("player-history-team-{team_no}-{i}"))
                    .w_full()
                    .h(30.)
                    .center_y()
                    .gap(12.)
                    .child(body(p.label.as_deref().unwrap_or(UNKNOWN[l])))
                    .child(subdued(&p.character))
                    .child(rune::el().grow(1.0))
                    .child(body(p.short_score())),
            );
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_identity_survives_across_games_without_borrowed_rating() {
        let source: Value =
            serde_json::from_str(include_str!("../fixtures/player-history.json")).unwrap();
        let mut player = json!({"riotId":"lumen#soft"});
        add_to_fixture(&source, &mut player);
        let matches = project(&player, "LUMEN#soft");
        assert_eq!(matches.len(), 3);
        assert!(
            matches
                .iter()
                .all(|m| m.game == Game::Valorant && m.delta.is_empty())
        );
        assert_eq!(matches[0].subject().unwrap().short_score(), "12 / 11 / 14");
        assert_eq!(matches[1].result, "Loss");
        let mut owner = json!({"riotId":"Aurélïne#EUW"});
        add_to_fixture(&source, &mut owner);
        let matches = project(&owner, "Aurélïne#EUW");
        assert_eq!(matches.len(), 9);
        assert_eq!(matches.iter().filter(|m| m.game == Game::Tft).count(), 3);
        assert_eq!(matches[0].delta, "+21 RR");
    }
    #[test]
    fn abyss_report_has_ten_players_and_uses_recorded_rounds() {
        let m = completed_abyss().expect("Electron Abyss fixture");
        assert_eq!(m.score, "13 \u{2014} 8");
        assert_eq!(m.duration.as_deref(), Some("34:12"));
        assert_eq!(
            m.teams.iter().map(|t| t.players.len()).collect::<Vec<_>>(),
            [5, 5]
        );
        let owner = m.subject().unwrap();
        assert_eq!(owner.short_score(), "24 / 13 / 6");
        assert_eq!(
            owner.stat("combatScore").unwrap() / owner.stat("roundsPlayed").unwrap(),
            318
        );
    }
    #[test]
    fn summary_dedup_empty_stats_zero_and_unrelated_roster() {
        let row = json!({"id":"same","game":"VALORANT","result":"Win","teams":[{"players":[
            {"name":"demo#EU","stats":{"kills":0}},{"name":"Private#Id","hidden":true}]}]});
        let mut duplicate = row.clone();
        duplicate["delta"] = json!("duplicate");
        let rows = json!({"matches":[row,duplicate,
            {"id":"same","game":"League of Legends","result":"Defeat"},
            {"id":"wrong","game":"VALORANT","result":"Win","teams":[{"players":[{"name":"other#EU","self":true}]}]},
            {"game":"VALORANT","result":"Win","teams":[{"players":[{"name":"demo#eu"},{"riotId":"DEMO#EU"}]}]}
        ]});
        let matches = project(&rows, "DEMO#eu");
        assert_eq!(matches.len(), 2);
        let player = matches[0].subject().unwrap();
        assert_eq!(player.stat("kills"), Some(0));
        assert_eq!(player.stat("assists"), None);
        assert_eq!(player.short_score(), "");
        assert!(matches[0].teams[0].players[1].label.is_none());
        assert!(!format!("{matches:?}").contains("demo#EU"));
    }
}
