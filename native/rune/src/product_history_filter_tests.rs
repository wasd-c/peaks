//! Exercise history filters through the production read surface and NDJSON peer.
use super::*;
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

const GAMES: [Option<&str>; 13] = [
    Some("VALORANT"),
    Some("League of Legends"),
    Some("VALORANT"),
    Some("Teamfight Tactics"),
    Some("VALORANT"),
    Some("VALORANT"),
    Some("VALORANT"),
    Some("VALORANT"),
    Some("VALORANT"),
    Some("VALORANT"),
    Some("VALORANT"),
    Some("future-game-private-canary"),
    None,
];

fn activity_rows(games: &[Option<&str>]) -> Value {
    // Match summaries in the same canonical game/ID shape as profile_history.py.
    json!({
        "matches": games.iter().enumerate().map(|(i, game)| {
            json!({"id":format!("hist-{i}"), "game": game})
        }).collect::<Vec<_>>(),
        "ranks":[], "identities":[], "connectionDays":[], "matchBatchSize":3
    })
}

fn report_for(i: usize, game: Option<&str>) -> Value {
    json!({
        "id":format!("hist-{i}"), "game":game, "result":"Win",
        "map":format!("Map {i}"), "score":"13-8"
    })
}

fn batch(wire: Value, positions: &[usize]) -> Value {
    assert_eq!(wire["command"], "account_match");
    assert_eq!(
        wire["payload"],
        json!({
            "accountId":A, "matchIds":positions.iter().map(|i|format!("hist-{i}")).collect::<Vec<_>>()
        })
    );
    json!(
        positions
            .iter()
            .rev()
            .map(|&i| report_for(i, GAMES[i]))
            .collect::<Vec<_>>()
    )
}

fn row_text(rt: &Runtime<ReadSurface>, row: usize) -> String {
    keyed(&rt.accessibility_json(), &format!("product-report-{row}"))
        .unwrap()
        .to_string()
}

