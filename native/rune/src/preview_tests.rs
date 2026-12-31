use super::*;
use rune::{Env, Runtime};
use std::time::{Duration, Instant};

#[path = "../qa/shared_watchlist_capture.rs"]
mod live_table_capture;

fn preview() -> Runtime<Shell> {
    let env = Env {
        system_dark: true,
        scale: 1.0,
    };
    let mut runtime = preview_app().headless_runtime((1080.0, 680.0), env);
    runtime.frame(0.0);
    runtime
}

fn press(rt: &mut Runtime<Shell>, id: &str) {
    let (x, y) = rt.find(id).unwrap_or_else(|| panic!("fixture control should be available: {id}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

fn await_search(rt: &mut Runtime<Shell>) {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut time = 2.0 / 60.0;
    while matches!(rt.state.search, SearchPhase::Loading(_)) {
        assert!(Instant::now() < deadline, "synthetic bridge failed to settle search");
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(time);
        time += 1.0 / 60.0;
    }
    rt.frame(time);
}

#[test]
fn app_navigation_connects_the_five_native_pages() {
    let mut rt = preview();
    assert!(matches!(rt.state.route, Route::Accounts));
    for page in [Route::Search, Route::Watchlist, Route::Current, Route::Settings, Route::Accounts] {
        press(&mut rt, page.key());
        assert!(rt.state.route == page);
    }
}

#[test]
fn sidebar_collapse_and_locale_preserve_the_current_page() {
    let mut rt = preview();
    press(&mut rt, "watchlist");
    press(&mut rt, "sidebar");
    press(&mut rt, "locale");
    assert!(rt.state.collapsed);
    assert!(matches!(rt.state.route, Route::Watchlist));
    assert_eq!(rt.state.language, 2);
    press(&mut rt, "sidebar");
    assert!(!rt.state.collapsed);
}

#[test]
fn workspace_reference_layout_uses_fixed_rail_and_single_line_account_filter() {
    fn bounds(node: &serde_json::Value, key: &str) -> Option<Vec<f64>> {
        if node["key"].as_str() == Some(key) {
            return node["bounds"].as_array().map(|a| a.iter().map(|v|v.as_f64().unwrap()).collect());
        }
        node["children"].as_array()?.iter().find_map(|child| bounds(child,key))
    }
    let mut rt=preview();
    // Geometry is compared at the settled reduced-motion reference state.
    rt.set_system_reduced_motion(true);
    rt.state.language=1;
    rt.frame(0.);
    let tree=rt.accessibility_json();
    assert_eq!(&bounds(&tree,"preview-accounts-page").unwrap()[..2], &[248.,76.]);
    assert_eq!(&bounds(&tree,"accounts-filter").unwrap()[2..], &[240.,34.]);
    assert_eq!(&bounds(&tree,"accounts").unwrap()[..2], &[12.,96.]);
    press(&mut rt,"sidebar");
    rt.frame(1.);
    let tree=rt.accessibility_json();
    assert_eq!(&bounds(&tree,"preview-accounts-page").unwrap()[..2], &[80.,76.]);
    assert_eq!(bounds(&tree,"accounts").unwrap()[2],56.);
    assert_eq!(&bounds(&tree,"accounts-filter").unwrap()[2..], &[240.,34.]);
    assert!(tree.to_string().contains("Rechercher un compte"));
    assert!(tree.to_string().contains("Aperçu local"));
    press(&mut rt,"sidebar");
    assert_eq!(rt.state.language,1);
    assert!(rt.state.route==Route::Accounts);
}

#[test]
fn submit_search_renders_a_real_codec_response_from_the_fake_peer() {
    let mut rt = preview();
    press(&mut rt, "search");
    rt.state.query.replace_text(" 雪Éclair#KR ");
    rt.frame(1.0 / 60.0);
    press(&mut rt, "search-local");
    await_search(&mut rt);
    let SearchPhase::Ready(job, hits) = &rt.state.search else {
        panic!("expected successful fixture results");
    };
    assert_eq!(job.text, "雪Éclair#KR");
    assert_eq!(hits[0].name, "雪Éclair#KR");
    assert!(rt.find("search-hits").is_some());
}

#[test]
fn recent_search_and_no_result_paths_each_settle_through_the_worker() {
    let mut rt = preview();
    press(&mut rt, "search");
    press(&mut rt, "search-recent-1");
    await_search(&mut rt);
    assert!(matches!(&rt.state.search, SearchPhase::Ready(_, hits) if hits[0].name == "quietly#EUW"));
    rt.state.query.replace_text("unknown#DEMO");
    rt.frame(1.0 / 60.0);
    press(&mut rt, "search-local");
    await_search(&mut rt);
    assert!(matches!(&rt.state.search, SearchPhase::Ready(_, hits) if hits.is_empty()));
    assert!(rt.find("search-status").is_some());
}

#[test]
fn stale_reply_never_overwrites_a_new_query() {
    let mut s = Shell::default();
    let older = Query { id: 1, text: "quietly#EUW".into() };
    let newer = Query { id: 2, text: "other#DEMO".into() };
    s.query.replace_text(&newer.text);
    s.search = SearchPhase::Loading(newer.clone());
    assert!(!s.complete_search(older, Ok(Vec::new())));
    assert!(matches!(&s.search, SearchPhase::Loading(job) if job.id == 2));
    assert!(s.complete_search(newer, Err(BridgeError::TimedOut)));
    assert!(matches!(s.search, SearchPhase::Failed(_, BridgeError::TimedOut)));
}

#[test]
fn invalid_input_is_a_safe_localized_error() {
    let mut rt = preview();
    press(&mut rt, "search");
    rt.state.query.replace_text(&"x".repeat(129));
    rt.frame(1.0 / 60.0);
    press(&mut rt, "search-local");
    await_search(&mut rt);
    assert!(matches!(rt.state.search, SearchPhase::Failed(_, BridgeError::InvalidRequest)));
    assert!(rt.find("search-status").is_some());
}

fn await_account(rt: &mut Runtime<Shell>) {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut time = 2.0 / 60.0;
    while matches!(rt.state.account_phase, AccountPhase::Pending(_)) {
        assert!(Instant::now() < deadline, "synthetic account operation did not settle");
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(time);
        time += 1.0 / 60.0;
    }
    rt.frame(time);
}

#[test]
fn account_profile_renders_history_from_the_same_fake_bridge() {
    let mut rt = preview();
    press(&mut rt, "account-a");
    await_account(&mut rt);
    assert!(matches!(
        rt.state.account_phase,
        AccountPhase::Ready(job, AccountResult::Activity { matches: 9, days: 5, identities: 1, ranks: 0, .. })
            if job.operation == Operation::Activity("account-a")
    ));
    assert!(rt.find("account-history").is_some());
}


#[test]
fn owned_history_opens_one_report_and_returns_to_the_same_account() {
    let mut rt=preview();
    activate_control(&mut rt,"account-a");
    assert!(matches!(rt.state.account_phase,AccountPhase::Ready(_,AccountResult::Activity{matches:9,..})));
    assert!(rt.find("account-history").is_some());
    activate_control(&mut rt,"account-history-v-1");
    assert!(rt.state.route==Route::ValorantProfile && rt.state.valorant_profile.abyss_selected());
    activate_control(&mut rt,"val-back");
    assert!(rt.state.route==Route::Accounts);
    assert!(rt.find("account-history-v-1").is_some());
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
}

#[test]
fn aggregate_profile_uses_owned_activity_and_is_removed_on_privacy_change() {
    let mut rt = preview();
    press(&mut rt, "account-a");
    await_account(&mut rt);
    press(&mut rt, "open-riot-profile");
    await_account(&mut rt);
    assert!(matches!(rt.state.account_phase,
        AccountPhase::Ready(job, AccountResult::Activity {
            matches: 9, days: 5, identities: 1, ranks: 0, analytics: Some(_)
        }) if job.operation == Operation::Activity("account-a")
    ));
    assert!(rt.find("riot-profile").is_some());
    // Drive the same UI update transaction used by asynchronous events; mutating
    // Runtime.state directly does not invalidate Rune's retained hit-test tree.
    let handle = rt.state.app_handle.as_ref().unwrap().clone();
    handle.update_if(|s, _| { s.set_preview_private(true); true });
    rt.frame(2.);
    assert!(rt.state.route == Route::Accounts);
    assert!(rt.find("riot-profile").is_none());
    rt.state.navigate(Route::RiotProfile);
    assert!(rt.state.route == Route::Accounts);
}

#[test]
fn locking_clears_search_and_enters_guarded_fixture_launch_and_close() {
    let mut rt = preview();
    press(&mut rt, "search");
    press(&mut rt, "search-recent-1");
    await_search(&mut rt);
    assert!(matches!(&rt.state.search, SearchPhase::Ready(_, hits) if !hits.is_empty()));

    press(&mut rt, "preview-lock");
    await_account(&mut rt);
    assert!(rt.state.is_locked());
    assert!(rt.state.query.text.is_empty());
    assert!(matches!(rt.state.search, SearchPhase::Idle));
    assert!(rt.find("account-a").is_none());
    assert!(rt.find("riot-id").is_none());
    assert!(rt.find("locked-service-status").is_some());
    assert!(matches!(
        rt.state.account_phase,
        AccountPhase::Ready(_, AccountResult::LockedStatus(peaks_rune::locked_session::LockedStatus { session: peaks_rune::locked_session::RiotSession::Active, running_games: 0 }))
    ));

    press(&mut rt, "locked-launch");
    await_account(&mut rt);
    assert!(rt.state.is_locked());
    assert!(matches!(rt.state.account_phase, AccountPhase::Ready(_, AccountResult::LaunchUnavailable)));

    press(&mut rt, "locked-refresh");
    await_account(&mut rt);
    press(&mut rt, "locked-close");
    await_account(&mut rt);
    assert!(matches!(rt.state.account_phase, AccountPhase::Ready(_, AccountResult::Closed { games: 0 })));

    press(&mut rt, "preview-pin");
    assert!(rt.has_secure_focus());
    // Secure editors intentionally refuse IME composition. Match the native
    // headless typing driver by issuing individual text keystrokes.
    let type_digits=|rt:&mut Runtime<Shell>,code:&str,t:f64| {
        for (i,c) in code.chars().enumerate(){
            rt.key(rune::KeyEvent{key:rune::Key::Text(c.to_string()),mods:Default::default()});
            rt.frame(t+i as f64*0.04);
        }
    };
    type_digits(&mut rt,"7896",1.0);
    let secure=rt.accessibility_json().to_string();
    assert!(!secure.contains("7896"));
    assert!(secure.contains("incorrect"));
    assert!(rt.state.is_locked());
    type_digits(&mut rt,"0427",1.2);
    assert!(!rt.state.is_locked());
    assert!(matches!(rt.state.account_phase, AccountPhase::Idle));
    assert!(rt.find("account-a").is_some());
}

#[test]
fn locked_status_after_confirmed_sign_out_never_shows_a_stale_launch() {
    use peaks_rune::locked_session::{LockedStatus, RiotSession};
    let mut rt = preview();
    activate_control(&mut rt, "account-sign-out");
    activate_control(&mut rt, "account-confirm-out");
    assert_eq!(rt.state.accounts.active_fixture(), None);
    activate_control(&mut rt, "preview-lock");
    await_account(&mut rt);
    assert!(matches!(rt.state.account_phase, AccountPhase::Ready(_,
        AccountResult::LockedStatus(LockedStatus { session: RiotSession::SignedOut, running_games: 0 }))));
    assert!(rt.find("locked-launch").is_none());
    assert!(rt.find("locked-close").is_none());
    assert!(rt.find("locked-refresh").is_some());
    assert!(!rt.accessibility_json().to_string().contains("Aurélïne"));
}

#[test]
fn crossing_vault_epochs_discards_prelock_profile_and_search_replies() {
    let mut s = Shell::default();
    let job = AccountJob { id: 8, epoch: s.vault_epoch, operation: Operation::Activity("account-a") };
    s.account_phase = AccountPhase::Pending(job);
    let query = Query { id: 8, text: "quietly#EUW".into() };
    s.query.replace_text(&query.text);
    s.search = SearchPhase::Loading(query.clone());
    let profile = || job.operation.project(crate::preview_riot_profile::fixture_result("account-a").unwrap());
    s.set_preview_locked(true);
    assert!(!s.complete_account(job, profile()));
    assert!(!s.complete_search(query.clone(), Ok(vec![])));
    s.set_preview_locked(false);
    s.query.replace_text(&query.text);
    assert!(!s.complete_account(job, profile()));
    assert!(!s.complete_search(query, Ok(vec![])));
}

#[test]
fn live_and_settings_use_the_synthetic_state_snapshot() {
    let mut rt = preview();
    press(&mut rt, "current");
    await_account(&mut rt);
    assert!(matches!(rt.state.account_phase, AccountPhase::Ready(_, AccountResult::Snapshot(_))));
    assert!(matches!(rt.state.snapshot, Some(Snapshot { launcher_detected: false, game_detected: false, .. })));
    assert!(rt.find("live-preview-state").is_some());

    press(&mut rt, "settings");
    await_account(&mut rt);
    let Some(snapshot) = rt.state.snapshot else { panic!("settings must receive fixture values") };
    assert_eq!(snapshot.auto_lock_minutes, 15);
    assert_eq!(snapshot.clipboard_clear_seconds, 15);
    assert!(rt.find("preview-streamer").is_some());
}

#[test]
fn demo_streamer_mode_erases_search_inputs_and_removes_search_access() {
    let mut rt = preview();
    press(&mut rt, "search");
    press(&mut rt, "search-recent-1");
    await_search(&mut rt);
    assert!(!rt.state.query.text.is_empty());
    press(&mut rt, "settings");
    await_account(&mut rt);
    press(&mut rt, "preview-streamer");
    await_account(&mut rt);
    assert!(rt.state.accounts.private_mode());
    assert!(rt.state.query.text.is_empty());
    assert!(matches!(rt.state.search, SearchPhase::Idle));
    press(&mut rt, "search");
    assert!(rt.find("riot-id").is_none());
    assert!(rt.find("search-status").is_some());

    press(&mut rt, "settings");
    await_account(&mut rt);
    press(&mut rt, "preview-streamer");
    await_account(&mut rt);
    press(&mut rt, "search");
    assert!(rt.find("riot-id").is_some());
}

#[test]
fn rejects_a_snapshot_for_the_wrong_vault_state() {
    let mut s = Shell::default();
    let job = AccountJob { id: 8, epoch: s.vault_epoch, operation: Operation::Snapshot };
    s.account_phase = AccountPhase::Pending(job);
    let stale = Snapshot {
        owned_accounts:None,
        locked: true, has_match_data: false, auto_lock_minutes: 15,
        clipboard_clear_seconds: 15, launcher_detected: false, game_detected: false,
        prefs:Default::default(),active:None,
    };
    assert!(s.complete_account(job, Ok(AccountResult::Snapshot(stale))));
    assert!(s.snapshot.is_none());
    assert!(matches!(s.account_phase, AccountPhase::Failed(_)));
}


#[test]
fn sidebar_summary_opens_history_and_never_appears_while_locked() {
    let mut rt = preview();
    press(&mut rt, "search");
    press(&mut rt, "sidebar-current-account");
    await_account(&mut rt);
    assert!(matches!(rt.state.route, Route::Accounts));
    assert!(rt.find("account-history").is_some());
    rt.state.set_preview_private(true);
    rt.frame(1.0);
    assert!(rt.find("sidebar-current-account").is_some());
    press(&mut rt, "preview-lock");
    await_account(&mut rt);
    assert!(rt.find("sidebar-current-account").is_none());
}

#[test]
fn live_scenes_use_the_original_state_command_and_progress_through_the_worker() {
    use crate::live_preview::Scene;
    use serde_json::json;
    fn activate(rt:&mut Runtime<Shell>, id:&str) {
        assert!(rt.accessibility_action(id,rune::rune_a11y::Action::Click,None), "navigation control {id} missing");
        rt.frame(0.25);
    }
    let mut rt = preview_app().headless_runtime((1280.,900.), Env::new(true, 1.));
    rt.frame(0.);
    press(&mut rt, "current");
    await_account(&mut rt);
    for (key, scene, expected) in [
        ("live-val",Scene::Valorant,"Abyss"),("live-lol",Scene::League,"Rift"),("live-tft",Scene::Tft,"Teamfight Tactics")
    ] {
        let (cmd,payload)=Operation::LiveSnapshot(scene).request();
        assert_eq!(cmd.as_wire(),"state");
        assert_eq!(payload,json!({}));
        activate(&mut rt,"live-scenes");
        activate(&mut rt,key);
        await_account(&mut rt);
        assert!(rt.find("live-native-roster").is_some(), "scene={:?} requested={:?} reply={:?} failed={}", rt.state.live_scene, scene, rt.state.live, matches!(rt.state.account_phase,AccountPhase::Failed(_)));
        assert!(rt.accessibility_json().to_string().contains(expected));
        let file = match scene {
            Scene::League => "preview-live-league.rgba",
            Scene::Tft => "preview-live-tft.rgba",
            Scene::Valorant => "preview-live-valorant.rgba",
            Scene::Idle => unreachable!(),
        };
        live_table_capture::capture_in(&mut rt, "live-native-roster", file, "PEAKS_QA_LIVE_TABLE_DIR");
        if scene==Scene::Valorant {
            activate(&mut rt,"live-stats-recent");
            assert!(rt.accessibility_json().to_string().contains("21.2 / 14.6 / 6.4"));
            activate(&mut rt,"live-stats-match");
            assert!(rt.accessibility_json().to_string().contains("18 / 8 / 5"));
        }

        let detail = if scene == Scene::Valorant { "live-disclosure-0" } else { "live-row-0" };
        activate(&mut rt, detail);
        assert!(rt.find("live-roster-detail").is_some());
        activate(&mut rt,"live-preview-streamer");
        await_account(&mut rt);
        let tree=rt.accessibility_json().to_string();
        if rt.state.accounts.private_mode() {
            assert!(tree.contains("Joueur 1"));
            assert!(!tree.contains("dusk#EU"));
            assert!(!tree.contains("Practice 1#DEMO"));
            assert!(!tree.contains("Tactician 1#DEMO"));
        }
        assert!(rt.find("live-roster-detail").is_none());
    }
    press(&mut rt,"preview-lock");
    await_account(&mut rt);
    assert!(rt.state.live.is_none());
    assert!(rt.find("live-native-roster").is_none());
}

#[test]
fn watchlist_follow_round_trips_without_optimistically_replaying_a_toggle() {
    fn click(rt: &mut Runtime<Shell>, id: &str) {
        assert!(rt.accessibility_action(id,rune::rune_a11y::Action::Click,None),"{id}");
        rt.frame(0.25);
    }
    fn settle(rt: &mut Runtime<Shell>) {
        let until=Instant::now()+Duration::from_secs(3);
        let mut t=0.25;
        while rt.state.follow_pending.is_some() {
            assert!(Instant::now()<until);
            std::thread::sleep(Duration::from_millis(5));
            t+=0.016;
            rt.frame(t);
        }
        assert!(!rt.state.follow_failed);
    }
    let mut rt=preview();
    click(&mut rt,"watchlist");
    settle(&mut rt);
    assert_eq!(rt.state.watchlist.total(),3);
    click(&mut rt,"watch-player-1");
    click(&mut rt,"watch-toggle-follow");
    settle(&mut rt);
    assert_eq!(rt.state.watchlist.total(),2);
    assert!(!rt.state.watchlist.follows(0));
    click(&mut rt,"search");
    click(&mut rt,"search-recent-1");
    await_search(&mut rt);
    click(&mut rt,"search-toggle-follow");
    settle(&mut rt);
    assert!(rt.state.watchlist.follows(0));
    click(&mut rt,"watchlist");
    settle(&mut rt);
    let tree=rt.accessibility_json().to_string();
    assert!(tree.find("nori#000")<tree.find("quietly#EUW"));
}

#[test]
fn player_profile_uses_search_wire_without_allowing_a_stale_identity() {
    let mut rt=preview();
    rt.state.open_player_preview("quietly#EUW");
    let superseded=rt.state.player_profile.as_ref().unwrap().request();
    rt.state.open_player_preview("lumen#soft");
    assert!(!rt.state.complete_profile(superseded,Ok(vec![])));
    let until=Instant::now()+Duration::from_secs(3);
    let mut t=0.1;
    while !rt.state.player_profile.as_ref().is_some_and(|p|p.ready_for("lumen#soft")) {
        assert!(Instant::now()<until);
        std::thread::sleep(Duration::from_millis(5));
        t+=0.016; rt.frame(t);
    }
    assert!(rt.find("player-profile-stats").is_some());
    let previous=rt.state.player_profile.as_ref().unwrap().request();
    rt.update(|s,tx| {tx.instant(); s.set_preview_locked(true);});
    rt.frame(t+0.016);
    assert!(rt.state.player_profile.is_none());
    assert!(!rt.state.complete_profile(previous,Ok(vec![])));
    assert!(rt.find("player-profile-screen").is_none());
    assert!(!rt.accessibility_json().to_string().contains("lumen#soft"));
}

#[test]
fn followed_player_history_opens_the_same_search_reply_and_fixture_scoreboard() {
    let mut rt=preview();
    press(&mut rt, "watchlist");
    rt.state.open_player_preview("lumen#soft");
    let until=Instant::now()+Duration::from_secs(3);
    let mut t=0.1;
    while !rt.state.player_profile.as_ref().is_some_and(|p|p.ready_for("lumen#soft")) {
        assert!(Instant::now()<until);
        std::thread::sleep(Duration::from_millis(5));
        t+=0.016; rt.frame(t);
    }
    assert!(rt.find("player-history-match-0").is_some());
    assert!(rt.find("player-history-game-0").is_some());
    assert!(rt.find("player-history-game-1").is_none());
    press(&mut rt,"player-history-match-0");
    assert!(rt.find("player-history-report").is_some());
    assert!(rt.find("player-history-team-0-3").is_some());
    assert!(rt.accessibility_json().to_string().contains("12 / 11 / 14"));
    press(&mut rt,"player-history-back");
    assert!(rt.find("player-history-report").is_none());
    assert!(rt.find("player-history-match-0").is_some());
    press(&mut rt,"player-profile-refresh");
    let active=rt.state.player_profile.as_ref().unwrap().request();
    rt.update(|s, _| assert!(s.complete_profile(active,Err(BridgeError::Unavailable))));
    rt.frame(t+0.016);
    assert!(rt.find("player-profile-status").is_some());
    assert!(rt.find("player-profile-refresh").is_some());
    assert!(rt.find("player-history-match-0").is_some());
    rt.update(|s,tx| {tx.instant(); s.set_preview_private(true);});
    rt.frame(t+0.032);
    assert!(rt.find("player-history-match-0").is_none());
    assert!(!rt.accessibility_json().to_string().contains("lumen#soft"));
}

#[test]
fn settings_picker_uses_same_bridge_payload_and_only_displays_confirmed_value() {
    let mut rt=preview();
    press(&mut rt,"settings");
    await_account(&mut rt);
    assert_eq!(rt.state.snapshot.unwrap().auto_lock_minutes,15);
    press(&mut rt,"preview-autolock-select");
    assert!(rt.find("preview-autolock-options").is_some());
    press(&mut rt,"preview-autolock-30");
    await_account(&mut rt);
    assert_eq!(rt.state.snapshot.unwrap().auto_lock_minutes,30);
    assert!(rt.find("preview-autolock-options").is_none());
    press(&mut rt,"accounts");
    press(&mut rt,"settings");
    await_account(&mut rt);
    assert_eq!(rt.state.snapshot.unwrap().auto_lock_minutes,30);
}

#[test]
fn settings_update_rejects_an_invalid_or_late_snapshot_instead_of_mutating_ui() {
    use crate::preview_privacy_settings::Interval;
    let original=serde_json::json!({"locked": false, "settings":{"autoLockMinutes":15,"clipboardClearSeconds":15},
        "riotClient":{"detected":false},"gameDetected":false,"currentMatch":{}});
    assert_eq!(Operation::PrivacyInterval(Interval::Thirty).project(original),
        Err(BridgeError::InvalidResponse));
    let mut s=Shell::default();
    let job=AccountJob {id:99,epoch:s.vault_epoch,operation:Operation::PrivacyInterval(Interval::Thirty)};
    s.account_phase=AccountPhase::Pending(job);
    s.privacy_interval_menu=true;
    s.set_preview_locked(true);
    assert!(!s.privacy_interval_menu);
    assert!(!s.complete_account(job,Err(BridgeError::Unavailable)));
    assert!(s.snapshot.is_none());
}

#[test]
fn current_match_demo_uses_delayed_activity_reply_to_open_exactly_one_recap() {
    fn activate(rt:&mut Runtime<Shell>, id:&str) {
        assert!(rt.accessibility_action(id,rune::rune_a11y::Action::Click,None), "recap control {id} missing");
        rt.frame(0.25);
        await_account(rt);
    }
    let mut rt=preview();
    activate(&mut rt,"current");
    activate(&mut rt,"live-scenes");
    activate(&mut rt,"live-val");
    assert!(rt.find("demo-match-recap").is_none());
    activate(&mut rt,"demo-recap-step");
    assert!(rt.find("demo-match-recap").is_none() && rt.state.live.is_some());
    activate(&mut rt,"demo-recap-step");
    assert!(rt.find("demo-match-recap").is_none() && rt.state.live.is_none());
    activate(&mut rt,"demo-recap-step");
    assert!(rt.state.route==Route::ValorantProfile);
    assert!(rt.find("demo-match-recap").is_some());
    assert!(rt.find("demo-recap-round-21").is_some());
    assert!(rt.accessibility_json().to_string().contains("ACS 318"));
    activate(&mut rt,"demo-recap-dismiss");
    assert!(rt.find("demo-match-recap").is_none());
    press(&mut rt,"current");
    await_account(&mut rt);
    assert!(rt.find("demo-recap-step").is_none());
}

#[test]
fn recap_without_rounds_uses_recorded_score_and_never_invents_a_round() {
    let app=crate::preview_boot::preview_app_in_fixture(None,Default::default(),
        crate::preview_accounts::Population::Seeded,crate::post_match_preview::FixtureTimeline::Unavailable);
    let mut rt=app.headless_runtime((1280.,720.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    for key in ["current","live-scenes","live-val","demo-recap-step","demo-recap-step","demo-recap-step"]{
        activate_control(&mut rt,key);
    }
    assert!(rt.find("demo-match-recap").is_some());
    assert!(rt.find("demo-recap-timeline-unavailable").is_some());
    assert!(rt.find("demo-recap-round-1").is_none());
    let report=rt.state.recap.review.as_ref().unwrap();
    assert!(report.recorded.get("roundTimeline").is_none());
    let labels=rt.accessibility_json().to_string();
    assert!(labels.contains("13 : 8") && labels.contains("ACS 318"));
}

#[test]
fn report_share_draws_and_simulates_copy_without_losing_the_privacy_boundary() {
    let mut rt=preview();
    rt.update(|s,tx| {tx.instant();s.route=Route::ValorantProfile;s.valorant_profile.open_abyss_report();});
    rt.frame(0.016);
    press(&mut rt,"preview-poster-open");
    let until=Instant::now()+Duration::from_secs(8);
    let mut t=0.1;
    while rt.find("preview-poster-art").is_none() {
        assert!(Instant::now()<until, "synthetic poster did not settle");
        std::thread::sleep(Duration::from_millis(10));t+=0.016;rt.frame(t);
    }
    rt.update(|s,tx| {s.simulate_poster_delivery(crate::match_poster_preview::Action::CopyImage);tx.instant();});
    rt.frame(t+0.016);
    assert!(rt.accessibility_json().to_string().contains("Action fictive confirmée"));
    rt.update(|s,tx| {tx.instant();s.set_preview_private(true);});
    rt.frame(t+0.032);
    assert!(rt.find("preview-poster-art").is_none());
    assert!(!rt.accessibility_json().to_string().contains("Aurélïne"));
}

fn activate_control(rt:&mut Runtime<Shell>, id:&str) {
    assert!(rt.accessibility_action(id,rune::rune_a11y::Action::Click,None), "missing preview action {id}");
    rt.frame(0.25);
    await_account(rt);
}

#[test]
fn game_choice_and_sign_out_only_apply_authoritative_fake_bridge_results() {
    use crate::preview_account_launch::{Game,Mode,Outcome,Request};
    let mut rt=preview();
    activate_control(&mut rt,"account-a");
    activate_control(&mut rt,"account-profile-action");
    assert!(rt.find("account-game-chooser").is_some());
    assert!(rt.find("account-skip").is_none());
    activate_control(&mut rt,"play-valorant");
    assert!(matches!(rt.state.account_phase,AccountPhase::Ready(job,AccountResult::DemoLaunch(Outcome::LaunchUnavailable{account:0}))
        if job.operation==Operation::DemoLaunch(Request::Launch{account:0,game:Some(Game::Valorant)})));
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));

    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-games");
    activate_control(&mut rt,"settings-game-mode");
    activate_control(&mut rt,"settings-game-ask");
    assert_eq!(rt.state.preview_launch_mode(),Mode::Ask);
    activate_control(&mut rt,"accounts");
    // The acknowledgement view returns to the profile, which has its own Back.
    for _ in 0..2 {
        if rt.find("account-c").is_none() && rt.find("accounts-back").is_some() {
            activate_control(&mut rt,"accounts-back");
        }
    }
    activate_control(&mut rt,"account-c");
    activate_control(&mut rt,"account-profile-action");
    assert!(rt.find("account-skip").is_some());
    activate_control(&mut rt,"accounts-back");
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
    activate_control(&mut rt,"account-profile-action");
    activate_control(&mut rt,"account-skip");
    assert!(matches!(rt.state.account_phase,AccountPhase::Ready(job,AccountResult::DemoLaunch(Outcome::Connected{account:2,launch_unavailable:false}))
        if job.operation==Operation::DemoLaunch(Request::Connect{account:2,game:None})));
    assert_eq!(rt.state.accounts.active_fixture(),Some(2));

    if rt.find("accounts-back").is_some() { activate_control(&mut rt,"accounts-back"); }
    activate_control(&mut rt,"account-sign-out");
    activate_control(&mut rt,"accounts-back");
    assert_eq!(rt.state.accounts.active_fixture(),Some(2));
    activate_control(&mut rt,"account-sign-out");
    activate_control(&mut rt,"account-confirm-out");
    assert!(matches!(rt.state.account_phase,AccountPhase::Ready(job,AccountResult::DemoSignedOut(2)) if job.operation==Operation::DemoSignOut(2)));
    assert_eq!(rt.state.accounts.active_fixture(),None);
    activate_control(&mut rt,"settings");
    assert_eq!(rt.state.snapshot.unwrap().active,Some(None));
}

#[test]
fn reduced_motion_uses_confirmed_preference_without_overriding_windows_accessibility() {
    let mut rt=preview();
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-appearance");
    assert!(!rt.state.app_preferences.reduce_motion);
    activate_control(&mut rt,"settings-reduce-motion");
    assert!(rt.state.app_preferences.reduce_motion);
    assert!(rt.reduced_motion());
    rt.set_system_reduced_motion(true);
    activate_control(&mut rt,"settings-reduce-motion");
    assert!(!rt.state.app_preferences.reduce_motion);
    assert!(rt.reduced_motion());
    activate_control(&mut rt,"settings-language-ko");
    assert_eq!(rt.state.language,2);
}

#[test]
fn window_preview_toggles_remain_native_fixture_and_observe_dependencies() {
    use crate::preview_window_preferences::Key;
    let mut rt=preview();
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-window");
    assert!(rt.state.window_controls.state().is_some());
    assert!(!rt.state.window_controls.shown(Key::StartMinimized));
    assert!(rt.find("settings-window-close-tray").is_some());
    if !cfg!(windows) { return; }
    activate_control(&mut rt,"settings-window-login");
    assert!(rt.state.window_controls.shown(Key::StartMinimized));
    let initial=rt.state.window_controls.value(Key::StartMinimized);
    activate_control(&mut rt,"settings-window-start-minimized");
    assert_ne!(rt.state.window_controls.value(Key::StartMinimized),initial);
    activate_control(&mut rt,"settings-window-login");
    assert!(!rt.state.window_controls.shown(Key::StartMinimized));
    activate_control(&mut rt,"settings-window-login");
    assert!(rt.state.window_controls.shown(Key::StartMinimized));
    assert_ne!(rt.state.window_controls.value(Key::StartMinimized),initial);
    let before=rt.state.window_controls.value(Key::MinimizeOnClose);
    activate_control(&mut rt,"settings-window-close-tray");
    assert_ne!(rt.state.window_controls.value(Key::MinimizeOnClose),before);
}

fn until_preview(rt:&mut Runtime<Shell>, reason:&str, condition:impl Fn(&Runtime<Shell>)->bool) {
    let start=Instant::now();
    loop {
        rt.frame(0.5+start.elapsed().as_secs_f64());
        if condition(rt){return;}
        assert!(start.elapsed()<Duration::from_secs(4),"preview timed out: {reason}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn account_editor_waits_for_ack_and_deleted_fixture_does_not_return_after_refresh() {
    let mut rt=preview();
    activate_control(&mut rt,"account-edit");
    assert!(rt.find("account-editor").is_some());
    activate_control(&mut rt,"account-favorite-tft");
    activate_control(&mut rt,"account-save");
    until_preview(&mut rt,"favorite ACK",|rt|rt.find("account-editor").is_none());
    activate_control(&mut rt,"account-edit");
    assert_eq!(rt.state.accounts.fixture_favorite(0),crate::preview_account_edit::Favorite::Game(crate::preview_account_launch::Game::Tft));
    activate_control(&mut rt,"account-edit-remove");
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
    activate_control(&mut rt,"account-delete-cancel");
    assert!(rt.find("account-save").is_some());
    activate_control(&mut rt,"account-edit-remove");
    activate_control(&mut rt,"account-delete-confirm");
    until_preview(&mut rt,"account removal ACK",|rt|rt.find("account-editor").is_none());
    assert_eq!(rt.state.accounts.active_fixture(),None);
    assert!(rt.find("account-a").is_none());
    assert!(rt.find("account-b").is_some());
    assert!(rt.find("account-c").is_some());
    press(&mut rt,"settings");
    await_account(&mut rt);
    press(&mut rt,"accounts");
    assert!(rt.find("account-a").is_none());
}

#[test]
fn actual_empty_population_can_enroll_one_account_without_reviving_the_seeded_cards() {
    use crate::preview_accounts::Population;
    use crate::preview_account_enrollment::Phase;
    let app=preview_app_in_population(None,Default::default(),Population::Empty);
    let mut rt=app.headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    assert!(rt.find("accounts-add-first").is_some());
    assert!(rt.find("accounts-add").is_some());
    assert!(rt.find("accounts-filter").is_none());
    assert_eq!(rt.state.accounts.active_fixture(),None);
    for key in ["account-a","account-b","account-c","account-new"] {assert!(rt.find(key).is_none());}
    press(&mut rt,"settings");
    await_account(&mut rt);
    press(&mut rt,"accounts");
    assert!(rt.find("accounts-add-first").is_some());
    activate_control(&mut rt,"accounts-add-first");
    until_preview(&mut rt,"first add sources",|rt|rt.state.preview_enrollment_phase()==Phase::Choosing);
    activate_control(&mut rt,"account-add-browser");
    until_preview(&mut rt,"first add acknowledgement",|rt|rt.find("enrolled-account-details").is_some());
    assert_eq!(rt.state.accounts.active_fixture(),None);
    activate_control(&mut rt,"accounts-back");
    assert!(rt.find("account-new").is_some());
    assert!(rt.find("accounts-add-first").is_none());
    for key in ["account-a","account-b","account-c"] {assert!(rt.find(key).is_none());}
    press(&mut rt,"settings");
    await_account(&mut rt);
    press(&mut rt,"accounts");
    assert!(rt.find("account-new").is_some());
    assert_eq!(rt.state.accounts.active_fixture(),None);
}

#[test]
fn enrollment_cancel_waits_for_terminal_then_browser_and_qr_use_only_the_fake_peer() {
    use crate::preview_account_enrollment::{NEW_RIOT_ID,Phase};
    let mut rt=preview();
    activate_control(&mut rt,"accounts-add");
    until_preview(&mut rt,"choose",|rt|rt.state.preview_enrollment_phase()==Phase::Choosing);
    activate_control(&mut rt,"account-add-browser");
    activate_control(&mut rt,"account-add-cancel");
    until_preview(&mut rt,"cancel acknowledgement",|rt|matches!(rt.state.preview_enrollment_phase(),Phase::Cancelling{ack:Some(Ok(true)),..}));
    assert!(rt.find("account-add-cancelling").is_some());
    assert!(rt.find("account-new").is_none());
    until_preview(&mut rt,"terminal cancellation",|rt|rt.state.preview_enrollment_phase()==Phase::Idle);
    assert!(rt.find("account-new").is_none());
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));

    activate_control(&mut rt,"accounts-add");
    until_preview(&mut rt,"retry sources",|rt|rt.state.preview_enrollment_phase()==Phase::Choosing);
    activate_control(&mut rt,"account-add-browser");
    until_preview(&mut rt,"browser terminal",|rt|rt.find("enrolled-account-details").is_some());
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
    assert!(rt.accessibility_json().to_string().contains(NEW_RIOT_ID));
    activate_control(&mut rt,"preview-qr-verify");
    until_preview(&mut rt,"fixture QR terminal",|rt|rt.find("preview-qr-ready").is_some());
    assert_eq!(rt.state.accounts.active_fixture(),Some(3));
    activate_control(&mut rt,"accounts-back");
    activate_control(&mut rt,"account-a");
    activate_control(&mut rt,"account-profile-action");
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
}

#[test]
fn local_enrollment_does_not_claim_a_reusable_qr_session_and_copy_never_leaks_digits() {
    use crate::preview_account_enrollment::Phase;
    let mut rt=preview();
    activate_control(&mut rt,"account-a");
    activate_control(&mut rt,"account-detail-security");
    activate_control(&mut rt,"account-copy-totp");
    until_preview(&mut rt,"copy receipt",|rt|rt.find("account-copy-totp-success").is_some());
    let tree=rt.accessibility_json().to_string();
    assert!(tree.contains("15 s") && !tree.contains("000000") && !tree.contains("111111"));
    assert!(rt.state.totp.host.lock().unwrap().pending().is_some());
    activate_control(&mut rt,"preview-lock");
    assert!(rt.state.totp.host.lock().unwrap().pending().is_none());

    let mut other=preview();
    activate_control(&mut other,"accounts-add");
    until_preview(&mut other,"local choices",|rt|rt.state.preview_enrollment_phase()==Phase::Choosing);
    activate_control(&mut other,"account-add-local");
    until_preview(&mut other,"local result",|rt|rt.find("enrolled-account-details").is_some());
    assert_eq!(other.state.accounts.active_fixture(),Some(0));
    assert!(other.find("preview-qr-verify").is_none());
}

#[test]
fn explicit_save_simulation_unlocks_qr_without_switching_active_account() {
    use crate::preview_account_enrollment::Phase;
    let mut rt=preview();
    activate_control(&mut rt,"accounts-add");
    until_preview(&mut rt,"source selection",|rt|rt.state.preview_enrollment_phase()==Phase::Choosing);
    activate_control(&mut rt,"account-add-local");
    until_preview(&mut rt,"local account",|rt|rt.find("preview-session-save").is_some());
    activate_control(&mut rt,"preview-session-save");
    assert!(rt.find("preview-session-pending").is_some());
    assert!(rt.find("preview-qr-verify").is_none());
    activate_control(&mut rt,"preview-session-cancel");
    assert!(rt.find("preview-session-save").is_none(),"cancel ACK cannot free the slot");
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
    until_preview(&mut rt,"cancelled import terminal",|rt|rt.find("preview-session-save").is_some());
    assert!(!rt.state.accounts.enrolled_reusable());
    activate_control(&mut rt,"preview-session-save");
    until_preview(&mut rt,"session saved",|rt|rt.find("preview-qr-verify").is_some());
    assert!(rt.state.accounts.enrolled_reusable());
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
    activate_control(&mut rt,"preview-qr-verify");
    until_preview(&mut rt,"separate QR accepted",|rt|rt.find("preview-qr-ready").is_some());
    assert_eq!(rt.state.accounts.active_fixture(),Some(3));
}

#[test]
fn update_check_is_clearly_mocked_and_does_not_expose_install() {
    let startup=preview_updates_flow::Startup::new(preview_updates_native::Scenario::Available,false);
    let mut rt=preview_app_with_preferences(None,startup).headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-updates");
    assert!(rt.find("preview-update-demo").is_some());
    activate_control(&mut rt,"preview-update-check");
    assert!(rt.find("preview-update-checking").is_some());
    until_preview(&mut rt,"available update fixture",|rt|rt.find("preview-update-available").is_some());
    assert!(rt.find("preview-update-install-disabled").is_some());
    assert!(!rt.accessibility_action("preview-update-install",rune::rune_a11y::Action::Click,None));
    activate_control(&mut rt,"preview-release-notes");
    assert!(rt.find("preview-release-notes-dialog").is_some());
    assert!(!rt.accessibility_action("settings-games",rune::rune_a11y::Action::Click,None));
    activate_control(&mut rt,"preview-release-notes-close");
    assert!(rt.find("preview-release-notes-dialog").is_none());
    assert!(rt.find("preview-update-available").is_some());
}

#[test]
fn reference_notes_are_archived_content_and_never_expose_an_update_action() {
    let startup=preview_updates_flow::Startup::release_notes_reference();
    let mut rt=preview_app_with_preferences(None,startup).headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    assert!(rt.find("preview-release-notes-dialog").is_some());
    let tree=rt.accessibility_json().to_string();
    assert!(tree.contains("0.7.4") && tree.contains("multifacteur"));
    activate_control(&mut rt,"preview-release-notes-dismiss");
    assert!(rt.find("preview-release-notes-dialog").is_none());
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-updates");
    assert!(rt.find("preview-update-unsupported").is_some());
    assert!(rt.find("preview-update-install").is_none() && rt.find("preview-update-check").is_none());
}

#[test]
fn automatic_notes_are_an_explicit_fixture_acknowledged_once_per_preview() {
    let startup=preview_updates_flow::Startup::new(preview_updates_native::Scenario::UpToDate,true);
    let mut rt=preview_app_with_preferences(None,startup).headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    assert!(rt.find("preview-release-notes-dialog").is_some());
    assert!(!rt.accessibility_action("account-a",rune::rune_a11y::Action::Click,None));
    activate_control(&mut rt,"preview-release-notes-close");
    assert!(rt.find("preview-release-notes-dialog").is_none());
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"accounts");
    assert!(rt.find("preview-release-notes-dialog").is_none());
    assert_eq!(rt.state.accounts.active_fixture(),Some(0));
}

#[test]
fn failed_automatic_notes_ack_keeps_the_dialog_pending_until_successful_retry() {
    let startup=preview_updates_flow::Startup::new(preview_updates_native::Scenario::UpToDate,true);
    let mut rt=preview_app_with_preferences(None,startup).headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    assert!(rt.find("preview-release-notes-dialog").is_some());
    rt.state.updates.fail_next_ack();
    activate_control(&mut rt,"preview-release-notes-close");
    assert!(rt.find("preview-release-notes-dialog").is_some());
    let expected=preview_updates_native::Label::AckError.text(rt.state.language);
    assert!(rt.accessibility_json().to_string().contains(expected));
    assert!(!rt.accessibility_action("settings",rune::rune_a11y::Action::Click,None));
    activate_control(&mut rt,"preview-release-notes-close");
    assert!(rt.find("preview-release-notes-dialog").is_none());
    assert!(!rt.accessibility_json().to_string().contains(expected));
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"accounts");
    assert!(rt.find("preview-release-notes-dialog").is_none());
}

#[test]
fn closing_manual_notes_in_settings_does_not_consume_pending_automatic_notes() {
    let startup=preview_updates_flow::Startup::new(preview_updates_native::Scenario::UpToDate,true);
    let mut rt=preview_app_with_preferences(None,startup).headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    // Model an already-active Settings route while the automatic notes are deferred.
    // This isn't a click through the existing modal; only the internal state is arranged.
    rt.update(|s,tx| {tx.instant(); s.navigate(Route::Settings);});
    rt.frame(0.016);
    assert!(rt.find("preview-release-notes-dialog").is_none());
    activate_control(&mut rt,"preview-release-notes");
    assert!(rt.find("preview-release-notes-dialog").is_some());
    activate_control(&mut rt,"preview-release-notes-close");
    assert!(rt.find("preview-release-notes-dialog").is_none());
    activate_control(&mut rt,"accounts");
    assert!(rt.find("preview-release-notes-dialog").is_some());
    activate_control(&mut rt,"preview-release-notes-close");
    assert!(rt.find("preview-release-notes-dialog").is_none());
}

#[test]
fn update_completion_while_locked_remains_synthetic_and_visible_only_after_unlock() {
    let startup=preview_updates_flow::Startup::new(preview_updates_native::Scenario::Available,false);
    let mut rt=preview_app_with_preferences(None,startup).headless_runtime((1080.,680.),Env{system_dark:true,scale:1.});
    rt.frame(0.);
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-updates");
    press(&mut rt,"preview-update-check");
    assert_eq!(rt.state.updates.update_phase(),preview_updates_native::Phase::Checking);
    rt.update(|s,tx| {tx.instant(); s.set_preview_locked(true);});
    rt.frame(0.25);
    assert!(rt.state.is_locked());
    until_preview(&mut rt,"background update check settles while locked",|rt|
        rt.state.updates.update_phase()==preview_updates_native::Phase::Available);
    assert!(rt.find("preview-update-available").is_none());
    assert!(rt.find("preview-update-check").is_none());
    assert!(rt.find("preview-update-install").is_none());
    rt.update(|s,tx| {tx.instant(); s.set_preview_locked(false);});
    rt.frame(1.0);
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-updates");
    assert!(rt.find("preview-update-demo").is_some());
    assert!(rt.find("preview-update-available").is_some());
    assert!(rt.find("preview-update-install-disabled").is_some());
    assert!(!rt.accessibility_action("preview-update-install",rune::rune_a11y::Action::Click,None));
}

#[test]
fn discord_switch_reads_and_writes_only_the_local_fixture() {
    let mut rt=preview();
    activate_control(&mut rt,"settings");
    activate_control(&mut rt,"settings-discord");
    until_preview(&mut rt,"Discord preview setting",|rt|rt.state.discord.enabled()==Some(true));
    assert!(rt.find("preview-discord-offline").is_some());
    activate_control(&mut rt,"preview-discord-toggle");
    until_preview(&mut rt,"Discord preference acknowledged",|rt|rt.state.discord.enabled()==Some(false));
    activate_control(&mut rt,"settings-privacy");
    assert_eq!(rt.state.discord.enabled(),None);
    activate_control(&mut rt,"settings-discord");
    until_preview(&mut rt,"Discord ignored while unmounted",|rt|rt.state.discord.enabled()==Some(false));
    assert!(rt.find("preview-discord-offline").is_some());
    let tree=rt.accessibility_json().to_string();
    assert!(!tree.contains("1549634813756178503"));
}

#[test]
fn abyss_report_exposes_both_tabs_ten_player_cards_and_exact_tag_source() {
    let mut rt=preview_app().headless_runtime((1280.,720.),Env{system_dark:true,scale:1.});
    rt.update(|s,tx|{s.route=Route::ValorantProfile;s.valorant_profile.open_abyss_report();tx.instant();});
    rt.frame(0.);
    for team in 0..2 {
        for i in 0..5 {assert!(rt.find(&format!("player-history-team-{team}-{i}")).is_some());}
    }
    let tree=rt.accessibility_json().to_string();
    for marker in ["zephyr#WIND","lumen#soft","calm#000","318","237","4 / 19 / 2"] {
        assert!(tree.contains(marker),"Missing {marker}");
    }
    activate_control(&mut rt,"report-tag-0-3-1");
    assert!(rt.find("report-tag-dialog").is_some());
    assert!(!rt.accessibility_action("report-player-0-3",rune::rune_a11y::Action::Click,None));
    let tags=rt.accessibility_json().to_string();
    assert!(tags.contains("Jamais deux sans trois") && tags.contains("Cette partie"));
    activate_control(&mut rt,"report-tag-close");
    assert!(rt.find("report-tag-dialog").is_none());
    activate_control(&mut rt,"val-report-performance");
    assert!(rt.find("completed-match-performance").is_some());
    assert!(rt.find("completed-match-scoreboard").is_none());
    activate_control(&mut rt,"val-report-scoreboard");
    activate_control(&mut rt,"report-player-0-3");
    until_preview(&mut rt,"report player profile",|rt|rt.find("player-profile-back").is_some());
    activate_control(&mut rt,"player-profile-back");
    assert!(rt.find("completed-match-scoreboard").is_some());
    activate_control(&mut rt,"val-back");
    assert!(rt.find("completed-match-scoreboard").is_none());
    assert!(rt.find("val-match-abyss").is_some());
}

#[test]
fn settings_cards_fit_viewport_and_wrap_long_translated_controls() {
    fn bounds(node: &serde_json::Value, key: &str) -> Option<[f64;4]> {
        if node["key"].as_str() == Some(key) {
            let b=node["bounds"].as_array()?;
            return Some([b[0].as_f64()?,b[1].as_f64()?,b[2].as_f64()?,b[3].as_f64()?]);
        }
        node["children"].as_array()?.iter().find_map(|child| bounds(child,key))
    }
    fn assert_within_x(node: &serde_json::Value, left:f64, right:f64) {
        if let Some(b)=node["bounds"].as_array() {
            if let (Some(x),Some(w))=(b[0].as_f64(),b[2].as_f64()) {
                // Accessibility excludes fully clipped descendants. All mounted
                // row/action/text nodes still fit the card horizontally.
                if w>0. {
                    assert!(x>=left-1. && x+w<=right+1., "{:?} bounds [{x}, {w}] outside [{left}, {right}]",node["key"]);
                }
            }
        }
        if let Some(children)=node["children"].as_array(){for child in children{assert_within_x(child,left,right);}}
    }
    fn node<'a>(tree:&'a serde_json::Value,key:&str)->Option<&'a serde_json::Value>{
        if tree["key"].as_str()==Some(key){return Some(tree);}
        tree["children"].as_array()?.iter().find_map(|n|node(n,key))
    }
    const TABS:[&str;7]=["settings-privacy","settings-appearance","settings-window","settings-games","settings-data","settings-discord","settings-updates"];
    for (width,height) in [(1072.,671.),(1080.,680.),(860.,680.)] {
        let mut rt=preview_app().headless_runtime((width,height),Env{system_dark:true,scale:1.});
        rt.set_system_reduced_motion(true);rt.frame(0.);
        activate_control(&mut rt,"settings");
        for locale in [1,0,2] {
            rt.update(|s,tx|{s.language=locale;tx.instant();});rt.frame(0.25);
            for tab in TABS {
                activate_control(&mut rt,tab);
                let tree=rt.accessibility_json();
                let b=bounds(&tree,"preview-settings-detail").expect("settings detail");
                assert!(b[0]>=0. && b[0]+b[2]<=f64::from(width)-10.,"{tab} locale {locale} card {b:?} width {width}");
                assert_within_x(node(&tree,"preview-settings-detail").unwrap(),b[0],b[0]+b[2]);
                if tab=="settings-window" && cfg!(windows){
                    let right=bounds(&tree,"settings-window-close-tray").unwrap();
                    assert!(right[0]+right[2]<=b[0]+b[2] && right[0]>=b[0]);
                    activate_control(&mut rt,"settings-window-login");
                    let expanded=rt.accessibility_json();
                    assert!(node(&expanded,"settings-window-start-minimized").is_some());
                    assert_within_x(node(&expanded,"preview-settings-detail").unwrap(),b[0],b[0]+b[2]);
                    // Restore fixture option for the next locale.
                    activate_control(&mut rt,"settings-window-login");
                }
            }
        }
    }
}


