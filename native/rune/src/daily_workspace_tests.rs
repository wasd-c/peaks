use super::*;

#[test]
fn daily_actions_and_progress_follow_the_current_language() {
    for (locale, progress, paste, game, capture_name) in [
        (
            Locale::En,
            "Stats refreshed",
            "Paste image from clipboard",
            "Launch a game on sign-in",
            "en",
        ),
        (
            Locale::Fr,
            "Statistiques actualisées",
            "Coller l’image du presse-papiers",
            "Lancement du jeu à la connexion",
            "fr",
        ),
        (
            Locale::Ko,
            "통계를 새로고침했습니다",
            "클립보드에서 이미지 붙여넣기",
            "로그인 시 게임 실행",
            "ko",
        ),
    ] {
        let (mut rt, worker, peer) = workspace(locale);
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| {
            let mut value = snapshot("ask", "League of Legends", None);
            value["devStatus"] = json!("updated");
            value
        });
        assert!(rt.accessibility_json().to_string().contains(progress));
        press(&mut rt, "daily-actions-0");
        capture(&mut rt, &format!("actions-{capture_name}"));
        press(&mut rt, "daily-qr");
        assert!(rt.accessibility_json().to_string().contains(paste));
        capture(&mut rt, &format!("qr-{capture_name}"));
        press(&mut rt, "daily-qr-cancel");
        press(&mut rt, "product-settings");
        press(&mut rt, "product-settings-games");
        assert!(rt.accessibility_json().to_string().contains(game));
        capture(&mut rt, &format!("games-{capture_name}"));
        assert!(peer.requests.try_recv().is_err());
    }
}

#[test]
fn daily_updates_use_the_rune_version_and_only_a_pinned_release_link() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    let state = |status: &str, version: &str| {
        let mut v = snapshot("off", "Teamfight Tactics", None);
        v["desktop"]["updateStatus"] = json!(status);
        v["desktop"]["updateVersion"] = json!(version);
        v
    };
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| state("idle", ""));
    press(&mut rt, "product-settings");
    press(&mut rt, "product-release-notes");
    let copy = rt.accessibility_json().to_string();
    assert!(copy.contains(crate::native_release_notes::daily_version()));
    assert!(!copy.contains("Archive Electron"));
    capture(&mut rt, "rune-notes");
    press(&mut rt, "product-release-notes-close");
    press(&mut rt, "product-settings-updates");
    press(&mut rt, "rune-check-updates");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"checkRuneUpdates": true}));
        state("checking", "")
    });
    rt.state.poll_dev();
    receive(&mut rt, &worker, &peer, |_| state("available", "1.2.3"));
    assert!(rt.take_url_requests().is_empty());
    press(&mut rt, "rune-release-link");
    assert_eq!(
        rt.take_url_requests(),
        ["https://github.com/wasd-c/peaks/releases/tag/v1.2.3"]
    );
    press(&mut rt, "rune-check-updates");
    receive(&mut rt, &worker, &peer, |_| {
        state("available", "1.2.3/../../other")
    });
    assert!(rt.find("rune-release-link").is_none());
    assert!(!rt.accessibility_json().to_string().contains("../other"));
}

#[test]
fn quick_switch_opens_the_selected_profile_and_respects_the_privacy_boundary() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut v = snapshot("off", "Teamfight Tactics", None);
        let mut second = owned(B);
        second["riotId"] = json!("Nova#EUW");
        second["nickname"] = json!("Alt");
        v["accounts"].as_array_mut().unwrap().push(second);
        v
    });
    press(&mut rt, "product-live-entry");
    press(&mut rt, "product-command-trigger");
    assert!(rt.find("product-command-add").is_some());
    assert!(rt.find("product-command-lock").is_some());
    capture(&mut rt, "quick-switch");
    rt.key(rune::KeyEvent::from(rune::Key::Text("noVA#".into())));
    rt.step_headless(0.017);
    assert!(rt.find("product-command-account-0").is_none());
    assert!(rt.find("product-command-account-1").is_some());
    assert!(rt.find("product-command-lock").is_none());
    rt.key(rune::KeyEvent::from(rune::Key::Down));
    rt.step_headless(0.017);
    assert!(focussed(
        &rt.accessibility_json(),
        "product-command-account-1"
    ));
    rt.key(rune::KeyEvent::from(rune::Key::Enter));
    rt.step_headless(0.017);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"]["accountId"], B);
        archive_fixture(0)
    });
    assert!(rt.find("product-owned-profile").is_some());
    press(&mut rt, "product-command-trigger");
    press(&mut rt, "product-command-lock");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "lock");
        state(true, vec![], None, false)
    });
    assert!(!rt.accessibility_json().to_string().contains("Nova"));
    assert!(rt.find("product-command-dialog").is_none());
}

