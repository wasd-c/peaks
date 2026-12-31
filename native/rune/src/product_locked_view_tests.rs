use super::*;
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

#[test]
fn product_locked_layout_centers_existing_protected_view_and_hides_account_chrome() {
    // The test capability is the same isolated peer as the original unlock tests.
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_unlock(WAIT));
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, true);
    let tree = rt.accessibility_json();
    let form = keyed(&tree, "product-unlock-form").expect("existing form");
    let bounds = form["bounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect::<Vec<_>>();
    assert!((bounds[0] + bounds[2] / 2. - 540.).abs() <= 1.);
    assert!(bounds[2] <= 376.);
    assert!(rt.find("product-lock-emblem").is_some());
    assert!(rt.find("product-workspace-nav").is_none());
    assert!(focussed(&tree, "product-unlock-pin"));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-locked-form.rgba",
        "PEAKS_QA_LOCKED_LAYOUT_DIR",
    );
}

#[test]
fn product_recovery_captures_initial_and_failed_service_without_account_chrome() {
    let (gate,_worker,peer)=pair();
    let mut rt=new_runtime(gate,Locale::Fr);
    capture::capture_in(&mut rt,"product-reader-root","product-recovery-initial.rgba","PEAKS_QA_LOCKED_LAYOUT_DIR");
    rt.update(|s,tx| { let _=s.startup_failed(tx); });
    rt.step_headless(0.017);
    assert!(rt.find("product-startup-error").is_some());
    capture::capture_in(&mut rt,"product-reader-root","product-recovery-failed.rgba","PEAKS_QA_LOCKED_LAYOUT_DIR");
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[cfg(feature = "daily")]
#[test]
fn daily_locked_preview_preserves_pin_across_live_updates() {
    use rune::{Key, KeyEvent};
    let gate = ProductGate::fixture_unlock(WAIT);
    gate.0.lock().unwrap().lock_preview_permit = true;
    let (gate, worker, peer) = pair_with_host(gate);
    let mut rt = new_runtime(ProductGate::default(), Locale::Fr);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt, &worker, &peer, true);
    let capture = |rt: &mut Runtime<ReadSurface>, name: &str| {
        if let Some(dir) = std::env::var_os("PEAKS_LOCK_CAPTURES") {
            for _ in 0..15 { rt.step_headless(0.017); }
            let pixels = rt.capture_subtree_pixels("product-reader-root").unwrap();
            let data = pixels.with_rgba(|w,h,b| rune::encode_png_rgba8(w,h,b).unwrap()).unwrap();
            std::fs::write(std::path::PathBuf::from(dir).join(format!("{name}.png")), data).unwrap();
        }
    };
    let digit = |rt: &mut Runtime<ReadSurface>, d: &str| {
        rt.key(KeyEvent::from(Key::Text(d.into())));
        rt.step_headless(0.017);
    };
    assert!(rt.find("product-locked-check").is_none());
    assert!(rt.find("product-unlock-submit").is_none());
    let mut at = std::time::Instant::now();
    let mut poll = |rt: &mut Runtime<ReadSurface>| {
        at += Duration::from_secs(2);
        rt.state.poll_dev_at(at);
    };
    poll(&mut rt);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "locked_riot_status");
        json!({"sessionState":"active","runningGames":[],"lockPreview":true,"riotId":"Aspen#EUW"})
    });
    capture(&mut rt, "lock-idle");
    assert!(dump(&rt, "lock-idle").to_string().contains("Aspen#EUW"));
    digit(&mut rt, "7");
    poll(&mut rt);
    digit(&mut rt, "4");
    let teams: Vec<_> = [["Aspen", "Orion", "Lemon", "Brume", "North"],
                         ["Saffron", "Mango", "Aries", "Lynx", "Winter"]].iter()
        .enumerate().map(|(i, names)| {
            let players: Vec<_> = names.iter().enumerate().map(|(j, name)| json!({
                "self": i+j == 0, "dailyName":name,
                "stats":{"kills":15-j, "deaths":8+j, "assists":j+2}
            })).collect();
            json!({"score": 8-i*3,"players":players})
        }).collect();
    receive(&mut rt, &worker, &peer, |_| json!({
        "sessionState":"active","runningGames":["VALORANT"],"lockPreview":true,
        "riotId":"Aspen#EUW","activeAccountId":A,"gameDetected":true,
        "currentMatch":{"accountId":A,"game":"VALORANT","phase":"live","mode":"Competitive",
            "map":"Ascent","elapsed":"24:35","teams":teams}
    }));
    capture(&mut rt, "lock-live");
    assert!(rt.find("locked-player-10").is_some());
    assert!(rt.find("product-workspace-nav").is_none());
    assert!(focussed(&dump(&rt, "lock-live"), "product-unlock-pin"));
    for (game, format, stats) in [
        ("Teamfight Tactics", "lock-tft", json!({"standing":2,"health":73,"boardUnits":7})),
        ("League of Legends", "lock-league", json!({"kills":6,"deaths":4,"assists":11,"minions":132,"level":13,"gold":7200})),
    ] {
        poll(&mut rt);
        let players: Vec<_> = (0..if format == "lock-tft" { 8 } else { 5 }).map(|i|
            json!({"self":i==0,"dailyName":format!("Joueur {i}"),"stats":stats})
        ).collect();
        receive(&mut rt, &worker, &peer, |_| json!({
            "sessionState":"active","runningGames":[game],"lockPreview":true,
            "riotId":"Aspen#EUW","activeAccountId":A,"gameDetected":true,
            "currentMatch":{"accountId":A,"game":game,"phase":"live","elapsed":"15:32",
                "teams":[{"players":players}]}
        }));
        capture(&mut rt, format);
        assert!(rt.find("locked-player-5").is_some());
        assert!(rt.find("product-unlock-pin").is_some());
    }
    poll(&mut rt);
    receive(&mut rt, &worker, &peer, |_| json!({"sessionState":"signed_out", "runningGames":[]}));
    assert!(rt.find("locked-live-board").is_none());
    assert!(!dump(&rt, "lock-out").to_string().contains("Aspen#EUW"));
    digit(&mut rt, "1");
    poll(&mut rt);
    digit(&mut rt, "6");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "locked_riot_status");
        json!({"sessionState":"signed_out", "runningGames":[]})
    });
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "pin");
        assert_eq!(wire["payload"]["pin"], "7416");
        state(false, vec![owned(A)], Some(A), false)
    });
    assert!(rt.find("locked-live-board").is_none());
    assert!(rt.find("product-accounts").is_some());
}