#[test]
fn game_tabs_filter_before_ipc_and_keep_selected_report_back_scope() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    assert!(rt.find("product-history-filters").is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"], json!({"accountId":A}));
        activity_rows(&GAMES)
    });
    for ids in [&[0, 1, 2][..], &[3, 4, 5][..], &[6, 7][..]] {
        assert!(rt.find("product-loading").is_some());
        // A pending window cannot be redirected by a stale key or click.
        let _ = rt.accessibility_action(
            "product-history-filter-tft",
            rune::rune_a11y::Action::Click,
            None,
        );
        rt.step_headless(0.017);
        receive(&mut rt, &worker, &peer, |wire| batch(wire, ids));
    }
    assert!(rt.find("product-history-next").is_some());
    press(&mut rt, "product-history-next");
    for ids in [&[8, 9, 10][..], &[11, 12][..]] {
        receive(&mut rt, &worker, &peer, |wire| batch(wire, ids));
    }
    let unknown = row_text(&rt, 3);
    assert!(unknown.contains("Map 11") && !unknown.contains("future-game-private-canary"));
    press(&mut rt, "product-history-filter-valorant");
    assert!(rt.find("product-report-0").is_none());
    for ids in [&[0, 2, 4][..], &[5, 6, 7][..], &[8, 9][..]] {
        receive(&mut rt, &worker, &peer, |wire| batch(wire, ids));
    }
    // Changing scope on page two restarts at page one and preserves relative order.
    assert!(row_text(&rt, 0).contains("Map 0"));
    assert!(row_text(&rt, 1).contains("Map 2"));
    assert!(row_text(&rt, 7).contains("Map 9"));
    assert!(rt.find("product-history-next").is_some());
    assert!(rt.find("product-history-back").is_none());
    assert!(rt.find("product-history-unclassified").is_some());
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("future-game-private-canary")
    );
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-history-next");
    receive(&mut rt, &worker, &peer, |wire| batch(wire, &[10]));
    assert!(row_text(&rt, 0).contains("Map 10"));
    assert!(rt.find("product-report-1").is_none());
    press(&mut rt, "product-report-0");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"hist-10"}));
        report_for(10, GAMES[10])
    });
    assert!(rt.accessibility_json().to_string().contains("Map 10"));
    assert!(rt.find("product-history-filters").is_none());
    press(&mut rt, "product-back");
    assert!(row_text(&rt, 0).contains("Map 10"));
    assert!(focussed(&rt.accessibility_json(), "product-report-0"));
    press(&mut rt, "product-history-filter-league");
    receive(&mut rt, &worker, &peer, |wire| batch(wire, &[1]));
    assert!(row_text(&rt, 0).contains("League of Legends"));
    assert!(rt.find("product-history-next").is_none());
    assert!(rt.find("product-history-back").is_none());
    let late = {
        press(&mut rt, "product-history-filter-tft");
        response(&mut rt, &worker, &peer, |wire| batch(wire, &[3]))
    };
    rt.update(|s, _| s.set_private(true));
    finish(&mut rt, late, false);
    assert!(rt.find("product-private").is_some());
    assert!(rt.find("product-history-filters").is_none());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn legacy_rows_without_game_stay_reachable_in_all_and_empty_scope_never_reads() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| {
        json!({
            "matches":[{"id":"hist-0"}, {"id":"legacy/invalid","game":"VALORANT"}],
            "connectionDays":[], "ranks":[], "identities":[]
        })
    });
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"hist-0"}));
        report_for(0, Some("VALORANT"))
    });
    assert!(row_text(&rt, 0).contains("Map 0"));
    press(&mut rt, "product-history-filter-valorant");
    assert!(rt.find("product-history-empty").is_some());
    assert!(rt.find("product-history-unclassified").is_some());
    assert!(rt.state.take_job().is_none() && peer.requests.try_recv().is_err());
    press(&mut rt, "product-history-filter-all");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"hist-0"}));
        report_for(0, Some("VALORANT"))
    });
    assert!(row_text(&rt, 0).contains("Map 0"));
    assert!(rt.find("product-history-unclassified").is_none());
    press(&mut rt, "product-back");
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| {
        json!({
            "matches":[], "connectionDays":[], "ranks":[], "identities":[]
        })
    });
    assert!(rt.find("product-history-filter-all").is_some());
    assert!(rt.find("product-history-unclassified").is_none());
    assert!(rt.find("product-history-empty").is_some());
}

#[test]
fn mismatching_game_on_archive_or_full_report_is_not_rendered_under_filter() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| {
        activity_rows(&[Some("VALORANT"), Some("VALORANT")])
    });
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchIds":["hist-0","hist-1"]})
        );
        json!([
            report_for(0, Some("VALORANT")),
            report_for(1, Some("VALORANT"))
        ])
    });
    press(&mut rt, "product-history-filter-valorant");
    receive(&mut rt, &worker, &peer, |_| {
        json!([
            report_for(0, Some("VALORANT")),
            report_for(1, Some("League of Legends"))
        ])
    });
    assert!(rt.find("product-history-error").is_some());
    assert!(rt.find("product-report-0").is_none());
    assert!(!rt.accessibility_action("product-report-0", rune::rune_a11y::Action::Click, None));
    assert!(rt.state.take_job().is_none() && peer.requests.try_recv().is_err());
    press(&mut rt, "product-history-filter-all");
    receive(&mut rt, &worker, &peer, |_| {
        json!([
            report_for(0, Some("VALORANT")),
            report_for(1, Some("VALORANT"))
        ])
    });
    press(&mut rt, "product-history-filter-valorant");
    receive(&mut rt, &worker, &peer, |_| {
        json!([
            report_for(0, Some("VALORANT")),
            report_for(1, Some("VALORANT"))
        ])
    });
    press(&mut rt, "product-report-0");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"hist-0"}));
        report_for(0, Some("League of Legends"))
    });
    assert!(rt.find("product-report-missing").is_some());
    assert!(rt.find("product-report-detail").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Map 0"));
    press(&mut rt, "product-back");
    assert!(row_text(&rt, 0).contains("Map 0"));
    assert!(peer.requests.try_recv().is_err());
}