#[test]
fn profile_refresh_preserves_the_owner_and_game_and_replaces_the_old_rows() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    let roster = |status: &str| {
        let mut v = snapshot("off", "VALORANT", None);
        v["accounts"].as_array_mut().unwrap().push(owned(B));
        v["devStatus"] = json!(status);
        v
    };
    let index = |num| {
        let mut value = archive_fixture(1);
        value["matches"][0] = json!({"id":format!("reader-archive-{num}"),"game":"VALORANT"});
        value
    };
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| roster(""));
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| index(0));
    receive(&mut rt, &worker, &peer, |wire| batch_response(wire, &[0]));
    press(&mut rt, "product-history-filter-valorant");
    receive(&mut rt, &worker, &peer, |wire| batch_response(wire, &[0]));
    press(&mut rt, "profile-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "refresh");
        assert_eq!(wire["payload"], json!({"accountId": A}));
        roster("busy")
    });
    assert!(rt.find("product-owned-profile").is_some());
    rt.state.poll_dev();
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "activity");
        roster("updated")
    });
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"], json!({"accountId": A}));
        index(1)
    });
    receive(&mut rt, &worker, &peer, |wire| batch_response(wire, &[1]));
    assert!(rt.find("dev-game-stats").is_some());
    capture(&mut rt, "refreshed-profile");
    press(&mut rt, "product-report-0");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"reader-archive-1"})
        );
        archived("reader-archive-1")
    });
    press(&mut rt, "product-back");
    press(&mut rt, "profile-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut changed = roster("updated");
        changed["accounts"].as_array_mut().unwrap().reverse();
        changed
    });
    assert!(rt.find("product-owned-profile").is_none());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn recap_close_pointer_returns_to_current_match_across_games() {
    // Optional anonymized JSON lines are piped directly into this test.
    // No files, player identity, login or account data are needed by the UI.
    let mut cases = std::collections::BTreeMap::new();
    let mut measured = 0usize;
    let mut accept = |value: Value| {
        let game = match value["game"].as_str() {
            Some("VALORANT") if value["freeForAll"] == true => "ffa",
            Some("VALORANT") => "valorant",
            Some("League of Legends") => "league",
            Some("Teamfight Tactics") => "tft",
            _ => panic!("unsupported fixture"),
        };
        let mut reply = snapshot("off", "VALORANT", None);
        reply["dailyReview"] = value;
        let projected = crate::product_bridge::dev::Desktop::project(&reply);
        assert!(
            projected.review.is_some(),
            "Dropped eligible {game} recap at position {measured}"
        );
        cases.entry(game).or_insert(reply);
        measured += 1;
    };
    if std::env::var("PEAKS_QA_DAILY_REVIEW_STDIN").as_deref() == Ok("1") {
        for line in std::io::stdin().lines() {
            let line = line.unwrap();
            if line.trim().is_empty() {
                continue;
            }
            assert!(line.len() < 4 * 1024 * 1024);
            accept(serde_json::from_str(&line).expect("anonymized fixture"));
        }
    } else {
        for game in ["VALORANT", "League of Legends", "Teamfight Tactics"] {
            let mut value = archived("reader-archive-0");
            value["game"] = json!(game);
            if game == "Teamfight Tactics" {
                value["teams"][0]["players"][0]["stats"]["placement"] = json!(2);
            }
            accept(value);
        }
    }
    assert!(measured > 0);
    eprintln!(
        "Verified {measured} eligible results across {} recap layouts",
        cases.len()
    );
    for (game, reply) in cases {
        let (mut rt, worker, peer) = workspace(Locale::Fr);
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| {
            snapshot("off", "VALORANT", None)
        });
        press(&mut rt, "product-live-entry");
        let now = std::time::Instant::now();
        rt.state.poll_dev_at(now);
        receive(&mut rt, &worker, &peer, |_| reply);
        let (x, y) = rt
            .find("product-recap-close")
            .expect("visible close control");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.step_headless(0.017);
        assert!(rt.find("product-recap-overlay").is_none(), "close {game}");
        assert!(
            rt.find("product-recap-open").is_none(),
            "report after close {game}"
        );
        assert!(rt.find("product-live").is_some());
        rt.state.poll_dev_at(now + Duration::from_secs(8));
        receive(&mut rt, &worker, &peer, |_| {
            snapshot("off", "VALORANT", None)
        });
        assert!(rt.find("product-recap-overlay").is_none());
        assert!(rt.find("product-recap-open").is_none());
    }
}