// This uses only the public fixture code; never a persisted PIN or profile.
fn type_lock_demo(rt: &mut Runtime<Shell>, code: &str, time: f64) {
    for (i, c) in code.chars().enumerate() {
        rt.key(rune::KeyEvent {
            key: rune::Key::Text(c.to_string()),
            mods: Default::default(),
        });
        rt.frame(time + i as f64 * 0.04);
    }
}

#[test]
fn preview_pin_accepts_input_on_initial_locked_mount_without_clicking_dots() {
    let app = rune::App::new(rune::AppSpec::new(
        "Synthetic locked mount",
        (1080., 680.),
        || {
            let mut s = Shell::default();
            s.set_preview_locked(true);
            s
        },
        crate::view,
    ));
    let mut rt = app.headless_runtime((1080., 680.), Env { system_dark: true, scale: 1. });
    rt.frame(0.);
    assert!(rt.state.is_locked());
    assert!(rt.has_secure_focus(), "first locked render must already accept typing");
    type_lock_demo(&mut rt, "0427", 0.1);
    assert!(!rt.state.is_locked());
}

#[test]
fn preview_pin_refocuses_on_lock_transition_and_noninteractive_surface() {
    let mut rt = preview();
    press(&mut rt, "preview-lock");
    assert!(rt.state.is_locked());
    assert!(rt.has_secure_focus(), "toolbar lock must immediately accept typing");
    type_lock_demo(&mut rt, "0427", 0.3);
    assert!(!rt.state.is_locked());

    // A non-pointer transition (such as auto-lock) is handled by the same mount hook.
    rt.update(|s, tx| {
        tx.instant();
        s.set_preview_locked(true);
    });
    rt.frame(1.);
    assert!(rt.has_secure_focus());
    assert!(rt.accessibility_action("preview-pin-help", rune::rune_a11y::Action::Focus, None));
    rt.frame(1.02);
    assert!(!rt.has_secure_focus(), "keyboard navigation to recovery must stay possible");
    // Click passive central emblem, not an interactive child or the four dots.
    press(&mut rt, "preview-lock-emblem");
    assert!(rt.has_secure_focus(), "central noninteractive content redirects to PIN");
    type_lock_demo(&mut rt, "04", 1.2);
    assert!(rt.state.is_locked());

    assert!(rt.accessibility_action("locale", rune::rune_a11y::Action::Focus, None));
    rt.frame(1.3);
    assert!(!rt.has_secure_focus());
    rt.pointer_down(18., 300.);
    rt.pointer_up(18., 300.);
    rt.frame(1.4);
    assert!(rt.has_secure_focus(), "blank surface restores PIN focus");
    type_lock_demo(&mut rt, "27", 1.5);
    assert!(!rt.state.is_locked(), "refocusing does not erase the partial fixture PIN");
}

