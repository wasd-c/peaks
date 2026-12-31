//! Native host composition with the real dispatcher and ProductWorker, a
//! fake pipe peer, and Rune in memory. No window, service or profile launch.
use super::*;
use crate::locked_product_host::fixture_read_app;
use rune::{Key, KeyEvent};
use std::time::Instant;
#[path = "../qa/shared_watchlist_capture.rs"]
mod shared_capture;

const ENTRY: &str = "product-open-watchlist";
const LIST: &str = "product-watchlist";
const LIST_HEADING: &str = "product-watchlist-heading";
const DETAIL_HEADING: &str = "product-followed-heading";
const SECOND: &str = "product-followed-1";

fn watched() -> Value {
    let mut snapshot = state(false, vec![owned(A)], Some(A), false);
    snapshot["followed"] = json!([
        {"id":"followed-db-canary","riotId":"Joueuse#EUW","region":"EUW","followed":true,
         "games":["League of Legends"],"ranks":[{"game":"League of Legends","tier":"gold","rating":20}]},
        {"id":"wire-uuid-canary","puuid":"puuid-canary","riotId":"누리#KR","region":"KR",
         "followed":true,"games":["League of Legends","Teamfight Tactics"],
         "currentRank":"untrusted-provider-canary","matches":[{"id":"private-match-canary"}],
         "ranks":[{"game":"League of Legends","tier":"diamond","division":"IV","rating":0}]}
    ]);
    snapshot
}

fn key(rt: &mut Runtime<ReadSurface>, key: Key) {
    rt.key(KeyEvent::from(key));
    rt.step_headless(0.017);
}

fn tab_to(rt: &mut Runtime<ReadSurface>, target: &str) {
    for _ in 0..15 {
        if focussed(&rt.accessibility_json(), target) {
            return;
        }
        key(rt, Key::Tab);
    }
    panic!("{target} was not keyboard reachable");
}

fn await_view(rt: &mut Runtime<ReadSurface>, target: &str) {
    let limit = Instant::now() + WAIT;
    while rt.find(target).is_none() {
        assert!(Instant::now() < limit, "{target} never rendered");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
}

fn state_reply(peer: &Peer, result: Value) {
    let wire = peer.take();
    assert_eq!(wire["command"], "state");
    assert_eq!(wire["payload"], json!({}));
    peer.send(json!({"id":wire["id"],"result":result}));
}

#[test]
fn product_watchlist_structured_panel_capture_with_real_filter() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (860., 781.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    let mut external = state(false, vec![owned(A)], Some(A), false);
    // Structured public ranks are the current Electron layout branch.
    // Use the Python state.followed schema with no live profile or service.
    external["followed"] = json!([
        {"id":"proof-one","riotId":"quietly#EUW","region":"EUW","followed":true,
         "game":"VALORANT","games":["League of Legends","VALORANT"], "peakRank":"Radiant #418",
         "ranks":[{"game":"VALORANT","tier":"immortal","division":"2","rating":112}]},
        {"id":"proof-two","riotId":"lumen#soft","region":"NA","followed":true,
         "game":"League of Legends","games":["League of Legends","Teamfight Tactics"],
         "ranks":[{"game":"League of Legends","tier":"master","rating":184},
                  {"game":"Teamfight Tactics","tier":"emerald","rating":0}],
         "peakRank":"Grandmaster · 421 LP"},
        {"id":"proof-three","riotId":"nori#000","region":"AP","followed":true,
         "game":"VALORANT","games":["VALORANT"], "peakRank":"Immortal 1",
         "ranks":[{"game":"VALORANT","tier":"ascendant","division":"1","rating":33}]},
    ]);
    state_reply(&peer, external);
    await_view(&mut rt, ENTRY);
    press(&mut rt, ENTRY);
    assert!(rt.find("product-watch-filter").is_some());
    let tree = dump(&rt, "product-shared-watchlist-all").to_string();
    for value in [
        "quietly#EUW",
        "lumen#soft",
        "nori#000",
        "Radiant #418",
        "Grand maître · 421 LP",
        "Immortel 1",
    ] {
        assert!(tree.contains(value), "missing {value}");
    }
    assert!(!tree.contains("proof-three"));
    settle_art(&mut rt, 7);
    shared_capture::capture_in(
        &mut rt,
        "product-reader-root",
        "watchlist-structured.rgba",
        CAPTURE,
    );
    tab_to(&mut rt, "product-watch-filter");
    key(&mut rt, Key::Text("nori".into()));
    assert!(rt.find("product-followed-2").is_some());
    assert!(rt.find(SECOND).is_none());
    // Clear the keyboard caret from the comparison, not the live query.
    rt.update(|_, tx| tx.focus_when_shown_in("product-reader-root", LIST_HEADING, false));
    rt.step_headless(0.017);
    settle_art(&mut rt, 2);
    shared_capture::capture_in(
        &mut rt,
        "product-reader-root",
        "watchlist-filtered.rgba",
        CAPTURE,
    );
    press(&mut rt, "product-followed-2");
    assert!(
        dump(&rt, "product-shared-watchlist-selected")
            .to_string()
            .contains("nori#000")
    );
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), "product-followed-2"));
    press(&mut rt, "product-watch-clear");
    assert!(focussed(&rt.accessibility_json(), "product-watch-filter"));
    assert!(rt.find("product-followed-0").is_some());
    for _ in 0..3 {
        key(&mut rt, Key::Text("zzzz".into()));
    }
    assert!(rt.find("product-watchlist-no-match").is_some());
    assert!(
        peer.requests
            .recv_timeout(Duration::from_millis(70))
            .is_err()
    );
}