#[test]
fn automatic_recap_dismissal_never_opens_the_report() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    press(&mut rt, "product-refresh");
    let state = || snapshot("favorite", "VALORANT", None);
    receive(&mut rt, &worker, &peer, |_| state());
    press(&mut rt, "product-live-entry");
    let mut now = std::time::Instant::now();
    for (i, action) in ["product-recap-close", "escape", "product-recap-full-report"]
        .into_iter()
        .enumerate()
    {
        now += Duration::from_secs(8);
        rt.state.poll_dev_at(now);
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "activity");
            let mut value = state();
            value["dailyReview"] = archived(&format!("reader-archive-{i}"));
            value["dailyReview"]["durationSeconds"] = json!(2052);
            let owner = &mut value["dailyReview"]["teams"][0]["players"][0];
            owner["agent"] = json!("Omen");
            owner["dailyName"] = json!("Aspen#EUW");
            owner["rankTier"] = json!(21);
            owner["stats"]["damage"] = json!(4977);
            owner["stats"]["headshots"] = json!(31);
            owner["stats"]["bodyshots"] = json!(64);
            owner["stats"]["legshots"] = json!(5);
            value
        });
        assert!(rt.find("product-recap-overlay").is_some());
        assert!(rt.find("product-live").is_some());
        assert!(rt.find("product-recap-open").is_none());
        assert!(!rt.state.poll_dev_at(now + Duration::from_secs(7)));
        if i == 0 {
            capture(&mut rt, "post-match");
        }
        if action == "escape" {
            rt.key(rune::KeyEvent::from(rune::Key::Escape));
            rt.step_headless(0.017);
        } else {
            press(&mut rt, action);
        }
        assert!(rt.find("product-recap-overlay").is_none(), "{action}");
        if action == "product-recap-full-report" {
            assert!(rt.find("product-recap-open").is_some());
            press(&mut rt, "workspace-launch-mode");
            receive(&mut rt, &worker, &peer, |wire| {
                assert_eq!(wire["command"], "settings");
                state()
            });
            assert!(rt.find("product-recap-open").is_some());
            assert!(rt.find("product-recap-overlay").is_none());
            press(&mut rt, "product-recap-open");
            press(&mut rt, "product-recap-close");
            assert!(rt.find("product-recap-open").is_some());
            press(&mut rt, "product-back");
        }
        assert!(rt.find("product-recap-open").is_none(), "{action}");
        assert!(rt.find("product-live").is_some(), "{action}");
        if i == 0 {
            capture(&mut rt, "after-close");
        }
        now += Duration::from_secs(8);
        rt.state.poll_dev_at(now);
        receive(&mut rt, &worker, &peer, |_| state());
        assert!(rt.find("product-recap-overlay").is_none());
        assert!(rt.find("product-live").is_some());
    }
}

fn workspace(locale: Locale) -> (Runtime<ReadSurface>, ProductWorker, Peer) {
    let gate = ProductGate::fixture_unlock(WAIT);
    gate.0.lock().unwrap().lock_preview_permit = true;
    gate.0.lock().unwrap().search_permit = Some(WAIT);
    let (gate, worker, peer) = pair_with_host(gate);
    let mut rt = new_runtime(ProductGate::default(), locale);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), locale);
    rt.step_headless(0.);
    (rt, worker, peer)
}

fn snapshot(mode: &str, favorite: &str, personal: Option<&str>) -> Value {
    let mut row = owned(A);
    row["riotId"] = json!("Aspen#EUW");
    row["favoriteGame"] = json!(personal);
    let mut v = state(false, vec![row], Some(A), false);
    v["desktop"] = json!({});
    v["gameDetected"] = json!(false);
    v["riotClient"] = json!({"detected":true, "sessionState":"active"});
    v["settings"]["gameLaunchMode"] = json!(mode);
    v["settings"]["favoriteGame"] = json!(favorite);
    v
}

fn board(generation: u64, phase: &str) -> Value {
    let mut v = snapshot("favorite", "VALORANT", None);
    v["gameDetected"] = json!(true);
    v["liveRosterGeneration"] = json!(generation);
    let names = [
        "Aspen", "Lyra", "Cedar", "Mango", "Dahlia", "Juniper", "Birch", "Hazel", "Orchid",
        "Linden",
    ];
    let agents = [
        "Jett", "Omen", "Neon", "Sova", "Sage", "Viper", "Reyna", "Cypher", "Raze", "Breach",
    ];
    let teams: Vec<_> = (0..if phase == "live" { 2 } else { 1 })
        .map(|i| {
            let players: Vec<_> = (i*5..i*5+5).map(|p|json!({
            "self": p == 0, "hidden": p == 6, "dailyName": format!("{}#EUW", names[p]),
                "partyId": if p < 2 { Some("party-1") } else if p == 6 || p == 7 { Some("party-2") } else { None },
            "accountLevel": 315, "currentRankTier": 15+p, "peakRankTier": 17+p,
            "agent": agents[p], "ready": true,
            "stats": {"kills": p+8,"deaths":4,"assists":2,"combatScore":3000,"roundsPlayed":12,
                "damage":1800,"headshots":20,"bodyshots":70,"legshots":10},
            "overallStats":{"matchesPlayed":10,"kills":150,"deaths":120,
                "assists":40,"combatScore":47000,"damage":29000,"roundsPlayed":200,
                "headshots":20,"bodyshots":70,"legshots":10}
        })).collect();
            json!({"score": 8-i*4, "players":players})
        })
        .collect();
    v["currentMatch"] = json!({"accountId":A,"game":"VALORANT","phase":phase,"mode":"Competitive",
        "partySize":5,"partyMax":5,"map":"Ascent","elapsed":"12:17","teams":teams});
    v
}

