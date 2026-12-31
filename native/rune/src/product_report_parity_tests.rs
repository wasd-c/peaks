//! Reports through the composed native Product host and correlated fixture.
use super::*;
use crate::locked_product_host::fixture_read_app;
use std::time::Instant;
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

fn valorant_recap(detail: Value) -> (Runtime<ReadSurface>, ProductWorker, Peer) {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    rt.set_system_reduced_motion(true);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| archive_fixture(1));
    receive(&mut rt, &worker, &peer, |_| json!([detail.clone()]));
    press(&mut rt, "product-report-0");
    receive(&mut rt, &worker, &peer, |_| detail);
    press(&mut rt, "product-recap-open");
    assert!(rt.find("product-match-recap").is_some());
    (rt, worker, peer)
}

#[test]
fn recap_keeps_events_in_order_and_scrolls_to_overtime() {
    let mut detail = archived("reader-archive-0");
    detail["mode"] = json!("competitive");
    detail["map"] = json!("Duality");
    let mut rounds = vec![json!({"won":true, "events":[]}); 28];
    rounds[1] = json!({"won":null, "events":["headshot", "kill", "kill", "defuse"]});
    rounds[2] = json!({"won":false, "events":["plant"]});
    detail["roundTimeline"] = json!(rounds);
    let (mut rt, _worker, _peer) = valorant_recap(detail);
    rt.set_viewport((600., 520.), 1.);
    rt.step_headless(0.017);
    let tree = rt.accessibility_json();
    let dialog = keyed(&tree, "product-match-recap").unwrap();
    #[cfg(feature = "daily")]
    assert!(dialog.to_string().contains("Bind / Compétition"));
    let track = keyed(dialog, "product-recap-rounds").unwrap();
    assert_eq!(track["name"], "Chronologie des manches");
    assert_eq!(
        keyed(track, "product-recap-round-2").unwrap()["name"],
        "Manche 2, Résultat indisponible, Tir à la tête, Élimination, Élimination, Spike désamorcé"
    );
    assert_eq!(
        keyed(track, "product-recap-round-3").unwrap()["name"],
        "Manche 3, Défaite, Spike posé"
    );
    let elements = rt.elements();
    let rect = |key: &str| {
        elements
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    assert_eq!(rect("recap-event-2-0")[1] - rect("recap-event-2-3")[1], 72.);
    assert_eq!(rect("recap-result-1")[1], rect("recap-result-28")[1]);
    assert_eq!(
        rect("recap-result-28")[0] - rect("recap-result-1")[0],
        27. * 36.
    );
    let switches = elements
        .iter()
        .filter_map(|e| e.key.as_deref()?.strip_prefix("recap-switch-"))
        .collect::<Vec<_>>();
    assert_eq!(switches, ["13", "25", "26", "27", "28"]);
    let key = "product-recap-rounds";
    let max = rt.scroll_max_f64(key).unwrap().0;
    assert!(max > 0.);
    assert!(rt.accessibility_action(key, rune::rune_a11y::Action::Focus, None));
    rt.step_headless(0.017);
    rt.key(rune::KeyEvent::from(rune::Key::Right));
    for _ in 0..30 {
        rt.step_headless(0.017);
    }
    assert!(rt.scroll_offset_f64(key).unwrap().0 > 0.);
    let (x, y) = rt.find(key).unwrap();
    rt.wheel_xy(x, y, -2000., 0.);
    rt.step_headless(0.017);
    assert_eq!(rt.scroll_offset_f64(key).unwrap().0, max);
    assert!(rt.find("recap-result-28").is_some());
    capture::capture_in(
        &mut rt,
        "product-match-recap",
        "recap-overtime.rgba",
        "PEAKS_QA_SHARED_REPORT_DIR",
    );
}

#[test]
fn recap_marks_the_correct_sides_for_each_queue() {
    for (mode, count, expected) in [
        ("Premier", 26, &[13, 25, 26][..]),
        ("Unrated", 12, &[]),
        ("Unrated", 25, &[13, 25]),
        ("Swiftplay", 9, &[5, 9]),
        ("Spike Rush", 6, &[4]),
        ("Escalation", 13, &[]),
    ] {
        let mut detail = archived("reader-archive-0");
        detail["mode"] = json!(mode);
        detail["roundTimeline"] = json!(vec![json!({"won":true, "events":[]}); count]);
        let (rt, _worker, _peer) = valorant_recap(detail);
        let switches = rt
            .elements()
            .iter()
            .filter_map(|e| {
                e.key
                    .as_deref()?
                    .strip_prefix("recap-switch-")?
                    .parse::<usize>()
                    .ok()
            })
            .collect::<Vec<_>>();
        assert_eq!(switches, expected, "{mode}");
        // The default 1080-wide fixture fits 25 round columns before scrolling.
        let overflow = rt.scroll_max_f64("product-recap-rounds").unwrap().0;
        assert_eq!(overflow > 0., count > 25, "{mode}");
    }
}

#[test]
fn recap_distinguishes_missing_pending_and_free_for_all_and_uses_recorded_score() {
    for (ffa, pending, message) in [
        (false, false, "Chronologie des manches indisponible"),
        (false, true, "Chargement des détails des matchs…"),
        (true, false, ""),
    ] {
        let mut detail = archived("reader-archive-0");
        detail["freeForAll"] = json!(ffa);
        detail["enrichmentPending"] = json!(pending);
        if ffa {
            detail["roundTimeline"] = json!([{"won":true,"events":["kill"]}]);
        }
        detail["teams"][0]["players"][0]["stats"] = json!({"combatScore":989,"roundsPlayed":0});
        let (rt, _worker, _peer) = valorant_recap(detail);
        let tree = rt.accessibility_json();
        let recap = keyed(&tree, "product-match-recap").unwrap().to_string();
        assert!(recap.contains("Score 989") && !recap.contains("ACS"));
        assert!(!recap.contains("product-recap-rounds"));
        if ffa {
            assert!(!recap.contains("Chronologie des manches"));
        } else {
            assert!(recap.contains(message));
        }
    }
}

fn settle(rt: &mut Runtime<ReadSurface>, key: &str) {
    let deadline = Instant::now() + WAIT;
    while rt.find(key).is_none() {
        assert!(Instant::now() < deadline, "missing {key}");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
}

fn ack(rt: &mut Runtime<ReadSurface>, peer: &Peer, command: &str, payload: Value, result: Value) {
    let deadline = Instant::now() + WAIT;
    let wire: Value = loop {
        if let Ok(frame) = peer.requests.try_recv() {
            assert_eq!(frame.last(), Some(&b'\n'));
            break serde_json::from_slice(&frame).unwrap();
        }
        assert!(Instant::now() < deadline, "missing {command}");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    };
    assert_eq!(wire["command"], command);
    assert_eq!(wire["payload"], payload);
    peer.send(json!({"id":wire["id"],"result":result}));
}

#[test]
fn shared_report_contract_owned_archive_renders_ten_anonymous_tiles_without_profile_actions() {
    let (_, worker, peer) = pair();
    let mut rt =
        fixture_read_app(worker, Locale::Fr).headless_runtime((1060., 900.), Env::new(true, 1.));
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    ack(
        &mut rt,
        &peer,
        "state",
        json!({}),
        state(false, vec![owned(A)], Some(A), false),
    );
    settle(&mut rt, "product-account-0");
    press(&mut rt, "product-account-0");
    ack(
        &mut rt,
        &peer,
        "account_activity",
        json!({"accountId":A}),
        archive_fixture(1),
    );
    ack(
        &mut rt,
        &peer,
        "account_match",
        json!({"accountId":A,"matchIds":["reader-archive-0"]}),
        json!([archived("reader-archive-0")]),
    );
    settle(&mut rt, "product-report-0");
    press(&mut rt, "product-report-0");
    let mut match_data = archived("reader-archive-0");
    let player = |n| {
        if n == 8 {
            json!({"hidden":true,"riotId":"hidden-riot-canary","agent":"Veto",
                "accountLevel":987654,"stats":{"kills":987654}})
        } else {
            let agent = match n {
                1 | 3 => "Jett",
                2 => "Raze",
                4 => "Omen",
                5 => "Sage",
                6 => "Reyna",
                7 => "wire-agent-canary",
                9 => "Viper",
                10 => "Cypher",
                _ => "",
            };
            let mut player = json!({"self":n==4,"riotId":"private-riot-canary","agent":agent,"puuid":"private-puuid",
            "accountLevel":98+n,"currentRankTier":20,"peakRankTier":22,"peakRank":"untrusted-rank-canary",
            "stats":if n==4 {
                json!({"kills":24,"deaths":13,"assists":6,"roundsPlayed":21,"combatScore":6678,"performanceScore":397,
                    "damage":4977,"headshots":19,"bodyshots":42,"legshots":0})
            } else {
                json!({"kills":0,"deaths":2,"roundsPlayed":3,"combatScore":0})
            }});
            if n == 2 {
                player["overallStats"] = json!({"scope":"recent","source":"authenticated-client-history",
                    "matchesPlayed":3,"kills":50,"deaths":25,"roundsPlayed":40,"combatScore":9000,"damage":6000});
            }
            if n == 7 {
                // Unexpected optional values never poison valid match stats.
                player["accountLevel"] = json!(-1);
                player["currentRankTier"] = json!("invalid-rank");
                player["overallStats"] =
                    json!({"scope":"recent","source":"unknown","matchesPlayed":3,"kills":900001});
            }
            player
        }
    };
    match_data["teams"] = json!([
        {"won":true,"score":13,"players":(1..=5).map(player).collect::<Vec<_>>()},
        {"won":false,"score":8,"players":(6..=10).map(player).collect::<Vec<_>>()}
    ]);
    match_data["roundTimeline"] = json!([{"won":true,"events":["plant","kill"]}]);
    ack(
        &mut rt,
        &peer,
        "account_match",
        json!({"accountId":A,"matchId":"reader-archive-0"}),
        match_data,
    );
    settle(&mut rt, "product-report-player-10");
    let deadline = Instant::now() + WAIT;
    while rt.state.report_art_ready_count() != 9 {
        assert!(
            Instant::now() < deadline,
            "report portrait decoding did not settle"
        );
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
    let tree = rt.accessibility_json();
    for (team, range) in [(1, 1..=5), (2, 6..=10)] {
        let board = keyed(&tree, &format!("product-report-team-{team}")).unwrap();
        for slot in range {
            let card = keyed(board, &format!("product-report-player-{slot}")).unwrap();
            assert_eq!(card["bounds"][3], 231.0);
            assert!(!card.to_string().contains("\"role\":\"button\""));
        }
    }
    let own = keyed(&tree, "product-report-player-4").unwrap().to_string();
    for field in [
        "Vous 4",
        "Omen",
        "Niveau 102",
        "Diamant 3",
        "Ascendant 2",
        "K/D/A 24/13/6",
        if cfg!(feature="daily"){"397/500"}else{"318"},
        "237",
        "31%",
        "Global indisponible",
    ] {
        assert!(own.contains(field), "missing {field}");
    }
    let zero = keyed(&tree, "product-report-player-1").unwrap().to_string();
    assert!(zero.contains("K/D/A 0/2/-"));
    let recent = keyed(&tree, "product-report-player-2").unwrap().to_string();
    assert!(recent.contains("Statistiques de la partie et parties récentes."));
    assert!((cfg!(feature="daily") || recent.contains("225")) && recent.contains("150"));
    let hidden = keyed(&tree, "product-report-player-8").unwrap().to_string();
    assert!(hidden.contains("Joueur masqué") && !hidden.contains("K/D/A"));
    for marker in [
        "hidden-riot-canary",
        "private-riot-canary",
        "wire-agent-canary",
        "private-puuid",
        "untrusted-rank-canary",
        "invalid-rank",
        "Veto",
        "900001",
        "987654",
    ] {
        assert!(!tree.to_string().contains(marker));
    }
    capture::capture_in(
        &mut rt,
        "product-valorant-scoreboard",
        "product-report.rgba",
        "PEAKS_QA_SHARED_REPORT_DIR",
    );
    press(&mut rt, "product-recap-open");
    settle(&mut rt, "product-match-recap");
    let recap_tree=rt.accessibility_json();
    let recap=keyed(&recap_tree,"product-match-recap").unwrap();
    assert_eq!(recap["role"],"dialog");
    let recap_text=recap.to_string();
    for marker in ["ACS 318", "ADR 237", "HS% 31%", "K/D/A 24 / 13 / 6", "Spike posé"] {
        assert!(recap_text.contains(marker),"missing recap {marker}");
    }
    for private in ["private-riot-canary","private-puuid","hidden-riot-canary","987654","reader-archive-0"] {
        assert!(!recap_text.contains(private));
    }
    assert!(peer.requests.try_recv().is_err());
    capture::capture_in(&mut rt,"product-match-recap","product-recap.rgba","PEAKS_QA_SHARED_REPORT_DIR");
    press(&mut rt,"product-recap-full-report");
    assert!(rt.find("product-match-recap").is_none());
    assert!(focussed(&rt.accessibility_json(),"product-recap-open"));
    assert!(rt.find("product-report-player-4").is_some());
    press(&mut rt, "product-timeline-toggle");
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Pose du spike")
    );
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-back");
    assert_eq!(
        rt.state.report_art_ready_count(),
        0,
        "report art released when leaving"
    );
    assert!(focussed(&rt.accessibility_json(), "product-report-0"));
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-valorant-scoreboard").is_none());
    assert!(rt.find("product-report-player-4").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn shared_report_contract_live_is_a_local_state_view_not_a_poll_or_player_action() {
    let (_, worker, peer) = pair();
    let mut rt =
        fixture_read_app(worker, Locale::Fr).headless_runtime((1060., 900.), Env::new(true, 1.));
    let mut live = state(false, vec![owned(A)], Some(A), false);
    live["gameDetected"] = json!(true);
    live["currentMatch"] = json!({
        "game":"VALORANT", "phase":"live", "accountId":A,
        "map":"Abyss", "isStale":true, "matchId":"live-id-canary",
        "teams":[
            {"score":0,"players":[{"self":true,"riotId":"self-id-canary",
                "stats":{"kills":0,"deaths":1,"assists":2,"combatScore":0,"roundsPlayed":2}},
                {"hidden":true,"name":"hidden-name-canary","stats":{"damage":987654}}]},
            {"score":"1","players":[{"name":"opponent-name-canary","stats":{"kills":1}},
                {"name":"other-name-canary","stats":{}}]}
        ]
    });
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    ack(&mut rt, &peer, "state", json!({}), live.clone());
    settle(&mut rt, "product-live-entry");
    press(&mut rt, "product-live-entry");
    for _ in 0..36 {
        rt.step_headless(0.017);
    }
    let tree = rt.accessibility_json();
    assert!(focussed(&tree, "product-live-heading"));
    for field in [
        "Abyss",
        "0 : 1",
        "Dernier état reçu",
        "En attente de mise à jour",
        "0/1/2",
        "Joueur masqué",
    ] {
        assert!(tree.to_string().contains(field), "missing {field}");
    }
    for field in [
        "id-canary",
        "name-canary",
        "987654",
        "live-disclosure",
        "live-reorder",
    ] {
        assert!(!tree.to_string().contains(field), "unexpected {field}");
    }
    for index in 1..=4 {
        let row = keyed(&tree, &format!("product-live-player-{index}")).unwrap();
        assert_eq!(row["bounds"][3], 56.0);
        assert_eq!(row["role"], "group");
    }
    assert!(
        peer.requests.try_recv().is_err(),
        "opening and painting cannot call activity"
    );
    capture::capture_in(
        &mut rt,
        "product-live-board",
        "product-live.rgba",
        "PEAKS_QA_SHARED_REPORT_DIR",
    );
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), "product-live-entry"));
    press(&mut rt, "product-refresh");
    let mut idle = state(false, vec![owned(A)], Some(A), false);
    idle["gameDetected"] = json!(false);
    ack(&mut rt, &peer, "state", json!({}), idle);
    settle(&mut rt, "product-live-entry");
    press(&mut rt, "product-live-entry");
    assert!(rt.find("product-live-empty").is_some());
    assert!(rt.find("product-live-player-1").is_none());
    press(&mut rt, "product-back");
    press(&mut rt, "product-refresh");
    live["accounts"][0].as_object_mut().unwrap().remove("owned");
    ack(&mut rt, &peer, "state", json!({}), live);
    settle(&mut rt, "product-live-entry");
    press(&mut rt, "product-live-entry");
    assert!(
        rt.find("product-live-unavailable").is_some(),
        "legacy ownership does not admit a board"
    );
    assert!(rt.find("product-live-player-1").is_none());
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-live").is_none());
    assert!(peer.requests.try_recv().is_err());
}

fn show_live(rt: &mut Runtime<ReadSurface>, peer: &Peer, current: Value) {
    press(rt, "product-refresh");
    let mut snapshot = state(false, vec![owned(A), owned(B)], Some(A), false);
    snapshot["currentMatch"] = current;
    snapshot["gameDetected"] = json!(true);
    ack(rt, peer, "state", json!({}), snapshot);
    settle(rt, "product-live-entry");
    press(rt, "product-live-entry");
    for _ in 0..36 {
        rt.step_headless(0.017);
    }
    assert!(
        peer.requests.try_recv().is_err(),
        "Live must not send a command"
    );
}

#[test]
fn shared_live_league_and_tft_use_native_tables_with_authorized_numeric_snapshots() {
    let scenes: Value =
        serde_json::from_str(include_str!("../fixtures/live-scenarios.json")).unwrap();
    let (_, worker, peer) = pair();
    let mut rt =
        fixture_read_app(worker, Locale::Fr).headless_runtime((1060., 900.), Env::new(true, 1.));
    rt.step_headless(0.);
    let mut league = scenes["league"].clone();
    league["accountId"] = json!(A);
    league["teams"][0]["players"][0]["stats"]["kills"] = json!(0);
    league["teams"][0]["players"][0]["stats"]["minions"] = json!(0);
    league["teams"][0]["players"][0]["stats"]["gold"] = json!(1234);
    league["teams"][0]["players"][0]["stats"]
        .as_object_mut()
        .unwrap()
        .remove("level");
    league["teams"][1]["players"][0]["hidden"] = json!(true);
    league["teams"][1]["players"][0]["stats"]["gold"] = json!(987654);
    show_live(&mut rt, &peer, league.clone());
    let tree = rt.accessibility_json();
    let own = keyed(&tree, "product-live-player-1").unwrap().to_string();
    assert!(own.contains("1234") && own.contains("0/") && own.contains("—"));
    assert!(!tree.to_string().contains("Practice") && !tree.to_string().contains("987654"));
    assert_eq!(
        keyed(&tree, "product-live-player-1").unwrap()["bounds"][3],
        206.0
    );
    assert!(keyed(&tree, "product-live-player-10").is_some());
    capture::capture_in(
        &mut rt,
        "product-live-board",
        "product-live-league.rgba",
        "PEAKS_QA_LIVE_TABLE_DIR",
    );
    press(&mut rt, "product-back");

    let mut tft = scenes["tft"].clone();
    tft["accountId"] = json!(A);
    tft["freeForAll"] = json!(true);
    tft["teams"][0]["players"][0]["stats"] = json!({"standing":3,"health":0.5,"boardUnits":0});
    tft["teams"][0]["players"][1]["stats"] = json!({"placement":2,"health":0});
    tft["teams"][0]["players"][2]["stats"] = json!({"placement":4});
    show_live(&mut rt, &peer, tft.clone());
    let tree = rt.accessibility_json();
    let first = keyed(&tree, "product-live-player-1").unwrap();
    assert_eq!(first["bounds"][3], 42.0);
    let tft_cells = |row: &Value| {
        row["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|cell| {
                cell["name"]
                    .as_str()
                    .filter(|label| {
                        *label == "—" || label.chars().next().is_some_and(|c| c.is_ascii_digit())
                    })
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(tft_cells(first), ["3", "0,5", "0"]);
    let incomplete = keyed(&tree, "product-live-player-3").unwrap();
    assert_eq!(
        tft_cells(incomplete),
        ["—", "—", "—"],
        "final placement is not standing"
    );
    assert!(keyed(&tree, "product-live-player-8").is_some());
    assert!(!tree.to_string().contains("Tactician"));
    capture::capture_in(
        &mut rt,
        "product-live-board",
        "product-live-tft.rgba",
        "PEAKS_QA_LIVE_TABLE_DIR",
    );

    let players = tft["teams"][0]["players"].as_array().unwrap();
    let mut duos = tft.clone();
    duos["teamMode"] = json!("duos");
    duos["freeForAll"] = json!(false);
    duos["teams"] = json!([
        {"grouping":"duo","name":"untrusted-team","players":players[..2]},
        {"grouping":"unassigned","players":players[2..3]}
    ]);
    press(&mut rt, "product-back");
    show_live(&mut rt, &peer, duos.clone());
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("Duo 1") && tree.contains("Joueurs non assignés"));
    assert!(!tree.contains("untrusted-team"));

    duos["teams"][0]["players"] = json!(players[..1]);
    let mut wrong_account = tft.clone();
    wrong_account["accountId"] = json!(B);
    league["phase"] = json!("pregame");
    tft.as_object_mut().unwrap().remove("accountId");
    let foreign = [duos, wrong_account, league, tft];
    for invalid in foreign {
        press(&mut rt, "product-back");
        show_live(&mut rt, &peer, invalid);
        assert!(rt.find("product-live-unavailable").is_some());
        assert!(rt.find("product-live-player-1").is_none());
    }
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_nonvalorant_report_places_typed_statistics_in_cards_and_tft_board_tiles() {
    for game in ["League of Legends", "Teamfight Tactics"] {
        let (_, worker, peer) = pair();
        let mut rt = fixture_read_app(worker, Locale::Fr)
            .headless_runtime((1280., 820.), Env::new(true, 1.));
        rt.step_headless(0.);
        press(&mut rt, "product-refresh");
        ack(
            &mut rt,
            &peer,
            "state",
            json!({}),
            state(false, vec![owned(A)], Some(A), false),
        );
        settle(&mut rt, "product-account-0");
        press(&mut rt, "product-account-0");
        ack(
            &mut rt,
            &peer,
            "account_activity",
            json!({"accountId":A}),
            archive_fixture(1),
        );
        let mut match_data = archived("reader-archive-0");
        match_data["game"] = json!(game);
        if game == "Teamfight Tactics" {
            match_data["result"] = json!("Top 4");
            match_data["map"] = Value::Null;
            match_data["mode"] = json!("Ranked");
            match_data["score"] = json!(1);
            match_data["delta"] = json!("+33 LP");
            match_data["durationSeconds"] = json!(2010);
        } else {
            match_data["result"] = json!("Win");
            match_data["map"] = json!("Summoner's Rift");
            match_data["mode"] = json!("Ranked Solo/Duo");
            match_data["score"] = json!("7/4/0");
            match_data["delta"] = json!("+24 LP");
            match_data["durationSeconds"] = json!(1725);
        }
        match_data["teams"] = json!([{"players":[
            {"self":true,"riotId":"not-visible","stats":{"kills":7,"deaths":4,"gold":0,"minions":202,"level":9,"damage":142,"placement":1,"vision":12},
             "composition":{"setNumber":17,
             "units":(0..8).map(|i|json!({"id":"private-unit-name","stars":if i==0 {3}else{2},"items":[]})).collect::<Vec<_>>(),
             "traits":[{"id":"private-trait-name","count":4,"tier":2},{"id":"private-trait-name","count":3,"tier":1}],
             "augments":["private-augment-name"]}},
            {"hidden":true,"stats":{"kills":987654,"placement":8},"composition":{"units":[{"stars":3,"id":"hidden-board"}]}}
        ]}]);
        ack(
            &mut rt,
            &peer,
            "account_match",
            json!({"accountId":A,"matchIds":["reader-archive-0"]}),
            json!([match_data.clone()]),
        );
        settle(&mut rt, "product-report-0");
        press(&mut rt, "product-report-0");
        ack(
            &mut rt,
            &peer,
            "account_match",
            json!({"accountId":A,"matchId":"reader-archive-0"}),
            match_data,
        );
        settle(&mut rt, "product-report-player-2");
        let tree = rt.accessibility_json();
        let visible = keyed(&tree, "product-report-player-1").unwrap().to_string();
        let hidden = keyed(&tree, "product-report-player-2").unwrap().to_string();
        assert!(!hidden.contains("987654"));
        for marker in [
            "not-visible",
            "private-unit-name",
            "private-trait-name",
            "private-augment-name",
            "hidden-board",
        ] {
            assert!(!tree.to_string().contains(marker));
        }
        let name = if game == "Teamfight Tactics" {
            assert!(
                visible.contains("Plateau final")
                    && visible.contains("Objets 0")
                    && visible.contains("Place 1")
            );
            let unit = keyed(&tree, "product-report-board-unit-1-7").unwrap();
            assert!(unit.to_string().contains("Unité 8"));
            assert!(keyed(&tree, "product-report-board-unit-1-8").is_none());
            "product-tft-report.rgba"
        } else {
            assert!(
                visible.contains("K/D/A 7/4/-")
                    && visible.contains("202")
                    && visible.contains("Vision")
            );
            assert!(keyed(&tree, "product-report-board-unit-1-0").is_none());
            "product-league-report.rgba"
        };
        capture::capture_in(
            &mut rt,
            "product-report-detail",
            name,
            "PEAKS_QA_HISTORY_VISUAL_DIR",
        );
        press(&mut rt,"product-recap-open");
        let recap=rt.accessibility_json();
        let dialog=keyed(&recap,"product-match-recap").unwrap().to_string();
        if game=="Teamfight Tactics" {assert!(dialog.contains("#1") && dialog.contains("Or 0"));}
        else {assert!(dialog.contains("CS 202") && dialog.contains("K/D/A 7 / 4 / -"));}
        assert!(!dialog.contains("987654") && !dialog.contains("not-visible") && !dialog.contains("private-unit-name"));
        rt.update(|s,_|s.set_private(true));
        rt.step_headless(0.017);
        assert!(rt.find("product-match-recap").is_none());
        assert!(rt.find("product-recap-open").is_none());
        assert!(peer.requests.try_recv().is_err());
    }
}

#[test]
fn shared_live_workspace_valorant_and_standby_visual_evidence() {
    let scenes: Value =
        serde_json::from_str(include_str!("../fixtures/live-scenarios.json")).unwrap();
    let (_, worker, peer) = pair();
    let mut rt =
        fixture_read_app(worker, Locale::Fr).headless_runtime((1080., 680.), Env::new(true, 1.));
    rt.step_headless(0.);
    let mut valorant = scenes["valorant"].clone();
    valorant["accountId"] = json!(A);
    show_live(&mut rt, &peer, valorant);
    let tree = rt.accessibility_json();
    let first = keyed(&tree, "product-live-player-1").unwrap();
    let sixth = keyed(&tree, "product-live-player-6").unwrap();
    assert_eq!(first["bounds"][3], 56.0);
    assert_eq!(first["bounds"][1], sixth["bounds"][1]);
    assert!(keyed(&tree, "product-live-player-10").is_some());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-live-valorant-workspace.rgba",
        "PEAKS_QA_LIVE_TABLE_DIR",
    );
    press(&mut rt, "product-back");
    press(&mut rt, "product-refresh");
    let mut idle = state(false, vec![owned(A)], Some(A), false);
    idle["gameDetected"] = json!(false);
    ack(&mut rt, &peer, "state", json!({}), idle);
    settle(&mut rt, "product-live-entry");
    press(&mut rt, "product-live-entry");
    assert!(rt.find("product-live-empty").is_some());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-live-standby-workspace.rgba",
        "PEAKS_QA_LIVE_TABLE_DIR",
    );
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_live_expands_only_current_numeric_receipt_and_sorts_within_team() {
    let (_,worker,peer)=pair();
    let mut rt=fixture_read_app(worker, Locale::Fr).headless_runtime((1280.,900.),Env::new(true,1.));
    rt.step_headless(0.);
    let fixture=json!({"game":"VALORANT","phase":"live","accountId":A,"map":"Abyss","teams":[
        {"score":2,"players":[{"self":true,"riotId":"private-live-name","stats":{"kills":0,"damage":400,"roundsPlayed":2,"headshots":0}},
            {"name":"high-stat-canary","stats":{"kills":17,"roundsPlayed":3,"damage":750}},
            {"hidden":true,"name":"hidden-live-name","stats":{"kills":987654,"damage":987654}},
            {"name":"missing-live-name"}]},
        {"score":4,"players":[{"stats":{"kills":1}},{"stats":{"kills":25}}]}
    ]});
    show_live(&mut rt,&peer,fixture);
    assert!(rt.find("product-live-expand-3").is_none());
    assert!(rt.find("product-live-expand-4").is_none());
    press(&mut rt,"product-live-expand-1");
    let tree=rt.accessibility_json();
    let stats=keyed(&tree,"product-live-detail-1").unwrap().to_string();
    for value in ["400","200","Manches jouées","Tirs à la tête"] {assert!(stats.contains(value),"missing {value}");}
    assert!(focussed(&tree,"product-live-expand-1"));
    assert!(!stats.contains("Morts") && !stats.contains("Tirs au corps"),"unavailable stats should not fill the details panel");
    assert!(stats.contains("\"0\""),"observed zero is data");
    press(&mut rt,"product-live-sort-kills");
    let tree=rt.accessibility_json();
    let y=|n|keyed(&tree,&format!("product-live-player-{n}")).unwrap()["bounds"][1].as_f64().unwrap();
    assert!(y(2)<y(1)&&y(1)<y(3)&&y(3)<y(4));
    assert!(y(6)<y(5),"each team sorts independently");
    assert!(keyed(&tree,"product-live-detail-1").is_some());
    capture::capture_in(&mut rt,"product-reader-root","product-live-expanded-sorted.rgba","PEAKS_QA_LIVE_TABLE_DIR");
    let raw=tree.to_string();for forbidden in ["private-live-name","hidden-live-name","high-stat-canary","987654"] {assert!(!raw.contains(forbidden));}
    press(&mut rt,"product-live-expand-2");
    assert!(rt.find("product-live-detail-1").is_some());
    assert!(rt.find("product-live-detail-2").is_some());
    capture::capture_in(&mut rt,"product-reader-root","product-live-compare-two.rgba","PEAKS_QA_LIVE_TABLE_DIR");
    press(&mut rt,"product-live-expand-1");
    assert!(rt.find("product-live-detail-1").is_none());
    assert!(rt.find("product-live-detail-2").is_some());
    // Existing route navigation closes the local disclosure and resets sort.
    press(&mut rt,"product-back");
    settle(&mut rt,"product-live-entry");
    press(&mut rt,"product-live-entry");
    // Layout transitions can carry the previous order for one frame. Assert
    // both actual local state and fully settled geometry after navigation.
    for _ in 0..36 { rt.step_headless(0.017); }
    let tree=rt.accessibility_json();
    assert!(rt.find("product-live-detail-2").is_none());
    assert!(keyed(&tree,"product-live-sort-source").unwrap()["states"].as_array().unwrap().iter().any(|v|v == "checked"), "source selected after reopen");
    let order = |n| keyed(&tree,&format!("product-live-player-{n}")).unwrap()["bounds"][1].as_f64().unwrap();
    assert!(order(1)<order(2), "reset should restore original order: {} vs {}", order(1),order(2));
    press(&mut rt,"product-live-expand-1");
    rt.update(|s,_|s.set_private(true));rt.step_headless(0.017);
    assert!(rt.find("product-live-detail-1").is_none());
    assert!(peer.requests.try_recv().is_err(),"details and sorting never use bridge");
}

#[test]
fn product_live_league_and_tft_interactions_preserve_zero_and_missing() {
    let (_,worker,peer)=pair();
    let mut rt=fixture_read_app(worker, Locale::Fr).headless_runtime((1280.,900.),Env::new(true,1.));rt.step_headless(0.);
    let mut league=json!({"game":"League of Legends","phase":"live","accountId":A,"teams":[{"players":[{"self":true,"stats":{"kills":0,"gold":0,"level":1}},
        {"stats":{"kills":3,"gold":1000}},{"hidden":true,"stats":{"gold":123456}}]},{"players":[{"stats":{"gold":1}}]}]});
    show_live(&mut rt,&peer,league.clone());
    press(&mut rt,"product-live-expand-1");let tree=rt.accessibility_json();
    assert!(keyed(&tree,"product-live-detail-1").unwrap().to_string().contains("Niveau"));
    press(&mut rt,"product-live-sort-gold");let tree=rt.accessibility_json();
    assert!(keyed(&tree,"product-live-player-2").unwrap()["bounds"][0].as_f64().unwrap()<keyed(&tree,"product-live-player-1").unwrap()["bounds"][0].as_f64().unwrap());
    assert!(rt.find("product-live-expand-3").is_none());
    press(&mut rt,"product-back");
    let tft=json!({"game":"Teamfight Tactics","phase":"live","accountId":A,"freeForAll":true,"teams":[{"players":[{"self":true,"stats":{"standing":4,"health":0,"boardUnits":0}},
       {"stats":{"standing":2,"health":50.5,"boardUnits":2}}, {"stats":{"health":1,"placement":1}}]}]});
    show_live(&mut rt,&peer,tft);press(&mut rt,"product-live-sort-standing");let tree=rt.accessibility_json();
    let y=|n|keyed(&tree,&format!("product-live-player-{n}")).unwrap()["bounds"][1].as_f64().unwrap();
    assert!(y(2)<y(1)&&y(1)<y(3),"final placement isn't current standing");
    press(&mut rt,"product-live-expand-1");let tree=rt.accessibility_json();
    let stats=keyed(&tree,"product-live-detail-1").unwrap().to_string();assert!(stats.contains("Points de vie")&&stats.contains("Unités sur le plateau"));
    press(&mut rt,"product-live-expand-2");let tree=rt.accessibility_json();assert!(keyed(&tree,"product-live-detail-2").unwrap().to_string().contains("50,5"));
    assert!(rt.find("product-live-detail-1").is_none(),"single TFT scout detail");
    press(&mut rt,"product-back");league["teams"][0]["players"][0]["stats"]["gold"]=json!(7);
    show_live(&mut rt,&peer,league);assert!(rt.find("product-live-detail-2").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_live_reorder_keyboard_and_pointer_are_local_and_receipt_bound() {
    let (_,worker,peer)=pair();
    let mut rt=fixture_read_app(worker, Locale::Fr).headless_runtime((1280.,900.),Env::new(true,1.));
    rt.step_headless(0.);
    let mut fixture=json!({"game":"VALORANT","phase":"live","accountId":A,"map":"Abyss","teams":[
        {"score":2,"players":[{"self":true,"riotId":"private-live-name","stats":{"kills":1}},
            {"hidden":true,"stats":{"kills":987654}},{"name":"high-stat-canary","stats":{"kills":17}},
            {"stats":{"kills":4}}]},
        {"score":4,"players":[{"stats":{"kills":1}},{"stats":{"kills":25}}]}
    ]});
    show_live(&mut rt,&peer,fixture.clone());
    assert!(rt.find("product-live-reorder-2").is_none());
    let ordered=|rt:&Runtime<ReadSurface>, numbers:&[u8]| {
        let tree=rt.accessibility_json();
        numbers.windows(2).all(|p| {
            let y=|n|keyed(&tree,&format!("product-live-player-{n}")).unwrap()["bounds"][1].as_f64().unwrap();
            y(p[0])<y(p[1])
        })
    };
    fn key(rt:&mut Runtime<ReadSurface>,key:rune::Key){rt.key(rune::KeyEvent::from(key));rt.step_headless(0.017);}
    press(&mut rt,"product-live-reorder-1");
    key(&mut rt,rune::Key::End);
    assert!(ordered(&rt,&[3,2,4,1]));
    assert!(ordered(&rt,&[5,6]),"ordering another team must remain intact");
    assert!(focussed(&rt.accessibility_json(),"product-live-reorder-1"));
    assert!(rt.find("product-live-order-reset").is_some());
    capture::capture_in(&mut rt,"product-reader-root","product-live-reordered.rgba","PEAKS_QA_LIVE_TABLE_DIR");
    key(&mut rt,rune::Key::Escape);
    assert!(ordered(&rt,&[1,2,3,4]));
    assert!(rt.find("product-live-order-reset").is_none());
    // Commit a move, then explicit reset offers the original sort.
    press(&mut rt,"product-live-reorder-4");key(&mut rt,rune::Key::Home);
    assert!(ordered(&rt,&[4,2,1,3]));
    press(&mut rt,"product-live-reorder-4");
    press(&mut rt,"product-live-order-reset");
    assert!(ordered(&rt,&[1,2,3,4]));
    // Native pointer payload is local; drop onto a different team is rejected.
    fn drag(rt:&mut Runtime<ReadSurface>,source:&str,target:&str){
        let (sx,sy)=rt.find(source).unwrap();let (tx,ty)=rt.find(target).unwrap();
        rt.pointer_move(sx,sy);rt.pointer_down(sx,sy);
        rt.pointer_move(sx,sy+8.);rt.step_headless(0.017);
        rt.pointer_move(tx,ty);rt.step_headless(0.017);
        rt.pointer_up(tx,ty);rt.step_headless(0.017);
    }
    drag(&mut rt,"product-live-reorder-1","product-live-player-5");
    assert!(ordered(&rt,&[1,2,3,4]));assert!(ordered(&rt,&[5,6]));
    drag(&mut rt,"product-live-reorder-1","product-live-player-4");
    assert!(ordered(&rt,&[3,2,4,1]));
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt,"product-back");fixture["isStale"]=json!(true);
    show_live(&mut rt,&peer,fixture);
    assert!(rt.find("product-live-reorder-1").is_none());
    assert!(rt.find("product-live-order-reset").is_none());
    assert!(ordered(&rt,&[1,2,3,4]));
    assert!(peer.requests.try_recv().is_err());
}

#[path = "../qa/button_contrast.rs"]
mod report_button_contrast;

#[test]
fn french_live_sort_controls_are_legible_at_1072_and_disabled_metric_is_static() {
    let (_,worker,peer)=pair();
    let mut rt=fixture_read_app(worker, Locale::Fr).headless_runtime((1072.,700.),Env::new(true,1.));
    rt.set_system_reduced_motion(true);
    rt.step_headless(0.);
    show_live(&mut rt,&peer,json!({"game":"VALORANT","phase":"live","accountId":A,"map":"Abyss",
        "teams":[{"score":2,"players":[{"self":true,"stats":{"kills":1,"roundsPlayed":2,"damage":400}}]},{"score":4,"players":[{"stats":{"kills":3}}]}]}));
    assert_hover_contrast(&mut rt,"product-live-sort-source",true);
    assert_hover_contrast(&mut rt,"product-live-sort-kills",false);
    press(&mut rt,"product-live-sort-kills");
    assert_hover_contrast(&mut rt,"product-live-sort-kills",true);
    let tree=rt.accessibility_json();
    let disabled=keyed(&tree,"product-live-sort-acs").expect("disabled metric should remain visible");
    assert!(disabled["states"].as_array().unwrap().iter().any(|v|v=="disabled"));
    assert_hover_contrast(&mut rt,"product-live-sort-acs",false);
    for key in ["product-live-sort-source","product-live-sort-kills","product-live-sort-acs","product-live-sort-adr"] {
        let (b,_)=rt.presented(key).unwrap();
        assert!(b[0]>=0. && b[1]>=0. && b[0]+b[2]<=1072. && b[1]+b[3]<=700.,"sort control {key} clipped: {b:?}");
    }
    assert!(peer.requests.try_recv().is_err());
}

fn assert_hover_contrast<S:'static>(rt:&mut Runtime<S>,key:&str,dark_ink:bool){
    // Rest/selection, hover and held press are distinct rendering states. No
    // action is activated: release is intentionally omitted for destructive or
    // export controls; cancel_pointer cancels the tentative press.
    for _ in 0..18 {rt.step_headless(0.017);}
    report_button_contrast::assert_button(rt,key,dark_ink);
    let (x,y)=rt.find(key).expect("control for hover");
    rt.pointer_move(x,y);
    for _ in 0..24 {rt.step_headless(0.017);}
    report_button_contrast::assert_button(rt,key,dark_ink);
    rt.pointer_down(x,y);
    for _ in 0..24 {rt.step_headless(0.017);}
    report_button_contrast::assert_button(rt,key,dark_ink);
    rt.cancel_pointer();
    rt.pointer_move(1.,1.);
    rt.step_headless(0.017);
}