#[test]
fn preview_pin_background_handler_preserves_locale_help_and_footer_controls() {
    let mut rt = preview();
    press(&mut rt, "preview-lock");
    await_account(&mut rt);
    press(&mut rt, "locale");
    assert!(rt.find("lock-language-choices").is_some());
    press(&mut rt, "lock-en");
    assert_eq!(rt.state.language, 0);
    assert!(rt.find("lock-language-choices").is_none());
    assert!(rt.has_secure_focus());

    press(&mut rt, "preview-pin-help");
    assert!(rt.find("preview-pin-help-status").is_some());
    press(&mut rt, "preview-pin-help");
    assert!(rt.find("preview-pin-help-status").is_none());

    press(&mut rt, "locked-launch");
    await_account(&mut rt);
    assert!(matches!(rt.state.account_phase, AccountPhase::Ready(_, AccountResult::LaunchUnavailable)));
    assert!(rt.state.is_locked());
    rt.pointer_down(18., 300.);
    rt.pointer_up(18., 300.);
    rt.frame(2.);
    assert!(rt.has_secure_focus());
    type_lock_demo(&mut rt, "0427", 2.1);
    assert!(!rt.state.is_locked());
}

#[test]
fn account_context_menu_matches_electron_actions_and_never_opens_profile_editor() {
    fn keyed<'a>(tree:&'a serde_json::Value,key:&str)->Option<&'a serde_json::Value> {
        if tree["key"]==key {return Some(tree);}
        tree["children"].as_array()?.iter().find_map(|x|keyed(x,key))
    }
    let mut rt=preview();rt.state.language=1;rt.frame(0.);
    activate_control(&mut rt,"account-a");
    activate_control(&mut rt,"account-more-actions");
    assert!(rt.find("account-editor").is_none());
    let tree=rt.accessibility_json();let menu=keyed(&tree,"account-context-menu").unwrap();
    assert_eq!(menu["role"],"menu");
    for key in ["account-menu-browser","account-menu-paste-qr","account-menu-copy-totp","account-menu-delete"] {
        assert_eq!(keyed(menu,key).unwrap()["role"],"menu-item");
    }
    assert!(keyed(menu,"account-menu-setup-mfa").is_none());
    let bounds=menu["bounds"].as_array().unwrap().iter().map(|n|n.as_f64().unwrap()).collect::<Vec<_>>();
    assert!(bounds[0]>=0. && bounds[1]>=0. && bounds[0]+bounds[2]<=1080. && bounds[1]+bounds[3]<=680.,"{bounds:?}");
    assert!(menu.to_string().contains("Ouvrir le compte Riot dans le navigateur"));
    live_table_capture::capture_in(&mut rt,"preview-workspace-capture","account-context-menu-1080.rgba","PEAKS_QA_ACCOUNT_CONTEXT_DIR");
    rt.key(rune::KeyEvent::from(rune::Key::Escape));rt.frame(0.8);
    assert!(rt.find("account-context-menu").is_none());
    let tree=rt.accessibility_json();assert!(keyed(&tree,"account-more-actions").unwrap()["states"].as_array().unwrap().iter().any(|v|v=="focused"));
    activate_control(&mut rt,"account-more-actions");
    activate_control(&mut rt,"account-menu-browser");
    assert!(rt.find("account-context-notice").is_some());assert!(rt.accessibility_json().to_string().contains("Aucun navigateur"));
    activate_control(&mut rt,"account-context-notice-close");
    activate_control(&mut rt,"account-more-actions");activate_control(&mut rt,"account-menu-copy-totp");
    until_preview(&mut rt,"copy receipt from context",|rt|rt.find("account-copy-totp-success").is_some());
    assert!(!rt.accessibility_json().to_string().contains("000000"));
    activate_control(&mut rt,"account-context-notice-close");
    activate_control(&mut rt,"account-more-actions");activate_control(&mut rt,"account-menu-delete");
    assert!(rt.find("account-delete-confirm").is_some());assert!(rt.find("account-save").is_none());
    activate_control(&mut rt,"account-delete-cancel");assert!(rt.find("account-editor").is_none());assert!(rt.find("account-detail-owned").is_some());
    activate_control(&mut rt,"accounts-back");activate_control(&mut rt,"account-edit");assert!(rt.find("account-save").is_some());
}