#[test]
fn returning_to_live_skips_an_expired_snapshot_and_fetches_a_fresh_one() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut old = board(1, "live");
        old["liveFreshForMs"] = json!(0);
        old["dailyOpenLive"] = json!(true);
        old
    });
    assert!(rt.find("product-live").is_none());
    press(&mut rt, "product-live-entry");
    assert!(rt.find("product-live-empty").is_some());
    assert!(rt.find("product-live-board").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Cedar#EUW"));
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "activity");
        let mut next = board(2, "live");
        next["currentMatch"]["teams"][0]["players"][2]["dailyName"] = json!("Nova#EUW");
        next
    });
    assert!(rt.find("product-live-board").is_some());
    let view = rt.accessibility_json().to_string();
    assert!(view.contains("Nova#EUW") && !view.contains("Cedar#EUW"));
}

#[test]
fn live_profiles_follow_the_roster_and_only_an_explicit_action_can_search() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| board(1, "live"));
    press(&mut rt, "product-live-entry");
    assert!(rt.find("live-player-profile-7").is_none());
    assert!(rt.find("workspace-live-indicator").is_some());
    press(&mut rt, "live-player-profile-2");
    assert!(rt.find("live-profile").is_some());
    assert!(rt.state.take_job().is_none());
    capture(&mut rt, "live-profile");
    rt.key(rune::KeyEvent::from(rune::Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find("live-profile").is_none());
    assert!(rt.find("product-live-board").is_some());
    press(&mut rt, "live-player-profile-2");
    let mut now = std::time::Instant::now();
    let mut update = |rt: &mut Runtime<ReadSurface>, data: Value| {
        now += Duration::from_secs(3);
        rt.state.poll_dev_at(now);
        receive(rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "activity");
            data
        });
    };
    update(&mut rt, board(1, "live"));
    assert!(rt.find("live-profile").is_some());
    let mut another = board(2, "live");
    another["currentMatch"]["teams"][0]["players"][1]["dailyName"] = json!("Another#EUW");
    update(&mut rt, another);
    assert!(rt.find("live-profile").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Lyra"));
    press(&mut rt, "live-player-profile-2");
    let mut stale = board(2, "live");
    stale["currentMatch"]["isStale"] = json!(true);
    update(&mut rt, stale);
    assert!(rt.find("live-profile").is_none());
    assert!(rt.find("live-player-profile-2").is_none());
    assert!(rt.find("workspace-live-indicator").is_none());
    update(&mut rt, board(3, "lobby"));
    assert!(rt.find("workspace-live-indicator").is_none());
    assert!(rt.find("live-profile").is_none());
    press(&mut rt, "live-player-profile-2");
    press(&mut rt, "live-profile-visit");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "search");
        assert_eq!(wire["payload"], json!({"query":"Lyra#EUW"}));
        json!([])
    });
    assert!(rt.find("live-profile").is_none());
    assert!(rt.find("product-search-input").is_some());
}

#[test]
fn live_self_profile_opens_the_owned_history_without_a_player_lookup() {
    let (mut rt, worker, peer) = workspace(Locale::En);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| board(1, "live"));
    press(&mut rt, "product-live-entry");
    press(&mut rt, "live-player-profile-1");
    press(&mut rt, "live-profile-visit");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"]["accountId"], A);
        archive_fixture(0)
    });
    assert!(rt.find("product-owned-profile").is_some());
}

