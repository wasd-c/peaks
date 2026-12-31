//! Real native Settings, isolated fixture state only, no profile IO.
use super::*;
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

fn runtime_at(gate: ProductGate, size: (f32, f32)) -> Runtime<ReadSurface> {
    let mut spec = AppSpec::new(
        "Isolated settings",
        size,
        || ReadSurface::new(Reader::new(ProductGate::default()), Locale::En),
        product_read_view::view_frame,
    );
    spec.poll = Some(ReadSurface::poll);
    let mut rt = App::new(spec).headless_runtime(size, Env::new(true, 1.));
    rt.state = ReadSurface::new(Reader::new(gate), Locale::Fr);
    rt.step_headless(0.);
    rt
}

fn preferences() -> Value {
    let mut r = state_motion(Some(json!(false)));
    r["settings"]["autoLockMinutes"] = json!(15);
    r["settings"]["clipboardClearSeconds"] = json!(10);
    r["settings"]["riotApiConfigured"] = json!(true);
    r["settings"]["apiKey"] = json!("fixture-private-canary");
    r
}

fn name(rt: &Runtime<ReadSurface>, key: &str) -> String {
    keyed(&rt.accessibility_json(), key).expect(key)["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn no_wire(rt: &mut Runtime<ReadSurface>, peer: &Peer) {
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_settings_sections_are_exclusive_and_pending_write_pins_the_appearance_section() {
    let (gate, worker, peer) = pair();
    let mut rt = runtime_at(gate, (1280., 720.));
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| preferences());
    press(&mut rt, "product-settings");
    assert_eq!(name(&rt, "product-settings-heading"), "Param\u{E8}tres");
    assert_eq!(name(&rt, "product-settings-auto-lock"), "15 minutes");
    assert_eq!(name(&rt, "product-settings-clipboard"), "10 s");
    assert!(rt.find("product-language-selector").is_none());
    assert!(rt.find("product-game-launch-mode").is_none());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "settings-privacy.rgba",
        "PEAKS_QA_SETTINGS_DIR",
    );
    press(&mut rt, "product-settings-riot");
    assert_eq!(
        name(&rt, "product-settings-api-configured"),
        "Configur\u{E9}"
    );
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("fixture-private-canary")
    );
    press(&mut rt, "product-settings-startup");
    assert_eq!(
        name(&rt, "product-settings-start-login"),
        "Non raccord\u{E9}"
    );
    press(&mut rt, "product-settings-appearance");
    assert!(rt.find("product-reduce-motion").is_some());
    assert!(rt.find("product-settings-auto-lock").is_none());
    no_wire(&mut rt, &peer);
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "settings-appearance.rgba",
        "PEAKS_QA_SETTINGS_DIR",
    );

    press(&mut rt, "product-reduce-motion");
    assert!(rt.find("product-motion-pending").is_some());
    let _ = rt.accessibility_action("product-nav-accounts", rune::rune_a11y::Action::Click, None);
    rt.step_headless(0.017);
    assert!(rt.find("product-settings-content").is_some());
    let _ = rt.accessibility_action(
        "product-settings-privacy",
        rune::rune_a11y::Action::Click,
        None,
    );
    rt.step_headless(0.017);
    assert!(rt.find("product-reduce-motion").is_some());
    assert!(rt.find("product-settings-auto-lock").is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"reduceMotion":true}));
        let mut reply = preferences();
        reply["settings"]["reduceMotion"] = json!(true);
        reply["settings"]["autoLockMinutes"] = json!(60);
        reply
    });
    press(&mut rt, "product-settings-privacy");
    // A preference ACK cannot substitute other settings from a different receipt.
    assert_eq!(name(&rt, "product-settings-auto-lock"), "15 minutes");
    no_wire(&mut rt, &peer);
    press(&mut rt, "product-settings-appearance");
    press(&mut rt, "product-back");
    press(&mut rt, "product-settings");
    assert!(rt.find("product-settings-auto-lock").is_some());
    assert!(rt.find("product-reduce-motion").is_none());
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-settings-content").is_none());
    no_wire(&mut rt, &peer);
}