// Current Python repository row shape, rather than a made-up new wire route.
fn database_activity() -> Value {
    json!({
        "matches":[
            {"id":"db-0","game":"VALORANT","result":"win","mode":"Competitive","map":"Abyss",
             "playedAtTimestamp":1_765_000_000_123.5,"durationSeconds":0,"delta":"21",
             "score":"not-authoritative-summary","teams":[{"players":[{"name":"never-render-row-player"}]}]},
            {"id":"db-1","game":"League of Legends","result":"loss","mode":"Ranked Solo/Duo","map":"Summoner's Rift",
             "playedAtTimestamp":1_765_000_000_100.0,"durationSeconds":1024,"delta":"-17"},
            {"id":"db-2","game":"Teamfight Tactics","result":"top_4","mode":null,"map":null,
             "playedAtTimestamp":1_765_000_000_000.0,"durationSeconds":null,"delta":"0"},
        ],
        "connectionDays":["2026-01-01"],"identities":[{"riotId":"not-rendered-in-activity"}],
        "ranks":[],"matchBatchSize":40,"totalStoredMatches":3
    })
}

fn database_detail(id: &str) -> Value {
    match id {
        "db-0" => {
            json!({"id":id,"game":"VALORANT","result":"Win","map":"Abyss","score":"13-8","delta":"+21 RR"})
        }
        "db-1" => {
            json!({"id":id,"game":"League of Legends","result":"Defeat","map":"Summoner's Rift","score":"7-14","delta":"-17 LP"})
        }
        "db-2" => {
            json!({"id":id,"game":"Teamfight Tactics","result":"Top 4","score":4,"delta":"+0 LP"})
        }
        _ => panic!("invalid fixture position"),
    }
}

#[test]
fn repository_history_appears_before_details_without_losing_authoritative_scores() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"], json!({"accountId":A}));
        database_activity()
    });
    let text = rt.accessibility_json().to_string();
    for label in [
        "Abyss",
        "+21 RR",
        "-17 LP",
        "Top 4",
        "+0 LP",
        "Recorded matches: 3",
    ] {
        assert!(text.contains(label), "missing {label}");
    }
    for forbidden in [
        "not-authoritative-summary",
        "never-render-row-player",
        "not-rendered-in-activity",
        "db-0",
        "13-8",
    ] {
        assert!(!text.contains(forbidden), "unexpected {forbidden}");
    }
    assert!(rt.find("product-history-preview-0").is_some());
    assert!(rt.find("product-report-0").is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchIds":["db-0","db-1","db-2"]})
        );
        json!([
            database_detail("db-2"),
            database_detail("db-0"),
            database_detail("db-1")
        ])
    });
    assert!(rt.find("product-history-preview-0").is_none());
    assert!(row_text(&rt, 0).contains("13-8"));
    assert!(row_text(&rt, 1).contains("7-14"));
    assert!(row_text(&rt, 2).contains("Top 4"));
}

#[test]
fn incomplete_hydration_retains_only_receipted_summary_and_explicit_report_action() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| database_activity());
    receive(&mut rt, &worker, &peer, |_| {
        json!([database_detail("db-0")])
    });
    assert!(rt.find("product-history-summary-only").is_some());
    assert!(row_text(&rt, 0).contains("Abyss"));
    assert!(!row_text(&rt, 0).contains("13-8"));
    assert!(row_text(&rt, 2).contains("Top 4"));
    assert!(rt.state.take_job().is_none() && peer.requests.try_recv().is_err());
    press(&mut rt, "product-report-2");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"db-2"}));
        database_detail("db-2")
    });
    assert!(rt.find("product-report-summary").is_some());
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), "product-report-2"));
    press(&mut rt, "product-report-2");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"db-2"}));
        json!({"id":"db-2","game":"VALORANT","map":"WrongGameCanary","result":"Win"})
    });
    assert!(rt.find("product-report-missing").is_some());
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("WrongGameCanary")
    );
    press(&mut rt, "product-back");
    press(&mut rt, "product-history-filter-league");
    let late = response(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchIds":["db-1"]}));
        json!([database_detail("db-1")])
    });
    rt.update(|s, _| s.set_private(true));
    finish(&mut rt, late, false);
    assert!(rt.find("product-history-summary-count").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Summoner"));
    assert!(rt.state.take_job().is_none());
}

