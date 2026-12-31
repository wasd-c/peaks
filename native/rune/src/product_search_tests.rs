//! Native Reader, synthetic-only Search capability and fake wire peer.
//! Never test the synchronous B7 Search against an actual provider.
use super::*;
use crate::locked_product_host::fixture_read_app;
use rune::{Key, KeyEvent};
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

const ENTRY: &str = "product-open-search";
const INPUT: &str = "product-search-input";
const FIXTURE: &str = "Poussière#EUW";

fn key(rt: &mut Runtime<ReadSurface>, key: Key) {
    rt.key(KeyEvent::from(key));
    rt.step_headless(0.017);
}

fn await_view(rt: &mut Runtime<ReadSurface>, target: &str) {
    let limit = Instant::now() + WAIT;
    while rt.find(target).is_none() {
        assert!(Instant::now() < limit, "{target} never rendered");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
}

fn reply(peer: &Peer, result: Value) {
    let wire = peer.take();
    assert_eq!(wire["command"], "search");
    assert_eq!(wire["payload"], json!({ "query": FIXTURE }));
    peer.send(json!({"id":wire["id"],"result":result}));
}

fn player_result(name: &str) -> Value {
    json!([{"id":"provider-canary","riotId":name,"region":"EUW","puuid":"puuid-canary",
        "matches":[{"id":"match-canary"}],"game":"VALORANT",
        "ranks":[{"game":"VALORANT","tier":"ascendant","division":"2","rating":0}]}])
}

#[test]
fn product_search_real_composition_only_submits_a_valid_query_once_and_revokes_cache() {
    let (_, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    assert!(rt.find(ENTRY).is_none());
    press(&mut rt, "product-refresh");
    let wire = peer.take();
    assert_eq!(wire["command"], "state");
    peer.send(json!({"id":wire["id"],"result":state(false, vec![owned(A)],Some(A),false)}));
    await_view(&mut rt, ENTRY);
    press(&mut rt, ENTRY);
    assert!(focussed(&rt.accessibility_json(), INPUT));
    key(&mut rt, Key::Text("Incomplete".into()));
    key(&mut rt, Key::Enter);
    assert!(rt.find("product-search-invalid").is_some());
    assert!(peer.requests.try_recv().is_err());
    for _ in "Incomplete".chars() {
        key(&mut rt, Key::Backspace);
    }
    key(&mut rt, Key::Text(format!("  {FIXTURE}  ")));
    key(&mut rt, Key::Enter);
    assert!(rt.find("product-search-pending").is_some());
    key(&mut rt, Key::Enter);
    reply(&peer, player_result(FIXTURE));
    await_view(&mut rt, "product-search-result-0");
    let tree = dump(&rt, "product-search-fixture-result").to_string();
    assert!(tree.contains(FIXTURE) && tree.contains("Ascendant 2 · 0 RR"));
    for hidden in ["provider-canary", "puuid-canary", "match-canary"] {
        assert!(!tree.contains(hidden));
    }
    assert!(
        peer.requests
            .recv_timeout(Duration::from_millis(60))
            .is_err()
    );
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), ENTRY));
    assert!(!rt.accessibility_json().to_string().contains(FIXTURE));
    assert!(rt.find("product-search-result-0").is_none());
}

#[test]
fn lock_during_written_search_hides_data_before_waiting_and_does_not_queue_unsafe_lock() {
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, ENTRY);
    key(&mut rt, Key::Text(FIXTURE.into()));
    key(&mut rt, Key::Enter);
    let job = rt.state.take_job().unwrap();
    thread::scope(|ctx| {
        let inflight = ctx.spawn(|| job.run(&worker));
        let wire = peer.take();
        assert_eq!(wire["command"], "search");
        press(&mut rt, "product-lock-vault");
        assert!(rt.find("product-lock-unconfirmed").is_some());
        assert!(rt.find(INPUT).is_none());
        assert!(!rt.accessibility_json().to_string().contains(FIXTURE));
        // The worker observes local cancellation without needing a provider
        // reply; an old lock must not follow the abandoned request.
        let verdict = inflight.join().unwrap();
        assert!(peer.aborted.load(Ordering::SeqCst));
        finish(&mut rt, verdict, false);
        assert!(rt.state.take_job().is_none());
        assert!(peer.requests.try_recv().is_err());
        assert!(rt.find("product-locked").is_none());
    });
}