#[test]
fn account_context_menu_eligibility_and_bounds_follow_selected_fixture() {
    fn keyed<'a>(tree:&'a serde_json::Value,key:&str)->Option<&'a serde_json::Value> {
        if tree["key"]==key {return Some(tree);}
        tree["children"].as_array()?.iter().find_map(|x|keyed(x,key))
    }
    let mut rt=preview_app().headless_runtime((1072.,700.),Env{system_dark:true,scale:1.});
    rt.state.language=1;rt.frame(0.);
    activate_control(&mut rt,"account-c");activate_control(&mut rt,"account-more-actions");
    let tree=rt.accessibility_json();let menu=keyed(&tree,"account-context-menu").unwrap();
    assert!(keyed(menu,"account-menu-setup-mfa").is_some());
    let copy=keyed(menu,"account-menu-copy-totp").unwrap();assert!(copy["states"].as_array().unwrap().iter().any(|v|v=="disabled"));
    let b=menu["bounds"].as_array().unwrap().iter().map(|v|v.as_f64().unwrap()).collect::<Vec<_>>();
    assert!(b[0]>=0. && b[1]>=0. && b[0]+b[2]<=1072. && b[1]+b[3]<=700.,"{b:?}");
    live_table_capture::capture_in(&mut rt,"preview-workspace-capture","account-context-menu-1072.rgba","PEAKS_QA_ACCOUNT_CONTEXT_DIR");
    activate_control(&mut rt,"account-menu-setup-mfa");assert!(rt.find("account-context-notice").is_some());
    assert!(rt.accessibility_json().to_string().contains("Configuration MFA indisponible"));
    activate_control(&mut rt,"account-context-notice-close");activate_control(&mut rt,"accounts-back");
    activate_control(&mut rt,"account-b");activate_control(&mut rt,"account-more-actions");
    let tree=rt.accessibility_json();let menu=keyed(&tree,"account-context-menu").unwrap();
    assert!(keyed(menu,"account-menu-paste-qr").is_none());assert!(keyed(menu,"account-menu-setup-mfa").is_none());
    rt.update(|s,_|s.set_preview_private(true));rt.step_headless(0.017);assert!(rt.find("account-context-menu").is_none());
}