#[test]
fn unsafe_optional_summary_field_falls_back_to_established_full_report_read() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| {
        let mut row = database_activity();
        row["matches"][0]["map"] = json!("https://example.test/hidden-label");
        row
    });
    assert!(rt.find("product-history-preview-0").is_none());
    assert!(!rt.accessibility_json().to_string().contains("hidden-label"));
    receive(&mut rt, &worker, &peer, |_| {
        json!([
            database_detail("db-0"),
            database_detail("db-1"),
            database_detail("db-2")
        ])
    });
    assert!(row_text(&rt, 0).contains("Abyss"));
    assert!(row_text(&rt, 0).contains("13-8"));
}

#[test]
fn product_history_layout_shows_compact_game_rows_with_stable_action_and_duration() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| database_activity());
    let partial = rt.accessibility_json();
    let p = keyed(&partial, "product-history-preview-1").unwrap();
    assert_eq!(p["role"], "group");
    assert_eq!(p["bounds"][3], 64.);
    receive(&mut rt, &worker, &peer, |_| {
        let mut league = database_detail("db-1");
        league["mode"] = json!("Ranked Solo/Duo");
        league["playedAtTimestamp"] = json!(1_765_000_000_000u64);
        league["durationSeconds"] = json!(1024);
        let mut tft = database_detail("db-2");
        tft["mode"] = json!("Ranked");
        json!([database_detail("db-0"), league, tft])
    });
    let tree = rt.accessibility_json();
    let row = keyed(&tree, "product-report-1").unwrap();
    assert_eq!(row["role"], "button");
    assert_eq!(row["bounds"][3], 64.);
    let text = row.to_string();
    for field in ["League of Legends", "Défaite", "-17 LP", "17:04", "UTC"] {
        assert!(text.contains(field), "{field}: {text}");
    }
    assert!(
        keyed(&tree, "product-report-2")
            .unwrap()
            .to_string()
            .contains("Top 4")
    );
    capture::capture_in(
        &mut rt,
        "product-history",
        "product-history.rgba",
        "PEAKS_QA_HISTORY_VISUAL_DIR",
    );
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-report-1");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"db-1"}));
        database_detail("db-1")
    });
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), "product-report-1"));
}