#[test]
fn empty_results_recover_without_a_retry_and_a_late_result_cannot_reappear() {
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, ENTRY);
    key(&mut rt, Key::Text(FIXTURE.into()));
    key(&mut rt, Key::Enter);
    receive(&mut rt, &worker, &peer, |_| json!([]));
    assert!(rt.find("product-search-empty").is_some());
    assert!(rt.state.take_job().is_none());
    key(&mut rt, Key::Enter);
    let settled = response(&mut rt, &worker, &peer, |_| player_result(FIXTURE));
    rt.update(|s, _| s.set_private(true));
    finish(&mut rt, settled, false);
    assert!(rt.find("product-private").is_some());
    assert!(!rt.accessibility_json().to_string().contains(FIXTURE));
    assert!(rt.state.take_job().is_none());
}

#[test]
fn mismatch_or_timeout_never_projects_results_or_reuses_transport() {
    for timeout in [false, true] {
        let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(if timeout {
            Duration::from_millis(250)
        } else {
            WAIT
        }));
        let mut rt = new_runtime(gate, Locale::Fr);
        start(&mut rt, &worker, &peer, false);
        press(&mut rt, ENTRY);
        key(&mut rt, Key::Text(FIXTURE.into()));
        key(&mut rt, Key::Enter);
        let done = if timeout {
            let job = rt.state.take_job().unwrap();
            thread::scope(|ctx| {
                let pending = ctx.spawn(|| job.run(&worker));
                assert_eq!(peer.take()["command"], "search");
                pending.join().unwrap()
            })
        } else {
            response(&mut rt, &worker, &peer, |_| player_result("Wrong#EUW"))
        };
        finish(&mut rt, done, true);
        assert!(peer.aborted.load(Ordering::SeqCst));
        assert!(rt.find("product-search-interrupted").is_some());
        for key in ["product-search-result-0", "product-refresh", INPUT] {
            assert!(rt.find(key).is_none());
        }
        assert!(rt.state.take_job().is_none());
    }
}

#[test]
fn recent_searches_are_bounded_snapshot_rows_never_implicit_searches() {
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    let recent = [
        FIXTURE,
        "Autre#KR",
        "poussière#euw",
        "bad\nline#EUW",
        "https://bad#EUW",
        "NameOnly",
    ];
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        let mut data = state(false, vec![owned(A)], Some(A), false);
        data["searchHistory"] = json!(recent);
        data
    });
    assert!(!rt.accessibility_json().to_string().contains(FIXTURE));
    press(&mut rt, ENTRY);
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains(FIXTURE) && tree.contains("Autre#KR"));
    assert!(tree.find(FIXTURE) < tree.find("Autre#KR"));
    for rejected in ["poussière#euw", "bad", "NameOnly"] {
        assert!(!tree.contains(rejected));
    }
    assert!(rt.find("product-search-recent-0").is_some());
    assert!(rt.find("product-search-recent-1").is_some());
    assert!(rt.find("product-search-recent-2").is_none());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-search-recent-1");
    assert!(focussed(&rt.accessibility_json(), INPUT));
    assert!(rt.find("product-search-pending").is_some());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "search");
        assert_eq!(wire["payload"], json!({"query":"Autre#KR"}));
        json!([])
    });
    assert!(rt.find("product-search-empty").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    // Only the accepted snapshot supplied recent labels, and privacy
    // revocation removes the complete route and the current input.
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    let tree = rt.accessibility_json().to_string();
    assert!(!tree.contains(FIXTURE) && !tree.contains("Autre#KR"));
    assert!(rt.find(INPUT).is_none());
    assert!(rt.find("product-search-history").is_none());
}