#[test]
fn composed_product_watchlist_reads_saved_player_and_restores_keyboard_focus_without_extra_wire() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    assert!(rt.find(ENTRY).is_none());
    assert!(peer.requests.try_recv().is_err());
    tab_to(&mut rt, "product-refresh");
    key(&mut rt, Key::Enter);
    state_reply(&peer, watched());
    await_view(&mut rt, ENTRY);
    tab_to(&mut rt, ENTRY);
    key(&mut rt, Key::Enter);
    assert!(rt.find(LIST).is_some());
    let tree = dump(&rt, "product-watchlist-saved");
    assert!(focussed(&tree, LIST_HEADING));
    assert!(tree.to_string().contains("Joueuse#EUW"));
    tab_to(&mut rt, SECOND);
    key(&mut rt, Key::Enter);
    let tree = dump(&rt, "product-watchlist-detail");
    assert!(focussed(&tree, DETAIL_HEADING));
    let text = tree.to_string();
    assert!(
        text.contains("누리#KR")
            && text.contains("Diamant IV · 0 LP")
            && text.contains("Rang indisponible")
    );
    assert!(!text.contains("Joueuse#EUW"));
    for marker in [
        "followed-db-canary",
        "wire-uuid-canary",
        "puuid-canary",
        "private-match-canary",
        "untrusted-provider-canary",
    ] {
        assert!(!text.contains(marker));
    }
    assert!(rt.find("product-follow-toggle").is_none());
    tab_to(&mut rt, "product-back");
    key(&mut rt, Key::Enter);
    assert!(focussed(&rt.accessibility_json(), SECOND));
    tab_to(&mut rt, "product-back");
    key(&mut rt, Key::Enter);
    assert!(focussed(&rt.accessibility_json(), ENTRY));
    assert!(
        peer.requests
            .recv_timeout(Duration::from_millis(70))
            .is_err()
    );
}

#[test]
fn watchlist_empty_legacy_failed_and_streamer_states_are_not_conflated() {
    for (field, streamer, label) in [
        (Some(json!([])), false, Some("product-watchlist-empty")),
        (None, false, Some("product-watchlist-unavailable")),
        (
            Some(json!([{"id":"secret","riotId":"https://hidden","followed":true}])),
            false,
            Some("product-watchlist-unavailable"),
        ),
        (Some(watched()["followed"].clone()), true, None),
    ] {
        let (gate, worker, peer) = pair();
        let mut rt = new_runtime(gate, Locale::Fr);
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| {
            let mut answer = watched();
            answer["settings"]["streamerMode"] = json!(streamer);
            if let Some(value) = field {
                answer["followed"] = value;
            } else {
                answer.as_object_mut().unwrap().remove("followed");
            }
            answer
        });
        if let Some(label) = label {
            press(&mut rt, ENTRY);
            assert!(rt.find(label).is_some());
            assert!(rt.find(SECOND).is_none());
        } else {
            assert!(rt.find("product-private").is_some());
            assert!(rt.find(ENTRY).is_none());
        }
        let tree = rt.accessibility_json().to_string();
        assert!(!tree.contains("Joueuse#EUW") && !tree.contains("https://hidden"));
        assert!(rt.state.take_job().is_none());
    }
}