#[test]
fn account_primary_and_destructive_controls_keep_contrast_on_hover() {
    fn hover(rt:&mut Runtime<Shell>,key:&str)->(u32,u32,Vec<u8>) {
        let (x,y)=rt.find(key).expect("preview button");
        rt.pointer_move(x,y);
        for _ in 0..24 {rt.step_headless(0.017);}
        rt.capture_subtree_pixels(key).expect("button pixels").with_rgba(|w,h,b|(w,h,b.to_vec())).expect("rgba")
    }
    fn assert_light_background(rt:&mut Runtime<Shell>,key:&str) {
        let (w,h,b)=hover(rt,key);let y=h/2;let x=5.min(w-1);
        let pixel=&b[((y*w+x)*4) as usize..][..3];
        assert!(pixel.iter().all(|c|*c>165),"{key}: dark hover background {pixel:?}");
        // The middle contains the visible label/glyph. Require some dark
        // pixels, so accidental light-on-light foreground does not pass.
        assert!((h/4..h*3/4).any(|y|(w/4..w*3/4).any(|x|{
            b[((y*w+x)*4) as usize..][..3].iter().all(|c|*c<90)
        })),"{key}: no contrasting dark foreground");
    }
    let mut rt=preview();rt.set_system_reduced_motion(true);rt.frame(0.);
    assert_light_background(&mut rt,"accounts-add");
    activate_control(&mut rt,"account-a");
    assert_light_background(&mut rt,"account-profile-action");
    assert_light_background(&mut rt,"account-more-actions");
    activate_control(&mut rt,"account-more-actions");
    activate_control(&mut rt,"account-menu-delete");
    let (w,h,b)=hover(&mut rt,"account-delete-confirm");
    let bg=&b[(((h/2)*w+5)*4) as usize..][..3];
    assert!(bg[0]>125 && bg[0]>bg[1].saturating_mul(2),"delete hover not destructive: {bg:?}");
    assert!((h/4..h*3/4).any(|y|(w/4..w*3/4).any(|x|{
        b[((y*w+x)*4) as usize..][..3].iter().all(|c|*c>180)
    })),"delete foreground must remain light");
    live_table_capture::capture_in(&mut rt,"preview-workspace-capture","account-delete-hover.rgba","PEAKS_QA_ACCOUNT_CONTEXT_DIR");
    activate_control(&mut rt,"account-delete-cancel");
    assert!(rt.find("account-detail-owned").is_some());
}