#[test]
fn settings_layout_adapts_without_imaginary_values() {
    let (gate, worker, peer) = pair();
    let mut rt = runtime_at(gate, (800., 680.));
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut reply = preferences();
        reply["settings"]["autoLockMinutes"] = json!("malformed");
        reply["settings"]["clipboardClearSeconds"] = json!(999999);
        reply
    });
    press(&mut rt, "product-settings");
    assert!(rt.find("product-sidebar-toggle").is_none());
    assert_eq!(
        name(&rt, "product-settings-auto-lock"),
        "Non renseign\u{E9}"
    );
    assert_eq!(
        name(&rt, "product-settings-clipboard"),
        "Non renseign\u{E9}"
    );
    assert!(rt.find("product-settings-updates").is_some());
    let tree = rt.accessibility_json();
    let b = keyed(&tree, "product-settings-updates").unwrap()["bounds"]
        .as_array()
        .unwrap();
    let x = b[0].as_f64().unwrap();
    let w = b[2].as_f64().unwrap();
    assert!(x >= 0. && w > 0. && x + w <= 800.);
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "settings-compact.rgba",
        "PEAKS_QA_SETTINGS_DIR",
    );
    press(&mut rt, "product-settings-updates");
    assert_eq!(
        name(&rt, "product-settings-software-updates"),
        "Non raccord\u{E9}"
    );
    assert!(rt.find("product-settings-auto-lock").is_none());
    no_wire(&mut rt, &peer);
}

#[cfg(feature="daily")]
#[test]
fn daily_timeout_and_motion_controls_keep_the_selected_settings_section(){
    let (gate,worker,peer)=pair();
    let mut rt=runtime_at(ProductGate::default(), (1080.,680.));
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|preferences());
    press(&mut rt,"product-settings");
    press(&mut rt,"idle-60");
    let mut reply=preferences();
    reply["settings"]["autoLockMinutes"]=json!(60);
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"settings");
        assert_eq!(wire["payload"],json!({"autoLockMinutes":60}));
        reply.clone()
    });
    assert!(keyed(&rt.accessibility_json(),"idle-60").unwrap().to_string().contains("checked"));
    assert!(rt.find("idle-60").is_some());
    capture::capture_in(&mut rt,"product-reader-root","daily-settings.rgba","PEAKS_HISTORY_CAPTURE");
    press(&mut rt,"product-settings-appearance");
    press(&mut rt,"product-reduce-motion");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"settings");
        assert_eq!(wire["payload"],json!({"reduceMotion":true}));
        reply["settings"]["reduceMotion"]=json!(true);
        reply
    });
    assert!(rt.find("product-reduce-motion").is_some());
}

#[test]
#[cfg(feature="daily")]
fn daily_streamer_aliases_allow_privacy_preferences_and_reject_identifying_rows(){
    let (gate,worker,peer)=pair();
    let mut rt=runtime_at(ProductGate::default(),(1080.,680.));
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt,&worker,&peer,false);
    press(&mut rt,"product-settings");
    press(&mut rt,"product-settings-streamer");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["payload"],json!({"streamerMode":true}));
        let mut a=owned(A);
        a.as_object_mut().unwrap().remove("riotId");
        a.as_object_mut().unwrap().remove("accountIcon");
        a["nickname"]=json!("Joueur 1");
        let mut r=state(false,vec![a],Some(A),true);
        r["followed"]=json!([]);
        r["searchHistory"]=json!([]);
        r["dailyAliases"]=json!(true);
        r
    });
    assert!(rt.find("product-settings-streamer").is_some());
    assert!(rt.accessibility_json().to_string().contains("Joueur 1"));
    press(&mut rt,"product-settings-diagnostics");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["payload"],json!({"shareDiagnostics":true}));
        let mut v=state(false,vec![owned(A)],Some(A),true);
        v["dailyAliases"]=json!(true);
        v["accounts"][0]["riotId"]=json!("PrivacyCanary#TEST");
        v["followed"]=json!([]);
        v["searchHistory"]=json!([]);
        v
    });
    assert!(!rt.accessibility_json().to_string().contains("PrivacyCanary"));
    assert!(rt.find("product-accounts").is_none());
}