#[test]
fn locking_from_saved_detail_hides_it_before_ack_and_stale_state_wont_restore_it() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| watched());
    press(&mut rt, ENTRY);
    press(&mut rt, SECOND);
    settle_art(&mut rt, 3);
    press(&mut rt, "product-lock-vault");
    assert_eq!(rt.state.watchlist_art_counts(), (0, 0));
    assert!(rt.find(DETAIL_HEADING).is_none());
    assert!(rt.find("product-lock-pending").is_some());
    assert!(!rt.accessibility_json().to_string().contains("누리#KR"));
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "lock");
        assert_eq!(wire["payload"], json!({}));
        let mut response = state(true, vec![], None, false);
        response["riotClient"] = json!({"detected":false});
        response["settings"]["riotApiConfigured"] = json!(false);
        response["gameDetected"] = json!(false);
        response["gameLaunchUpdate"] = Value::Null;
        response
    });
    assert!(rt.find("product-locked").is_some());
    assert!(rt.find(ENTRY).is_none());
    rt.update(|s, _| s.revoked());
    rt.step_headless(0.017);
    press(&mut rt, "product-refresh");
    let late = response(&mut rt, &worker, &peer, |_| watched());
    rt.update(|s, _| s.set_private(true));
    finish(&mut rt, late, false);
    assert!(rt.find(ENTRY).is_none());
    assert!(rt.find("product-private").is_some());
    assert!(!rt.accessibility_json().to_string().contains("누리#KR"));
    rt.update(|s, _| s.set_private(false));
    rt.step_headless(0.017);
    assert!(rt.find(ENTRY).is_none());
    assert!(rt.state.take_job().is_none());
}

const CAPTURE: &str = "PEAKS_QA_WATCHLIST_PRODUCT_VISUAL_DIR";

fn settle_art(rt: &mut Runtime<ReadSurface>, count: usize) {
    let end = Instant::now() + WAIT;
    while rt.state.watchlist_art_counts() != (count, count) {
        assert!(
            Instant::now() < end,
            "watchlist art did not settle: {:?}",
            rt.state.watchlist_art_counts()
        );
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
}

#[test]
fn product_watchlist_legacy_reference_and_detail_use_only_saved_data() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut external = watched();
        // Legacy saved text identifies an exact validated game/rank. The
        // visual rail can use the same local game and badge assets, but
        // unprojected update-age copy must not appear.
        external["followed"] = json!([
            {"id":"legacy-a","riotId":"quietly#EUW","region":"EUW","followed":true,
             "game":"VALORANT","currentRank":"Immortal 2 · 112 RR","peakRank":"Radiant #418","lastUpdated":"live-cache-age"},
            {"id":"legacy-b","riotId":"lumen#soft","region":"NA","followed":true,
             "game":"League of Legends","currentRank":"Master · 184 LP","peakRank":"Grandmaster · 421 LP"},
            {"id":"legacy-c","riotId":"nori#000","region":"AP","followed":true,
             "game":"VALORANT","currentRank":"Ascendant 1 · 33 RR","peakRank":"Immortal 1"}
        ]);
        external
    });
    press(&mut rt, ENTRY);
    let list = rt.accessibility_json().to_string();
    for value in [
        "ACTUEL",
        "MEILLEUR",
        "Radiant #418",
        "Maître · 184 LP",
        "Ascendant 1 · 33 RR",
    ] {
        assert!(list.contains(value), "missing {value}");
    }
    assert!(!list.contains("live-cache-age") && !list.contains("legacy-a"));
    settle_art(&mut rt, 8);
    let tree = rt.accessibility_json();
    let bounds = |key| {
        keyed(&tree, key).unwrap()["bounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(bounds(LIST), vec![248., 76., 820., 592.]);
    let list_bounds = bounds("product-watchlist-rows");
    assert_eq!(&list_bounds[..3], &[273., 165., 770.]);
    assert!(
        list_bounds[3] >= 408. && list_bounds[3] <= 480.,
        "rows must show both illustrated ranks: {list_bounds:?}"
    );
    assert!(bounds("product-back")[1] < 140.);
    let star = keyed(&tree, "product-watch-saved-0").unwrap();
    assert!(
        star["states"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "disabled")
    );
    assert!(
        !star["actions"]
            .as_array()
            .is_some_and(|actions| actions.iter().any(|a| a == "click"))
    );
    assert!(!rt.accessibility_action(
        "product-watch-saved-0",
        rune::rune_a11y::Action::Click,
        None
    ));
    rt.step_headless(0.017);
    assert!(rt.find(LIST).is_some());
    assert!(rt.find(DETAIL_HEADING).is_none());
    shared_capture::capture_in(
        &mut rt,
        "product-reader-root",
        "watchlist-legacy.rgba",
        CAPTURE,
    );
    tab_to(&mut rt, "product-watch-filter");
    key(&mut rt, Key::Text("quietly".into()));
    assert!(rt.find("product-followed-1").is_none());
    settle_art(&mut rt, 3);
    press(&mut rt, "product-watch-clear");
    settle_art(&mut rt, 8);
    press(&mut rt, "product-followed-0");
    settle_art(&mut rt, 3);
    let detail = rt.accessibility_json().to_string();
    assert!(detail.contains("Immortel 2 · 112 RR") && detail.contains("Radiant #418"));
    assert!(!detail.contains("lumen#soft"));
    shared_capture::capture_in(
        &mut rt,
        "product-reader-root",
        "watchlist-detail.rgba",
        CAPTURE,
    );
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), "product-followed-0"));
    rt.step_headless(0.017);
    settle_art(&mut rt, 8);
    rt.update(|s, _| s.revoked());
    rt.step_headless(0.017);
    assert_eq!(rt.state.watchlist_art_counts(), (0, 0));
    assert!(rt.state.take_job().is_none());
}