#[test]
fn recent_search_receipts_reject_reorder_cross_gate_and_privacy() {
    let (host, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let snapshot = |label: &str| {
        let mut data = state(false, vec![owned(A)], Some(A), false);
        data["searchHistory"] = json!([label]);
        data
    };
    let initial = seed(&host, &worker, &peer, snapshot(FIXTURE));
    let receipt = host
        .with_recent_searches(&initial.receipt, |r, rows| {
            assert_eq!(rows.unwrap(), &[FIXTURE]);
            r
        })
        .unwrap();
    let (foreign, fw, fp) = pair_with_host(ProductGate::fixture_search(WAIT));
    let fs = seed(&foreign, &fw, &fp, snapshot("Foreign#EUW"));
    assert!(foreign.search_recent(&fs.receipt, &receipt, 0).is_err());
    let next = seed(&host, &worker, &peer, snapshot("Updated#EUW"));
    assert!(host.search_recent(&next.receipt, &receipt, 0).is_err());
    let fresh = host
        .with_recent_searches(&next.receipt, |r, rows| {
            assert_eq!(rows.unwrap(), &["Updated#EUW"]);
            r
        })
        .unwrap();
    assert!(host.search_recent(&next.receipt, &fresh, 1).is_err());
    host.set_private(true);
    assert!(
        host.with_recent_searches(&next.receipt, |_, _| ())
            .is_none()
    );
    assert!(host.search_recent(&next.receipt, &fresh, 0).is_err());
    assert!(peer.requests.try_recv().is_err());
    assert!(fp.requests.try_recv().is_err());
}

#[test]
fn recent_search_projection_distinguishes_empty_missing_and_malformed_and_limits_prefix() {
    use crate::product_bridge::search::project_recent;
    assert_eq!(project_recent(&json!({})), None);
    assert_eq!(project_recent(&json!({"searchHistory": "bad#EUW"})), None);
    assert_eq!(project_recent(&json!({"searchHistory": []})), Some(vec![]));
    assert_eq!(
        project_recent(
            &json!({"searchHistory": [null, "invalid", "#EUW", format!("{}#EUW", "x".repeat(300))]})
        ),
        None
    );
    let names = (0..300).map(|i| format!("Name{i}#EUW")).collect::<Vec<_>>();
    let parsed = project_recent(&json!({"searchHistory": names})).unwrap();
    assert_eq!(parsed.len(), 100);
    assert_eq!(parsed[0], "Name0#EUW");
    assert_eq!(parsed[99], "Name99#EUW");
    let mut invalid_prefix = vec![Value::Null; 256];
    invalid_prefix.push(json!(FIXTURE));
    assert_eq!(
        project_recent(&json!({"searchHistory": invalid_prefix})),
        None
    );
    let (host, worker, peer) = pair();
    let mut data = state(false, vec![owned(A)], Some(A), false);
    data["searchHistory"] = json!([FIXTURE]);
    let snapshot = seed(&host, &worker, &peer, data);
    assert!(
        host.with_recent_searches(&snapshot.receipt, |_, _| ())
            .is_none()
    );
}

#[test]
fn recent_search_surface_distinguishes_unavailable_and_clears_on_lock() {
    for (history, expected_unavailable, expect_rows) in [
        (None, true, false),
        (Some(json!(null)), true, false),
        (Some(json!([])), false, false),
        (Some(json!([FIXTURE])), false, true),
    ] {
        let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
        let mut rt = new_runtime(gate, Locale::Fr);
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| {
            let mut data = state(false, vec![owned(A)], Some(A), false);
            data.as_object_mut().unwrap().remove("searchHistory");
            if let Some(history) = history {
                data["searchHistory"] = history;
            }
            data
        });
        press(&mut rt, ENTRY);
        assert_eq!(
            rt.find("product-search-history-unavailable").is_some(),
            expected_unavailable
        );
        assert_eq!(rt.find("product-search-history").is_some(), expect_rows);
        assert!(peer.requests.try_recv().is_err());
        press(&mut rt, "product-lock-vault");
        assert!(rt.find("product-lock-pending").is_some());
        assert!(!rt.accessibility_json().to_string().contains(FIXTURE));
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "lock");
            assert_eq!(wire["payload"], json!({}));
            confirmed_lock()
        });
        assert!(rt.find("product-locked").is_some());
        assert!(rt.find("product-search-history").is_none());
        assert!(peer.requests.try_recv().is_err());
    }
}

#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