#[test]
fn live_updates_keep_same_roster_controls_and_forget_old_match_and_owner() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| board(1, "lobby"));
    press(&mut rt, "product-live-entry");
    let mut now = std::time::Instant::now();
    let mut update = |rt: &mut Runtime<ReadSurface>, data: Value| {
        now += Duration::from_secs(3);
        rt.state.poll_dev_at(now);
        receive(rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "activity");
            data
        });
    };
    assert!(rt.find("daily-lobby").is_some());
    capture(&mut rt, "live-party");
    update(&mut rt, board(2, "pregame"));
    assert!(rt.find("daily-lobby").is_some());
    update(&mut rt, board(3, "live"));
    assert!(rt.find("product-live-board").is_some());
    let text = rt.accessibility_json().to_string();
    assert!(text.contains("Cedar#EUW") && !text.contains("Birch#EUW"));
    capture(&mut rt, "live-score");
    let (own, _) = rt.presented("product-live-team-0").unwrap();
    let (other, _) = rt.presented("product-live-team-1").unwrap();
    assert!(other[0] > own[0] + own[2] && (own[1] - other[1]).abs() < 1.);
    assert!(rt.find("live-party-1").is_some());
    assert!(rt.find("live-party-2").is_some());
    assert!(rt.find("live-party-7").is_none());
    assert!(rt.find("live-party-8").is_none());
    press(&mut rt, "live-recent-stats");
    let tree = rt.accessibility_json();
    assert!(
        keyed(&tree, "product-live-player-1")
            .unwrap()
            .to_string()
            .contains("15/12/4")
    );
    press(&mut rt, "live-current-stats");
    let tree = rt.accessibility_json();
    assert!(
        keyed(&tree, "product-live-player-1")
            .unwrap()
            .to_string()
            .contains("8/4/2")
    );
    press(&mut rt, "product-live-sort-kills");
    press(&mut rt, "product-live-expand-1");
    assert!(rt.find("product-live-detail-1").is_some());
    assert!(rt.find("live-recent-detail-1").is_some());
    capture(&mut rt, "live-details");
    let mut next = board(3, "live");
    next["currentMatch"]["teams"][0]["score"] = json!(9);
    update(&mut rt, next);
    assert!(rt.find("product-live-detail-1").is_some());
    let mut another = board(4, "live");
    another["currentMatch"]["teams"][0]["players"][2]["dailyName"] = json!("Raven#NA");
    update(&mut rt, another);
    assert!(rt.find("product-live-detail-1").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Cedar#EUW"));
    let mut recent = board(4, "live");
    for team in recent["currentMatch"]["teams"].as_array_mut().unwrap() {
        for p in team["players"].as_array_mut().unwrap() {
            p.as_object_mut().unwrap().remove("stats");
        }
    }
    update(&mut rt, recent);
    assert!(rt.find("live-recent-averages").is_some());
    assert!(rt.find("live-current-stats").is_none());
    let tree = rt.accessibility_json();
    assert!(
        keyed(&tree, "product-live-player-1")
            .unwrap()
            .to_string()
            .contains("15/12/4")
    );
    assert!(
        !keyed(&tree, "product-live-player-7")
            .unwrap()
            .to_string()
            .contains("15/12/4")
    );
    press(&mut rt, "product-live-expand-1");
    assert!(rt.find("live-recent-detail-1").is_some());
    assert!(rt.find("product-live-detail-1").is_none());
    capture(&mut rt, "live-averages");
    let mut waiting = board(5, "live");
    waiting["currentMatch"]["teams"] = json!([]);
    update(&mut rt, waiting.clone());
    assert!(rt.find("product-live-waiting").is_some());
    assert!(rt.find("product-live-board").is_none());
    capture(&mut rt, "live-waiting");
    waiting["currentMatch"]["completed"] = json!(true);
    update(&mut rt, waiting);
    assert!(rt.find("product-live-empty").is_some());
    let mut foreign = board(6, "live");
    foreign["currentMatch"]["accountId"] = json!(B);
    update(&mut rt, foreign);
    assert!(rt.find("product-live-board").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Cedar#EUW"));
    update(&mut rt, board(7, "live"));
    press(&mut rt, "live-streamer");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"streamerMode":true}));
        let mut v = board(8, "live");
        v["dailyAliases"] = json!(true);
        v["settings"]["streamerMode"] = json!(true);
        v["followed"] = json!([]);
        v["searchHistory"] = json!([]);
        v["accounts"][0].as_object_mut().unwrap().remove("riotId");
        v["accounts"][0]
            .as_object_mut()
            .unwrap()
            .remove("accountIcon");
        v["accounts"][0]["nickname"] = json!("Joueur 1");
        for team in v["currentMatch"]["teams"].as_array_mut().unwrap() {
            for p in team["players"].as_array_mut().unwrap() {
                p.as_object_mut().unwrap().remove("dailyName");
            }
        }
        v
    });
    assert!(rt.find("product-live-board").is_some());
    assert!(!rt.accessibility_json().to_string().contains("Cedar#EUW"));
    capture(&mut rt, "live-private");
    press(&mut rt, "product-command-trigger");
    assert!(rt.find("product-command-add").is_none());
    assert!(rt.find("product-command-search").is_none());
    assert!(rt.find("product-command-watchlist").is_none());
    assert!(rt.find("product-command-account-0").is_some());
    assert!(!rt.accessibility_json().to_string().contains("Aspen"));
    press(&mut rt, "product-command-close");
    let mut idle = snapshot("off", "VALORANT", None);
    idle["activeAccountId"] = Value::Null;
    idle["riotClient"]["sessionState"] = json!("signed_out");
    update(&mut rt, idle);
    assert!(rt.find("product-live-empty").is_some());
}