#[test]
fn actual_owned_game_tabs_share_existing_filter_scope_without_inventing_analytics() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        state(
            false,
            vec![json!({"id":A,"owned":true,
        "riotId":"Propre#CANARY","ranks":[{"game":"VALORANT","tier":"ascendant","division":"II","rating":74},
        {"game":"League of Legends","tier":"diamond","division":"IV","rating":0}],
        "accountIcon":{"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517"}})],
            Some(A),
            false,
        )
    });
    press(&mut rt, "product-account-0");
    assert!(rt.find("product-history-filters").is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A}));
        database_activity()
    });
    let tabs = keyed(&rt.accessibility_json(), "product-history-filters")
        .unwrap()
        .to_string();
    for key in [
        "product-history-filter-all",
        "product-history-filter-valorant",
        "product-history-filter-league",
        "product-history-filter-tft",
    ] {
        assert_eq!(tabs.matches(key).count(), 1);
    }
    let before = rt.accessibility_json();
    assert!(
        keyed(&before, "product-history-summary-count")
            .unwrap()
            .to_string()
            .contains(": 3")
    );
    // While hydration owns the mailbox, no second game filter request starts.
    let _ = rt.accessibility_action(
        "product-history-filter-tft",
        rune::rune_a11y::Action::Click,
        None,
    );
    rt.step_headless(0.017);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchIds":["db-0","db-1","db-2"]})
        );
        json!([
            database_detail("db-0"),
            database_detail("db-1"),
            database_detail("db-2")
        ])
    });
    let filter = |rt: &Runtime<ReadSurface>, key: &str| {
        let t = rt.accessibility_json();
        assert_eq!(keyed(&t, key).unwrap()["role"], "radio-button");
        assert!(
            keyed(&t, key).unwrap()["states"]
                .as_array()
                .is_some_and(|states| states.iter().any(|state| state.as_str() == Some("checked")))
        );
    };
    filter(&rt, "product-history-filter-all");
    press(&mut rt, "product-history-filter-valorant");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchIds":["db-0"]}));
        json!([database_detail("db-0")])
    });
    filter(&rt, "product-history-filter-valorant");
    let tree = rt.accessibility_json();
    let ranks = keyed(&tree, "product-owned-profile-ranks")
        .unwrap()
        .to_string();
    assert!(ranks.contains("Ascendant 2") && ranks.contains("74 RR") && !ranks.contains("Diamant"));
    assert!(
        keyed(&tree, "product-history-heading")
            .unwrap()
            .to_string()
            .contains("VALORANT")
    );
    assert!(
        keyed(&tree, "product-history-summary-count")
            .unwrap()
            .to_string()
            .contains(": 1")
    );
    assert!(
        keyed(&tree, "product-owned-profile-activity")
            .unwrap()
            .to_string()
            .contains("Parties enregistr\u{e9}es: 3")
    );
    assert!(rt.find("product-owned-profile-activity-scope").is_some());
    assert!(row_text(&rt, 0).contains("Abyss") && rt.find("product-report-1").is_none());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "owned-filtered-valorant.rgba",
        "PEAKS_QA_OWNED_GAME_DIR",
    );
    press(&mut rt, "product-history-filter-league");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchIds":["db-1"]}));
        json!([database_detail("db-1")])
    });
    filter(&rt, "product-history-filter-league");
    let tree = rt.accessibility_json();
    let ranks = keyed(&tree, "product-owned-profile-ranks")
        .unwrap()
        .to_string();
    assert!(ranks.contains("Diamant IV") && ranks.contains("0 LP") && !ranks.contains("Ascendant"));
    assert!(row_text(&rt, 0).contains("League of Legends"));
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "owned-filtered-league.rgba",
        "PEAKS_QA_OWNED_GAME_DIR",
    );
    press(&mut rt, "product-history-filter-tft");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchIds":["db-2"]}));
        json!([database_detail("db-2")])
    });
    filter(&rt, "product-history-filter-tft");
    let tree = rt.accessibility_json();
    let ranks = keyed(&tree, "product-owned-profile-ranks")
        .unwrap()
        .to_string();
    assert!(
        ranks.contains("Teamfight Tactics")
            && ranks.contains("Aucun classement disponible")
            && !ranks.contains("0 LP")
    );
    assert!(row_text(&rt, 0).contains("Top 4"));
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "owned-filtered-tft.rgba",
        "PEAKS_QA_OWNED_GAME_DIR",
    );
    // Back from a real single-match report preserves the filtered route.
    press(&mut rt, "product-report-0");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"accountId":A,"matchId":"db-2"}));
        database_detail("db-2")
    });
    press(&mut rt, "product-back");
    filter(&rt, "product-history-filter-tft");
    assert!(focussed(&rt.accessibility_json(), "product-report-0"));
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(
        rt.find("product-history-filters").is_none() && rt.find("product-owned-profile").is_none()
    );
    assert!(rt.state.take_job().is_none() && peer.requests.try_recv().is_err());
}
