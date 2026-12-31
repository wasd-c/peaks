//! One fake VALORANT Abyss recap, using Electron's live-to-recorded rule.
//! No Riot process, persistent review keys, wall clock, or background task.

use serde_json::{Value, json};
use std::{sync::OnceLock, time::Duration};

pub(crate) const GAME: &str = "VALORANT";
pub(crate) const MAP: &str = "Abyss";
pub(crate) const MATCH_ID: &str = "preview-post-match-abyss";
pub(crate) const ACCOUNT_ID: &str = "account-a";
const REVIEW_KEY: &str = r#"["VALORANT","preview-post-match-abyss"]"#;
const WAIT_FOR_RECORD: Duration = Duration::from_secs(30 * 60);
const MAX_ACCOUNTS: usize = 64;
const MAX_MATCHES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    Live,
    AwaitingRecord,
    Recorded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FixtureTimeline {
    #[default]
    Present,
    Unavailable,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Review {
    pub key: &'static str,
    pub game: &'static str,
    pub match_id: &'static str,
    pub account_id: &'static str,
    /// Synthetic report and timeline, not a whole Account or any session data.
    pub recorded: Value,
}

#[derive(Default)]
pub(crate) struct Tracker {
    initialized: bool,
    exists_at_start: bool,
    delivered: bool,
    last_sample: Option<Duration>,
    last_live: Option<Duration>,
}

fn identity(value: &Value) -> bool {
    value["game"] == GAME && value["id"] == MATCH_ID
}

fn owned(value: &Value) -> bool {
    matches!(value.get("owned"), None | Some(Value::Bool(true)))
}

fn outside_privacy(state: &Value) -> bool {
    state["locked"].as_bool() == Some(false)
        && matches!(
            state["settings"].get("streamerMode"),
            None | Some(Value::Bool(false))
        )
}

fn matches(value: &Value) -> Option<&[Value]> {
    match value.get("matches") {
        None | Some(Value::Null) => Some(&[]),
        Some(Value::Array(entries)) if entries.len() <= MAX_MATCHES => Some(entries),
        _ => None,
    }
}

fn terminal(value: &Value) -> bool {
    let labels = [
        "win",
        "victory",
        "loss",
        "defeat",
        "draw",
        "tie",
        "top 4",
        "placement",
    ];
    value["result"].as_str().is_some_and(|result| {
        labels
            .iter()
            .any(|label| result.trim().eq_ignore_ascii_case(label))
    }) || (value["freeForAll"].as_bool() == Some(true)
        && value["teams"].as_array().is_some_and(|teams| {
            teams.iter().any(|team| {
                team["players"]
                    .as_array()
                    .is_some_and(|players| !players.is_empty())
            })
        }))
}

impl Tracker {
    /// Discard the pending observation on lock/streamer change. Retain the
    /// historical baseline and deduplication for this preview session.
    pub fn privacy_clear(&mut self) {
        self.last_live = None;
    }

    /// Consume an accepted, complete State or Activity result. The host
    /// rejects earlier request IDs/epochs first. Time means monotonic elapsed
    /// time, deterministic in tests.
    pub fn observe(&mut self, snapshot: &Value, now: Duration) -> Option<Review> {
        if self.last_sample.is_some_and(|then| now < then) {
            return None;
        }
        if snapshot["locked"].as_bool() == Some(true)
            || snapshot["settings"]["streamerMode"].as_bool() == Some(true)
        {
            self.privacy_clear();
            return None;
        }
        if !outside_privacy(snapshot) {
            return None;
        }
        let current = snapshot.get("currentMatch")?;
        if !current.is_object()
            || !matches!(current.get("isStale"), None | Some(Value::Bool(false)))
        {
            return None;
        }
        let accounts = snapshot["accounts"]
            .as_array()
            .filter(|v| v.len() <= MAX_ACCOUNTS)?;
        if accounts
            .iter()
            .any(|account| !account.is_object() || matches(account).is_none())
        {
            return None;
        }
        let mut owners = accounts
            .iter()
            .filter(|account| account["id"] == ACCOUNT_ID);
        let owner = owners.next();
        if owners.next().is_some() {
            return None;
        }
        let owner = owner.filter(|account| owned(account));

        if !self.initialized {
            self.exists_at_start = accounts
                .iter()
                .any(|account| matches(account).is_some_and(|rows| rows.iter().any(identity)));
            self.initialized = true;
        }
        self.last_sample = Some(now);
        if self.exists_at_start || self.delivered {
            return None;
        }

        if identity(current) {
            if current["phase"] == "live"
                && current["accountId"] == ACCOUNT_ID
                && current["map"] == MAP
                && owner.is_some()
            {
                self.last_live = Some(now);
            }
            // Even a final record cannot show until the matching game/ID
            // leaves the current match, whatever phase is now advertised.
            return None;
        }

        if now.saturating_sub(self.last_live?) > WAIT_FOR_RECORD {
            self.last_live = None;
            return None;
        }
        let recorded = matches(owner?)?
            .iter()
            .find(|row| identity(row) && row["map"] == MAP && terminal(row))?
            .clone();
        self.delivered = true;
        self.last_live = None;
        Some(Review {
            key: REVIEW_KEY,
            game: GAME,
            match_id: MATCH_ID,
            account_id: ACCOUNT_ID,
            recorded,
        })
    }
}

/// Make Activity responses along the fixed demo progression. The timing of
/// sample changes belongs to the test or UI; traffic never advances on its own.
/// Pass the mutable Result AppState, not the NDJSON reply envelope.
pub(crate) fn apply_fixture(state: &mut Value, sample: Sample) -> bool {
    apply_fixture_with_timeline(state, sample, FixtureTimeline::Present)
}

pub(crate) fn apply_fixture_with_timeline(
    state: &mut Value,
    sample: Sample,
    timeline: FixtureTimeline,
) -> bool {
    if !outside_privacy(state) {
        return false;
    }
    let current = match sample {
        Sample::Live => match live_fixture() {
            Some(live) => live.clone(),
            None => return false,
        },
        Sample::AwaitingRecord | Sample::Recorded => json!({}),
    };
    let final_match = if sample == Sample::Recorded {
        let Some(recorded) = recorded_fixture(timeline) else {
            return false;
        };
        Some(recorded)
    } else {
        None
    };
    let Some(accounts) = state.get_mut("accounts").and_then(Value::as_array_mut) else {
        return false;
    };
    if accounts.len() > MAX_ACCOUNTS {
        return false;
    }
    let mut candidates = accounts
        .iter()
        .enumerate()
        .filter_map(|(i, a)| (a["id"] == ACCOUNT_ID).then_some(i));
    let index = candidates.next();
    if candidates.next().is_some() || index.is_some_and(|i| !owned(&accounts[i])) {
        return false;
    }
    let index = match index {
        Some(i) => i,
        None if accounts.len() < MAX_ACCOUNTS => {
            accounts.push(json!({
                "id": ACCOUNT_ID, "riotId": "Aurélïne#EUW", "region": "EUW",
                "owned": true, "ranks": [], "matches": []
            }));
            accounts.len() - 1
        }
        None => return false,
    };
    if let Some(recorded) = final_match {
        let account = &mut accounts[index];
        let Some(previous) = matches(account) else {
            return false;
        };
        let existing = previous.iter().position(identity);
        if existing.is_none_or(|i| !terminal(&previous[i])) {
            if existing.is_none() && previous.len() >= MAX_MATCHES {
                return false;
            }
            let rows = account
                .as_object_mut()
                .expect("a matched account is an object")
                .entry("matches")
                .or_insert_with(|| json!([]));
            if rows.is_null() {
                *rows = json!([]);
            }
            let rows = rows
                .as_array_mut()
                .expect("recorded match list was validated");
            if let Some(i) = existing {
                rows[i] = recorded.clone();
            } else {
                rows.insert(0, recorded.clone());
            }
        }
    }

    state["currentMatch"] = current;
    state["gameDetected"] = json!(sample == Sample::Live);
    if sample != Sample::Live {
        state["riotClient"] = json!({"detected": true,"label":"VALORANT · In menus","game":GAME});
    }
    true
}

fn live_fixture() -> Option<&'static Value> {
    static LIVE: OnceLock<Option<Value>> = OnceLock::new();
    LIVE.get_or_init(|| {
        let scenarios: Value =
            serde_json::from_str(include_str!("../fixtures/live-scenarios.json")).ok()?;
        let mut live = scenarios.get("valorant")?.clone();
        if live["game"] != GAME || live["map"] != MAP || live["phase"] != "live" {
            return None;
        }
        live["id"] = json!(MATCH_ID);
        live["accountId"] = json!(ACCOUNT_ID);
        Some(live)
    })
    .as_ref()
}