#[test]
fn live_supports_multi_squad_ffa_and_partial_double_up() {
    let (mut rt, worker, peer) = workspace(Locale::En);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        snapshot("off", "VALORANT", None)
    });
    press(&mut rt, "product-live-entry");
    let mut now = std::time::Instant::now();
    for (generation, team_count, size) in [(1, 8, 2), (2, 1, 16), (3, 4, 2)] {
        let tft = generation == 3;
        let teams: Vec<_> = (0..team_count)
            .map(|i| {
                let players: Vec<_> = (0..if tft && i == 3 { 1 } else { size })
                    .map(|j| {
                        json!({
                            "self":i==0 && j==0, "dailyName":format!("Player{}#EUW",i*size+j),
                            "stats":{"health":82-i*20-j*4,"standing":i*2+j+1,"boardUnits":7},
                        })
                    })
                    .collect();
                json!({"players":players,"grouping":"duo"})
            })
            .collect();
        let mut v = board(generation, "live");
        v["currentMatch"]["teams"] = json!(teams);
        v["currentMatch"]["freeForAll"] = json!(team_count == 1);
        if tft {
            v["currentMatch"]["game"] = json!("Teamfight Tactics");
            v["currentMatch"]["teamMode"] = json!("duos");
            v["currentMatch"]["mode"] = json!("Double Up");
        }
        now += Duration::from_secs(3);
        rt.state.poll_dev_at(now);
        receive(&mut rt, &worker, &peer, |_| v);
        assert!(rt.find("product-live-board").is_some(), "{generation}");
        assert!(
            rt.find(if tft {
                "product-live-player-7"
            } else {
                "product-live-player-16"
            })
            .is_some()
        );
        if tft {
            capture(&mut rt, "live-tft");
        }
    }
}

pub(super) fn capture(rt: &mut Runtime<ReadSurface>, name: &str) {
    if let Some(dir) = std::env::var_os("PEAKS_QA_DAILY_DIR") {
        for _ in 0..28 {
            thread::sleep(Duration::from_millis(6));
            rt.step_headless(0.017);
        }
        let pixels = rt.capture_subtree_pixels("product-reader-root").unwrap();
        let data = pixels
            .with_rgba(|w, h, b| rune::encode_png_rgba8(w, h, b).unwrap())
            .unwrap();
        std::fs::write(
            std::path::PathBuf::from(dir).join(format!("{name}.png")),
            data,
        )
        .unwrap();
    }
}

#[test]
fn portrait_cards_and_carousel_preserve_the_filtered_account() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    let mut model = snapshot("off", "Teamfight Tactics", None);
    let first = &mut model["accounts"][0];
    first["region"] = json!("EUW");
    first["hasTotp"] = json!(true);
    first["accountIcon"] =
        json!({"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517"});
    first["ranks"] = json!([
        {"game":"League of Legends","tier":"diamond","division":"IV","rating":20},
        {"game":"VALORANT","tier":"ascendant","division":"II","rating":55},
        {"game":"Teamfight Tactics","tier":"emerald","division":"II","rating":37}
    ]);
    let mut second = owned(B);
    second["region"] = json!("KR");
    second["riotId"] = json!("Lyra#SEA");
    second["accountIcon"] = json!({"game":"League of Legends","characterId":"Ahri"});
    second["ranks"] = json!([{"game":"VALORANT","tier":"gold","division":"II","rating":74}]);
    let mut third = owned("account-2dfc7f24-63a1-450d-b85e-8160ce2d04bc");
    third["riotId"] = json!("Cedar#EUW");
    third["region"] = json!("EUW");
    third["ranks"] = json!([{"game":"Teamfight Tactics","tier":"gold","division":"I","rating":67}]);
    model["accounts"]
        .as_array_mut()
        .unwrap()
        .extend([second, third]);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| model);
    assert!(rt.find("product-account-grid-0").is_some());
    let a = rt.find("product-account-0").unwrap();
    let b = rt.find("product-account-1").unwrap();
    let c = rt.find("product-account-2").unwrap();
    assert!(a.0 < b.0 && b.0 < c.0 && (b.1 - c.1).abs() < 1. && (b.1 - a.1 - 32.).abs() < 1.);
    capture(&mut rt, "portraits");
    rt.pointer_move(b.0, b.1);
    for _ in 0..22 {
        rt.step_headless(0.017);
    }
    assert_eq!(Some(b), rt.find("product-account-1"));
    assert!(rt.accessibility_json().to_string().contains("Lyra#SEA"));
    capture(&mut rt, "portraits-hover");
    rt.pointer_move(4., 4.);
    for (width, height, shot) in [
        (884., 600., "portraits-compact"),
        (760., 540., "portraits-small"),
        (1440., 900., "portraits-wide"),
        (1080., 680., "portraits-standard"),
    ] {
        rt.set_viewport((width, height), 1.);
        for _ in 0..28 {
            rt.step_headless(0.017);
        }
        let tree = rt.accessibility_json();
        let mut last: f64 = 0.;
        for key in [
            "product-account-filter",
            "product-account-grid-mode",
            "product-account-cards-mode",
            "product-account-carousel-mode",
            "dev-refresh",
            "dev-add",
        ] {
            let rect = &keyed(&tree, key).unwrap()["bounds"];
            let x = rect[0].as_f64().unwrap();
            let right = x + rect[2].as_f64().unwrap();
            assert!(
                x >= 0. && right <= f64::from(width) + 1.,
                "{shot} {key} {rect}"
            );
            if !matches!(key, "dev-refresh") {
                assert!(x >= last - 1., "{shot} {key} {rect}");
            }
            last = right;
        }
        for key in [
            "dev-connect-0",
            "dev-signout-0",
            "dev-manage-0",
            "daily-actions-0",
        ] {
            let rect = &keyed(&tree, key).unwrap()["bounds"];
            let end = rect[1].as_f64().unwrap() + rect[3].as_f64().unwrap();
            assert!(end <= f64::from(height) - 10., "{shot} {key} {rect}");
        }
        capture(&mut rt, shot);
        if width < 980. {
            assert!(rt.find("workspace-riot-client").is_some());
            press(&mut rt, "dev-account-menu");
            let (x, y) = rt.find("dev-play").unwrap();
            assert!(x > width - 260. && y < 170.);
            assert!(rt.find("product-lock-vault").is_some());
            if width == 760. {
                capture(&mut rt, "compact-account-menu");
            }
            press(&mut rt, "dev-menu-close");
        }
    }
    press(&mut rt, "product-account-cards-mode");
    capture(&mut rt, "wide-cards");
    press(&mut rt, "product-account-filter");
    rt.key(rune::KeyEvent::from(rune::Key::Text("kr".into())));
    rt.step_headless(0.017);
    assert!(rt.find("product-account-0").is_none());
    assert!(rt.find("product-account-1").is_some());
    press(&mut rt, "product-account-carousel-mode");
    assert!(rt.find("product-carousel-card-1").is_some());
    press(&mut rt, "product-account-grid-mode");
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-account-1");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"]["accountId"], B);
        archive_fixture(0)
    });
}