/// Check the actual resolved paint colors, not merely authored style tokens.
/// We require 4.5:1 for all the small button labels, including hover/press.
pub(crate) fn assert_profile_button_contrast(
    rt: &mut Runtime<Shell>, key: &str, fallback: rune::Color,
) {
    fn check(rt: &Runtime<Shell>, key: &str, phase: &str, fallback: rune::Color) {
        let elements=rt.elements();
        let control=elements.iter().find(|e|e.key.as_deref()==Some(key)).expect(key);
        let prefix=format!("{}/",control.path);
        let fill=control.effective_fill.filter(|color|color.a>0.999).unwrap_or(fallback);
        let mut count=0;
        for text in elements.iter().filter(|e|e.path.starts_with(&prefix) && e.text.is_some()) {
            if let Some(ink)=text.text_color {
                let a=ink.luminance();
                let b=fill.luminance();
                let ratio=(a.max(b)+0.05)/(a.min(b)+0.05);
                assert!(ratio>=4.5,"{key} {phase}: {ratio:.2}:1, text {}, surface {}",ink.hex(),fill.hex());
                count+=1;
            }
        }
        assert!(count>0,"{key} {phase}: no inspectable rendered label");
    }
    rt.set_system_reduced_motion(true);
    rt.step_headless(0.017);
    let (x,y)=rt.find(key).expect(key);
    check(rt,key,"rest",fallback);
    rt.pointer_move(x,y);
    rt.step_headless(0.1);
    check(rt,key,"hover",fallback);
    rt.pointer_down(x,y);
    rt.step_headless(0.1);
    check(rt,key,"pressed",fallback);
    rt.pointer_up(x,y);
    rt.step_headless(0.017);
}