#[test]
fn product_search_retains_electron_layout_and_explicit_keyboard_controls() {
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut data = state(false, vec![owned(A)], Some(A), false);
        data["searchHistory"] = json!(["quietly#EUW", "lumen#soft"]);
        data
    });
    press(&mut rt, ENTRY);
    let bounds = |rt: &Runtime<ReadSurface>, key: &str| {
        keyed(&rt.accessibility_json(), key).expect(key)["bounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    let page = bounds(&rt, "product-search");
    let form = bounds(&rt, "product-search-form");
    let field = bounds(&rt, "product-search-field");
    let history = bounds(&rt, "product-search-history");
    let recent = bounds(&rt, "product-search-recent-0");
    assert_eq!(&page[..2], &[248., 76.]);
    // Source CSS measurements at 1080 x 680: header 64, inset 24,
    // a 44px query, 16px section gap, 64px recent rows.
    assert!((form[0] - page[0] - 25.).abs() <= 2.);
    assert!((form[1] - page[1] - 89.).abs() <= 2.);
    assert_eq!(field[3], 44.);
    assert!((history[1] - (form[1] + form[3]) - 16.).abs() <= 1.);
    assert_eq!(recent[3], 64.);
    let tree = rt.accessibility_json();
    assert!(focussed(&tree, INPUT));
    assert!(keyed(&tree, "product-back").is_some());
    assert!(peer.requests.try_recv().is_err());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-search-idle.rgba",
        "PEAKS_QA_SEARCH_DIR",
    );

    // Clear is a local edit, not a search, and restores focus.
    key(&mut rt, Key::Text("Sample#QA".into()));
    assert!(rt.find("product-search-clear").is_some());
    press(&mut rt, "product-search-clear");
    assert!(rt.find("product-search-clear").is_none());
    assert!(focussed(&rt.accessibility_json(), INPUT));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    key(&mut rt, Key::Text(FIXTURE.into()));
    press(&mut rt, "product-search-submit");
    assert!(rt.find("product-search-pending").is_some());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "search");
        player_result(FIXTURE)
    });
    assert!(rt.find("product-search-result-0").is_some());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-search-result.rgba",
        "PEAKS_QA_SEARCH_DIR",
    );
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), ENTRY));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_search_result_summary_uses_current_revision_and_never_issues_more_wire_requests() {
    // Use the ordinary product controller and explicit synthetic capability;
    // no provider lookup, account IDs, write tickets or live data.
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, ENTRY);
    key(&mut rt, Key::Text(FIXTURE.into()));
    key(&mut rt, Key::Enter);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "search");
        let mut row = player_result(FIXTURE);
        row[0]["peakRank"] = json!("Radiant #418");
        row[0]["games"] = json!(["Teamfight Tactics"]);
        row
    });
    press(&mut rt, "product-search-result-0");
    assert!(rt.find("product-search-detail").is_some());
    let tree = rt.accessibility_json().to_string();
    for label in [
        FIXTURE,
        "Ascendant 2 · 0 RR",
        "Radiant #418",
        "Teamfight Tactics",
        "Indisponible",
    ] {
        assert!(tree.contains(label), "{label}: {tree}");
    }
    for hidden in ["provider-canary", "puuid-canary", "match-canary"] {
        assert!(!tree.contains(hidden));
    }
    assert!(rt.find(INPUT).is_none());
    assert!(focussed(
        &rt.accessibility_json(),
        "product-search-detail-heading"
    ));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-search-summary.rgba",
        "PEAKS_QA_SEARCH_DIR",
    );

    // The single header Back returns to the origin instead of clearing
    // the whole search. Local escape has the same behavior.
    assert!(rt.find("product-search-detail-back").is_none());
    press(&mut rt, "product-back");
    assert!(focussed(
        &rt.accessibility_json(),
        "product-search-result-0"
    ));
    press(&mut rt, "product-search-result-0");
    key(&mut rt, Key::Escape);
    assert!(focussed(
        &rt.accessibility_json(),
        "product-search-result-0"
    ));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());

    // Back from the selected summary restores the origin, then a second
    // explicit Back leaves Search.
    press(&mut rt, "product-search-result-0");
    press(&mut rt, "product-back");
    press(&mut rt, "product-back");
    assert!(rt.find("product-search").is_none());
    assert!(focussed(&rt.accessibility_json(), ENTRY));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());

    // A selected summary disappears on privacy revocation.
    press(&mut rt, ENTRY);
    key(&mut rt, Key::Text(FIXTURE.into()));
    key(&mut rt, Key::Enter);
    receive(&mut rt, &worker, &peer, |_| player_result(FIXTURE));
    press(&mut rt, "product-search-result-0");
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    let tree = rt.accessibility_json().to_string();
    assert!(rt.find("product-search-detail").is_none());
    assert!(!tree.contains(FIXTURE));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn search_result_revisions_cannot_retarget_a_stale_row_after_edit_or_update() {
    use crate::product_reader::Intent;
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut reader = Reader::new(gate);
    assert!(reader.act(Intent::Refresh));
    let job = reader.take_job().unwrap();
    let done = thread::scope(|ctx| {
        let pending = ctx.spawn(|| job.run(&worker));
        let wire = peer.take();
        peer.send(json!({"id":wire["id"],"result":state(false,vec![owned(A)],Some(A),false)}));
        pending.join().unwrap()
    });
    assert!(reader.complete(done));
    assert!(reader.act(Intent::OpenSearch));
    let query = |reader: &mut Reader| {
        assert!(reader.begin_search(FIXTURE));
        let job = reader.take_job().unwrap();
        let done = thread::scope(|ctx| {
            let pending = ctx.spawn(|| job.run(&worker));
            let wire = peer.take();
            peer.send(json!({"id":wire["id"],"result":player_result(FIXTURE)}));
            pending.join().unwrap()
        });
        assert!(reader.complete(done));
        reader
            .with_search_results(|revision, _, _| revision)
            .unwrap()
    };
    let first = query(&mut reader);
    assert!(!reader.open_search_result(first, 9));
    assert!(reader.open_search_result(first, 0));
    assert!(reader.close_search_result(first, 0));
    reader.edit_search();
    assert!(!reader.open_search_result(first, 0));
    let second = query(&mut reader);
    assert_ne!(first, second);
    assert!(!reader.open_search_result(first, 0));
    assert!(reader.open_search_result(second, 0));
    reader.set_private(true);
    assert!(reader.with_search_results(|_, _, _| ()).is_none());
    assert!(!reader.close_search_result(second, 0));
    assert!(peer.requests.try_recv().is_err());
}