#[test]
fn saved_detail_navigation_uses_only_visible_neighbours_and_keeps_back_focus() {
    let (gate, worker, peer) = pair();
    let invalidator = ProductGate(Arc::clone(&gate.0));
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut external = watched();
        external["followed"] = json!([
            {"id":"a-row","riotId":"Mina#EUW","region":"EUW","followed":true,
             "game":"VALORANT","currentRank":"Immortal 2 · 112 RR","peakRank":"Radiant #418"},
            {"id":"b-row","riotId":"Other#KR","region":"KR","followed":true,
             "game":"VALORANT"},
            {"id":"c-row","riotId":"Mina#NA","region":"NA","followed":true,
             "game":"League of Legends","currentRank":"Master · 0 LP","peakRank":"Grandmaster · 431 LP"}
        ]);
        external
    });
    press(&mut rt, ENTRY);
    tab_to(&mut rt, "product-watch-filter");
    key(&mut rt, Key::Text("mina".into()));
    assert!(rt.find("product-followed-1").is_none());
    press(&mut rt, "product-followed-0");
    let tree = rt.accessibility_json();
    let pos = keyed(&tree, "product-followed-position").expect("visible position");
    assert_eq!(pos["name"], "1 / 2");
    assert!(focussed(&tree, DETAIL_HEADING));
    assert!(
        keyed(&tree, "product-followed-previous").unwrap()["states"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "disabled")
    );
    assert!(!tree.to_string().contains("Other#KR") && !tree.to_string().contains("Mina#NA"));
    // Previous at boundary isn't a pressable intent. Next skips row 1.
    tab_to(&mut rt, "product-followed-next");
    key(&mut rt, Key::Enter);
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "product-followed-position").unwrap()["name"],
        "2 / 2"
    );
    assert!(focussed(&tree, DETAIL_HEADING));
    assert!(tree.to_string().contains("Mina#NA"));
    assert!(
        tree.to_string().contains("Grand maître · 431 LP")
            && tree.to_string().contains("Maître · 0 LP")
    );
    assert!(!tree.to_string().contains("Mina#EUW") && !tree.to_string().contains("Other#KR"));
    assert!(
        keyed(&tree, "product-followed-next").unwrap()["states"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "disabled")
    );
    settle_art(&mut rt, 3);
    shared_capture::capture_in(
        &mut rt,
        "product-reader-root",
        "watchlist-navigation.rgba",
        CAPTURE,
    );
    key(&mut rt, Key::Escape);
    let tree = rt.accessibility_json();
    assert!(
        focussed(&tree, "product-followed-2"),
        "Back focus tree: {tree}"
    );
    assert!(rt.find("product-followed-1").is_none());
    press(&mut rt, "product-followed-2");
    press(&mut rt, "product-followed-previous");
    assert!(rt.accessibility_json().to_string().contains("Mina#EUW"));
    // External revocation invalidates the same held receipt even before
    // the host explicitly transitions its page. No stale details or
    // controls can be reconstituted from names stored in the UI.
    invalidator.invalidate();
    rt.update(|_, _| {});
    rt.step_headless(0.017);
    assert!(!rt.accessibility_json().to_string().contains("Mina#EUW"));
    assert!(rt.find("product-watchlist-unavailable").is_some());
    assert!(rt.find("product-followed-next").is_none());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}