fn recorded_fixture(timeline: FixtureTimeline) -> Option<&'static Value> {
    static SUMMARY: OnceLock<Option<Value>> = OnceLock::new();
    static WITH_TIMELINE: OnceLock<Option<Value>> = OnceLock::new();

    let summary = SUMMARY
        .get_or_init(|| {
            // This is the exact unsupplemented v-1 Electron report, including
            // round totals used for ACS, ADR and HS%. Match totals are independent
            // of a round-by-round timeline and do not imply any per-round events.
            let mut report: Value =
                serde_json::from_str(include_str!("../fixtures/valorant-abyss-report.json"))
                    .ok()?;
            if report["id"] != "v-1"
                || report["game"] != GAME
                || report["map"] != MAP
                || !terminal(&report)
                || report.get("roundTimeline").is_some()
            {
                return None;
            }
            report["id"] = json!(MATCH_ID);
            report["playedAt"] = json!("just now");
            report.as_object_mut()?.remove("playedAtTimestamp");
            Some(report)
        })
        .as_ref()?;
    match timeline {
        FixtureTimeline::Unavailable => Some(summary),
        FixtureTimeline::Present => WITH_TIMELINE
            .get_or_init(|| {
                let mut report = summary.clone();
                add_browser_demo_timeline(&mut report);
                Some(report)
            })
            .as_ref(),
    }
}