#[test]
fn toolbar_cycles_mode_and_separates_active_launch_from_global_favorite() {
    let (mut rt, worker, peer) = workspace(Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        snapshot("off", "Teamfight Tactics", None)
    });
    let tree = rt.accessibility_json();
    assert!(keyed(&tree, "dev-poll").is_none());
    assert!(
        keyed(
            keyed(&tree, "product-workspace-top").unwrap(),
            "dev-refresh"
        )
        .is_none()
    );
    assert_eq!(
        keyed(&tree, "workspace-launch").unwrap()["name"],
        "Lancer Teamfight Tactics"
    );
    assert_eq!(
        keyed(&tree, "workspace-riot-client").unwrap()["name"],
        "Client Riot détecté"
    );
    capture(&mut rt, "accounts");
    for mode in ["favorite", "ask", "off"] {
        press(&mut rt, "workspace-launch-mode");
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "settings");
            assert_eq!(wire["payload"], json!({"gameLaunchMode":mode}));
            snapshot(mode, "Teamfight Tactics", Some("League of Legends"))
        });
    }
    press(&mut rt, "workspace-favorite-menu");
    assert!(rt.find("workspace-favorites").is_some());
    capture(&mut rt, "favorites");
    press(&mut rt, "favorite-valorant");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"favoriteGame":"VALORANT"}));
        snapshot("off", "VALORANT", Some("League of Legends"))
    });
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "workspace-launch").unwrap()["name"],
        "Lancer League of Legends"
    );
    press(&mut rt, "workspace-launch");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "launch_favorite_game");
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"game":"League of Legends","activeOnly":true})
        );
        snapshot("off", "VALORANT", Some("ask"))
    });
    press(&mut rt, "workspace-launch");
    assert!(rt.find("dev-play-TFT").is_some());
    press(&mut rt, "dev-play-TFT");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"game":"Teamfight Tactics","activeOnly":true})
        );
        snapshot("off", "VALORANT", None)
    });
    press(&mut rt, "product-live-entry");
    let keys = [
        "workspace-launch",
        "workspace-launch-mode",
        "product-command-trigger",
    ];
    let positions = keys.map(|k| rt.find(k).unwrap());
    rt.state.poll_dev();
    rt.step_headless(0.017);
    assert_eq!(positions, keys.map(|k| rt.find(k).unwrap()));
    receive(&mut rt, &worker, &peer, |_| {
        snapshot("off", "VALORANT", None)
    });
    assert_eq!(positions, keys.map(|k| rt.find(k).unwrap()));
    press(&mut rt, "workspace-launch-mode");
    receive(&mut rt, &worker, &peer, |_| {
        snapshot("favorite", "VALORANT", None)
    });
    assert!(rt.find("product-live").is_some());
    assert!(rt.find("workspace-launch").is_some());
}