#[test]
fn french_live_recap_and_poster_primary_controls_keep_visible_contrast_at_1072() {
    let mut rt=preview_app().headless_runtime((1072.,700.),Env::new(true,1.));
    rt.set_system_reduced_motion(true);
    rt.update(|s,tx|{s.language=1;tx.instant();});
    rt.frame(0.);
    for key in ["current","live-scenes","live-val"] {activate_control(&mut rt,key);}
    for key in ["live-stats-recent","live-stats-match"] {
        activate_control(&mut rt,key);
        assert_hover_contrast(&mut rt,key,true);
    }
    for _ in 0..3 {activate_control(&mut rt,"demo-recap-step");}
    assert!(rt.find("demo-match-recap").is_some());
    let key="demo-recap-full-report";
    assert_hover_contrast(&mut rt,key,true);
    let (b,_)=rt.presented(key).unwrap();
    assert!(b[0]>=0. && b[1]>=0. && b[0]+b[2]<=1072. && b[1]+b[3]<=700.,"recap footer clipped: {b:?}");
    activate_control(&mut rt,"preview-poster-open");
    let deadline=Instant::now()+Duration::from_secs(8);
    while rt.find("preview-poster-art").is_none(){
        assert!(Instant::now()<deadline,"poster fixture did not settle");
        std::thread::sleep(Duration::from_millis(10));rt.step_headless(0.017);
    }
    let key="preview-poster-copy";
    assert_hover_contrast(&mut rt,key,true);
    let (b,_)=rt.presented(key).unwrap();
    assert!(b[0]>=0. && b[1]>=0. && b[0]+b[2]<=1072. && b[1]+b[3]<=700.,"poster footer clipped: {b:?}");
    for key in ["preview-poster-save","preview-poster-share-x","preview-poster-share"] {
        assert_hover_contrast(&mut rt,key,false);
    }
    assert!(rt.find("preview-poster-close").is_some());
}