fn add_browser_demo_timeline(report: &mut Value) {
    let lost = [2, 5, 6, 9, 12, 15, 17, 19];
    let actions: [&[&str]; 21] = [
        &["headshot"],
        &[],
        &["kill", "headshot"],
        &["plant", "kill"],
        &["kill"],
        &[],
        &["headshot"],
        &["kill", "kill"],
        &[],
        &["headshot", "kill"],
        &["plant", "kill"],
        &["kill"],
        &["headshot"],
        &["headshot", "kill", "kill", "defuse"],
        &["kill"],
        &["headshot"],
        &["kill"],
        &["kill", "headshot"],
        &[],
        &["kill"],
        &["headshot", "kill"],
    ];
    report["roundTimeline"] = Value::Array(
        actions
            .iter()
            .enumerate()
            .map(|(i, events)| json!({"won": !lost.contains(&(i + 1)), "events":events}))
            .collect(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration as D;

    fn sample(stage: Sample) -> Value {
        let mut state = json!({"locked":false,"accounts":[],"currentMatch":{}});
        assert!(apply_fixture(&mut state, stage));
        state
    }

    fn observe(tracker: &mut Tracker, value: &Value, at: u64) -> Option<Review> {
        tracker.observe(value, D::from_secs(at))
    }

    fn tracker_started_live() -> Tracker {
        let mut tracker = Tracker::default();
        assert!(observe(&mut tracker, &sample(Sample::Live), 0).is_none());
        tracker
    }

    #[test]
    fn exact_fixture_recaps_once_even_if_record_arrives_after_idle() {
        let mut tracker = tracker_started_live();
        assert!(observe(&mut tracker, &sample(Sample::AwaitingRecord), 15).is_none());
        let recap = observe(&mut tracker, &sample(Sample::Recorded), 35).unwrap();
        assert_eq!(
            (recap.key, recap.game, recap.match_id, recap.account_id),
            (REVIEW_KEY, GAME, MATCH_ID, ACCOUNT_ID)
        );
        let score = recap.recorded["score"].as_str().unwrap();
        let scores: Vec<_> = score
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(scores, ["13", "8"]);
        assert_eq!(recap.recorded["delta"], "+21 RR");
        let rounds = recap.recorded["roundTimeline"].as_array().unwrap();
        assert_eq!(rounds.len(), 21);
        assert_eq!(rounds[1]["won"], false);
        assert_eq!(rounds[13]["events"][3], "defuse");
        assert!(observe(&mut tracker, &sample(Sample::Live), 60).is_none());
        assert!(observe(&mut tracker, &sample(Sample::Recorded), 90).is_none());
    }

    #[test]
    fn exact_summary_has_the_same_result_and_no_invented_timeline() {
        let mut tracker = tracker_started_live();
        let mut state = json!({"locked":false,"accounts":[],"currentMatch":{}});
        assert!(apply_fixture_with_timeline(
            &mut state,
            Sample::Recorded,
            FixtureTimeline::Unavailable
        ));
        let recap = observe(&mut tracker, &state, 15).unwrap();
        assert_eq!(recap.recorded["score"], "13 — 8");
        assert_eq!(recap.recorded["duration"], "34:12");
        assert_eq!(recap.recorded["delta"], "+21 RR");
        assert!(recap.recorded.get("roundTimeline").is_none());
        let present = recorded_fixture(FixtureTimeline::Present).unwrap();
        let mut without = present.clone();
        let rounds = without
            .as_object_mut()
            .unwrap()
            .remove("roundTimeline")
            .unwrap();
        assert_eq!(rounds.as_array().unwrap().len(), 21);
        assert_eq!(without, recap.recorded);
        let owner = recap.recorded["teams"][0]["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["self"] == true)
            .unwrap();
        assert_eq!(owner["rank"], "Ascendant 2");
        assert_eq!(
            ["headshots", "bodyshots", "legshots"].map(|key| owner["stats"][key].as_u64()),
            [Some(19), Some(39), Some(3)]
        );
    }

    #[test]
    fn first_load_and_manual_history_refresh_are_never_announcements() {
        let mut known = Tracker::default();
        assert!(observe(&mut known, &sample(Sample::Recorded), 0).is_none());
        assert!(observe(&mut known, &sample(Sample::Live), 15).is_none());
        assert!(observe(&mut known, &sample(Sample::Recorded), 30).is_none());

        let mut unseen = Tracker::default();
        assert!(observe(&mut unseen, &sample(Sample::AwaitingRecord), 0).is_none());
        assert!(observe(&mut unseen, &sample(Sample::Recorded), 15).is_none());
    }

    #[test]
    fn pregame_wrong_map_owner_and_game_do_not_arm() {
        for (field, invalid) in [
            ("phase", "pregame"),
            ("accountId", "account-b"),
            ("map", "Lotus"),
            ("id", "other-match"),
            ("game", "League of Legends"),
        ] {
            let mut tracker = Tracker::default();
            let mut live = sample(Sample::Live);
            live["currentMatch"][field] = json!(invalid);
            assert!(observe(&mut tracker, &live, 0).is_none());
            assert!(
                observe(&mut tracker, &sample(Sample::Recorded), 15).is_none(),
                "{field}"
            );
        }
        let mut tracker = Tracker::default();
        let mut spectator = sample(Sample::Live);
        spectator["accounts"][0]["owned"] = json!(false);
        assert!(observe(&mut tracker, &spectator, 0).is_none());
        assert!(observe(&mut tracker, &sample(Sample::Recorded), 15).is_none());
    }

    #[test]
    fn wrong_record_or_account_does_not_consume_the_observation() {
        let mut tracker = tracker_started_live();
        let mut other_account = sample(Sample::Recorded);
        other_account["accounts"][0]["id"] = json!("account-b");
        assert!(observe(&mut tracker, &other_account, 3).is_none());
        let mut spectator = sample(Sample::Recorded);
        spectator["accounts"][0]["owned"] = json!(false);
        assert!(observe(&mut tracker, &spectator, 6).is_none());
        for (field, invalid) in [
            ("result", "Recent match"),
            ("id", "other-match"),
            ("game", "League of Legends"),
            ("map", "Lotus"),
        ] {
            let mut wrong = sample(Sample::Recorded);
            wrong["accounts"][0]["matches"][0][field] = json!(invalid);
            assert!(observe(&mut tracker, &wrong, 15).is_none(), "{field}");
        }
        assert!(observe(&mut tracker, &sample(Sample::Recorded), 45).is_some());
    }

    #[test]
    fn final_while_still_in_game_and_stale_activity_never_announce() {
        let mut tracker = tracker_started_live();
        let mut final_before_exit = sample(Sample::Recorded);
        final_before_exit["currentMatch"] = sample(Sample::Live)["currentMatch"].clone();
        final_before_exit["currentMatch"]["phase"] = json!("postgame");
        assert!(observe(&mut tracker, &final_before_exit, 15).is_none());
        let mut stale = sample(Sample::Recorded);
        stale["currentMatch"]["isStale"] = json!(true);
        assert!(observe(&mut tracker, &stale, 20).is_none());
        let mut next = sample(Sample::Recorded);
        next["currentMatch"] = sample(Sample::Live)["currentMatch"].clone();
        next["currentMatch"]["id"] = json!("other-match");
        assert!(observe(&mut tracker, &next, 30).is_some());
    }

    #[test]
    fn stale_first_sample_does_not_arm_or_set_a_baseline() {
        let mut tracker = Tracker::default();
        let mut stale = sample(Sample::Live);
        stale["currentMatch"]["isStale"] = json!(true);
        assert!(observe(&mut tracker, &stale, 0).is_none());
        assert!(observe(&mut tracker, &sample(Sample::Recorded), 15).is_none());

        let mut tracker = Tracker::default();
        let mut stale_record = sample(Sample::Recorded);
        stale_record["currentMatch"]["isStale"] = json!(true);
        assert!(observe(&mut tracker, &stale_record, 0).is_none());
        assert!(observe(&mut tracker, &sample(Sample::Live), 15).is_none());
        assert!(observe(&mut tracker, &sample(Sample::Recorded), 30).is_some());
    }

    #[test]
    fn expired_regressing_and_private_completions_are_discarded() {
        let recorded = sample(Sample::Recorded);
        let mut expired = tracker_started_live();
        assert!(observe(&mut expired, &recorded, 1801).is_none());

        let mut edge = tracker_started_live();
        assert!(observe(&mut edge, &sample(Sample::Live), 10).is_none());
        assert!(observe(&mut edge, &recorded, 9).is_none());
        assert!(observe(&mut edge, &recorded, 1810).is_some());

        let mut privacy = tracker_started_live();
        let mut locked = recorded.clone();
        locked["locked"] = json!(true);
        assert!(observe(&mut privacy, &locked, 7).is_none());
        assert!(observe(&mut privacy, &recorded, 8).is_none());
        assert!(!apply_fixture(&mut locked, Sample::Recorded));

        let mut privacy = tracker_started_live();
        let mut streamer = recorded.clone();
        streamer["settings"] = json!({"streamerMode": true});
        assert!(observe(&mut privacy, &streamer, 7).is_none());
        assert!(!apply_fixture(&mut streamer, Sample::Live));
        assert!(observe(&mut privacy, &recorded, 8).is_none());
    }

    #[test]
    fn ffa_needs_a_scoreboard_and_fixture_does_not_duplicate_history() {
        let mut tracker = tracker_started_live();
        let mut state = sample(Sample::Recorded);
        assert!(apply_fixture(&mut state, Sample::Recorded));
        let matches = state["accounts"][0]["matches"].as_array_mut().unwrap();
        assert_eq!(matches.len(), 1);
        matches[0]["freeForAll"] = json!(true);
        matches[0]["result"] = json!("Recent match");
        let ffa = state.clone();
        state["accounts"][0]["matches"][0]["teams"] = json!([]);
        assert!(observe(&mut tracker, &state, 10).is_none());
        assert!(observe(&mut tracker, &ffa, 11).is_some());
    }

    #[test]
    fn a_partial_reply_cannot_clear_a_pending_live_observation() {
        let mut tracker = tracker_started_live();
        assert!(observe(&mut tracker, &json!({"error":"missing fixture"}), 5).is_none());
        assert!(observe(&mut tracker, &sample(Sample::Recorded), 7).is_some());
    }

    #[test]
    fn fixture_final_replaces_its_placeholder_without_duplicate() {
        let mut state = sample(Sample::Recorded);
        state["accounts"][0]["matches"][0]["result"] = json!("Recent match");
        assert!(apply_fixture(&mut state, Sample::Recorded));
        let rows = state["accounts"][0]["matches"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["result"], "Win");
    }
}