#[test]
fn toolbar_signed_out_opens_accounts_without_requesting_a_browser() {
    let (mut rt, worker, peer) = workspace(Locale::En);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut v = snapshot("off", "VALORANT", None);
        v["activeAccountId"] = Value::Null;
        v["riotClient"] = json!({"sessionState":"signed_out"});
        v
    });
    press(&mut rt, "product-settings");
    press(&mut rt, "workspace-launch");
    assert!(rt.find("product-accounts").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn locked_menu_confirmations_and_launch_stay_scoped_to_the_current_session() {
    let (mut rt, worker, peer) = workspace(Locale::En);
    start(&mut rt, &worker, &peer, true);
    let token = "a".repeat(32);
    let preview = || {
        json!({"sessionState":"active","runningGames":["VALORANT"],"recognized":true,
        "lockTarget":token,"lockPreview":true,"riotId":"Aspen#EUW"})
    };
    rt.state.poll_dev();
    receive(&mut rt, &worker, &peer, |_| preview());
    capture(&mut rt, "locked-controls");
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "locked-valorant").unwrap()["name"],
        "Close VALORANT"
    );
    assert_eq!(
        keyed(&tree, "locked-tft").unwrap()["name"],
        "Launch Teamfight Tactics"
    );
    assert!(!tree.to_string().contains(&token));
    assert!(rt.find("locked-sign-out").is_none());
    press(&mut rt, "locked-valorant");
    assert!(rt.find("locked-confirm-dialog").is_some());
    press(&mut rt, "locked-cancel");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "locked-account-menu");
    press(&mut rt, "locked-sign-out");
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "locked-confirm").unwrap()["name"],
        "Close game and sign out"
    );
    assert!(keyed(&tree, "riot-close-warning").is_some());
    capture(&mut rt, "locked-confirm");
    press(&mut rt, "locked-cancel");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "locked-tft");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "launch_locked_game");
        assert_eq!(
            wire["payload"],
            json!({"game":"Teamfight Tactics","lockTarget":token})
        );
        preview()
    });
    press(&mut rt, "locked-valorant");
    press(&mut rt, "locked-confirm");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "close_locked_game");
        assert_eq!(
            wire["payload"],
            json!({"game":"VALORANT","lockTarget":token})
        );
        preview()
    });
    press(&mut rt, "locked-account-menu");
    press(&mut rt, "locked-sign-out");
    press(&mut rt, "locked-confirm");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "sign_out_riot");
        assert_eq!(
            wire["payload"],
            json!({"closeGame":true,"lockTarget":token})
        );
        json!({"sessionState":"signed_out","lockPreview":true,"runningGames":[]})
    });
    assert!(rt.find("locked-account-menu").is_none());
    assert!(rt.find("product-unlock-pin").is_some());
    assert!(!rt.accessibility_json().to_string().contains("Aspen"));
}

#[test]
fn two_profiles_are_centred_and_sidebar_separates_profile_from_actions(){
    let (mut rt,worker,peer)=workspace(Locale::Fr);
    press(&mut rt,"product-refresh");
    let mut model=snapshot("off","Teamfight Tactics",None);
    let mut other=owned(B);
    other["riotId"]=json!("Lyra#SEA");
    other["accountIcon"]=json!({"game":"League of Legends","characterId":"Ahri"});
    model["accounts"][0]["accountIcon"]=json!({"game":"League of Legends","characterId":"Lux"});
    model["accounts"].as_array_mut().unwrap().push(other);
    model["followed"]=json!([{"riotId":"Mira#EUW","region":"EUW","followed":true,
        "games":["League of Legends","Teamfight Tactics"],"game":"League of Legends",
        "ranks":[{"game":"League of Legends","tier":"emerald","division":"I","rating":39},
         {"game":"Teamfight Tactics","tier":"gold","division":"I","rating":48}],
        "matches":[{"game":"League of Legends","mode":"Ranked","result":"Win","score":"8/2/6","delta":"+23 LP","durationSeconds":1400}]}]);
    receive(&mut rt,&worker,&peer,|_|model);
    press(&mut rt,"product-account-carousel-mode");
    for _ in 0..30 {rt.step_headless(0.017);}
    capture(&mut rt,"two-cards");
    let (center,_)=rt.find("product-accounts").unwrap();
    let (track,_)=rt.find("product-accounts-carousel").unwrap();
    assert!((center-track).abs()<2.,"{center} {track}");
    assert!(rt.find("product-carousel-card-0").is_some() && rt.find("product-carousel-card-1").is_some());
    press(&mut rt,"product-open-watchlist");
    press(&mut rt,"product-followed-0");
    capture(&mut rt,"followed-profile");
    assert!(rt.find("daily-profile-refresh").is_some());
    press(&mut rt,"dev-active-profile");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"account_activity");
        assert_eq!(wire["payload"]["accountId"],A);
        archive_fixture(0)
    });
    press(&mut rt,"dev-account-menu");
    assert!(rt.find("dev-active-profile").is_some());
}