#[path = "../qa/button_contrast.rs"]
mod search_contrast;

#[test]
fn product_search_button_contrast_survives_hover_and_press() {
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    rt.set_system_reduced_motion(true);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, ENTRY);
    for valid in [false, true] {
        if valid {
            // The previous pointer press on the disabled submit has changed
            // focus. Explicitly enter the query field as a real user would.
            assert!(rt.accessibility_action(INPUT, rune::rune_a11y::Action::Focus, None));
            rt.step_headless(0.017);
            assert!(focussed(&rt.accessibility_json(), INPUT));
            key(&mut rt, Key::Text(FIXTURE.into()));
            assert!(rt.accessibility_json().to_string().contains(FIXTURE));
        }
        let button = "product-search-submit";
        let tree = rt.accessibility_json();
        let disabled = keyed(&tree, button).unwrap()["states"]
            .as_array()
            .is_some_and(|states| states.iter().any(|state| state == "disabled"));
        assert_eq!(
            disabled, !valid,
            "submit validity must precede contrast check"
        );
        search_contrast::assert_button(&mut rt, button, valid);
        let (x, y) = rt.find(button).expect("Search button");
        rt.pointer_move(x, y);
        for _ in 0..24 {
            rt.step_headless(0.017);
        }
        search_contrast::assert_button(&mut rt, button, valid);
        rt.pointer_down(x, y);
        for _ in 0..24 {
            rt.step_headless(0.017);
        }
        search_contrast::assert_button(&mut rt, button, valid);
        rt.cancel_pointer();
        rt.pointer_move(1., 1.);
        rt.step_headless(0.017);
    }
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[cfg(feature="daily")]
#[test]
fn daily_follow_saved_history_and_unfollow_use_displayed_player(){
    let (gate,worker,peer)=pair_with_host(ProductGate::fixture_search(WAIT));
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt,&worker,&peer,false);
    press(&mut rt,ENTRY);
    key(&mut rt,Key::Text(FIXTURE.into()));
    key(&mut rt,Key::Enter);
    let mut rows=player_result(FIXTURE);
    rows[0]["matches"]=json!([archived("reader-archive-0")]);
    receive(&mut rt,&worker,&peer,|_|rows.clone());
    press(&mut rt,"product-search-result-0");
    assert!(rt.find("product-history-preview-0").is_some());
    press(&mut rt,"product-history-preview-0");
    assert!(rt.find("product-recap-open").is_some());
    press(&mut rt,"product-back");
    assert!(rt.find("product-search-detail").is_some());
    press(&mut rt,"daily-follow");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"toggle_follow");
        assert_eq!(wire["payload"],json!({"riotId":FIXTURE,"follow":true}));
        let mut v=state(false,vec![owned(A)],Some(A),false);
        rows[0]["followed"]=json!(true);
        v["followed"]=rows;
        v
    });
    press(&mut rt,"product-watch-saved-0");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"toggle_follow");
        assert_eq!(wire["payload"],json!({"riotId":FIXTURE,"follow":false}));
        let mut v=state(false,vec![owned(A)],Some(A),false);
        v["followed"]=json!([]);
        v
    });
    assert!(rt.find("product-watchlist-empty").is_some());
}