fn assert_hover_contrast<S:'static>(rt:&mut Runtime<S>,key:&str,dark_ink:bool){
    // Rest/selection, hover and held press are distinct rendering states. No
    // action is activated: release is intentionally omitted for destructive or
    // export controls; cancel_pointer cancels the tentative press.
    for _ in 0..18 {rt.step_headless(0.017);}
    button_contrast::assert_button(rt,key,dark_ink);
    let (x,y)=rt.find(key).expect("control for hover");
    rt.pointer_move(x,y);
    for _ in 0..24 {rt.step_headless(0.017);}
    button_contrast::assert_button(rt,key,dark_ink);
    rt.pointer_down(x,y);
    for _ in 0..24 {rt.step_headless(0.017);}
    button_contrast::assert_button(rt,key,dark_ink);
    rt.cancel_pointer();
    rt.pointer_move(1.,1.);
    rt.step_headless(0.017);
}


#[path = "../qa/button_contrast.rs"]
mod button_contrast;

#[test]
fn settings_language_buttons_keep_native_raster_contrast_in_all_states() {
    const KEYS: [&str;3] = ["settings-language-en", "settings-language-fr", "settings-language-ko"];
    for (width,height) in [(1072.,671.),(860.,680.)] {
        let mut rt=preview_app().headless_runtime((width,height),Env{system_dark:true,scale:1.});
        rt.set_system_reduced_motion(true);rt.frame(0.);
        activate_control(&mut rt,"settings");
        activate_control(&mut rt,"settings-appearance");
        for (locale,key) in KEYS.into_iter().enumerate() {
            // Actual keyboard activation, not direct palette construction.
            rt.update(|_,tx|tx.focus(key,true));
            rt.step_headless(0.017);
            rt.key(rune::KeyEvent::from(rune::Key::Enter));
            rt.step_headless(0.017);
            assert_eq!(rt.state.language,locale);
            rt.pointer_move(1.,1.);rt.step_headless(0.1);
            for (i,k) in KEYS.into_iter().enumerate() {
                button_contrast::assert_button(&mut rt,k,i==locale);
                let (x,y)=rt.find(k).expect(k);
                rt.pointer_move(x,y);rt.step_headless(0.1);
                button_contrast::assert_button(&mut rt,k,i==locale);
                rt.pointer_move(1.,1.);rt.step_headless(0.1);
            }
            let (x,y)=rt.find(key).expect(key);
            rt.pointer_move(x,y);rt.pointer_down(x,y);rt.step_headless(0.1);
            button_contrast::assert_button(&mut rt,key,true);
            rt.pointer_up(x,y);rt.step_headless(0.017);
            assert_eq!(rt.state.language,locale);
        }
    }
}
