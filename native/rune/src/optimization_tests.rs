use super::*;

fn capture(rt: &mut Runtime<ReadSurface>, name: &str) {
    if let Some(dir) = std::env::var_os("PEAKS_OPTIMIZATION_CAPTURES") {
        for _ in 0..30 {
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

fn settings(profile: Value, status: &str, sync: bool) -> Value {
    let mut snap = state(
        false,
        vec![
            json!({"id":A,"owned":true,"riotId":"Aspen#NA1"}),
            json!({"id":B,"owned":true,"riotId":"Harbor#NA1"}),
        ],
        Some(A),
        false,
    );
    snap["optimization"] = json!({"revision":"0123456789abcdef0123456789abcdef","sync":sync,"profiles":[profile,null],"status":status,"applied":1});
    snap
}

#[test]
fn optimization_edits_only_publish_on_save_and_reset_on_success() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(ProductGate::default(), Locale::En);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::En);
    rt.step_headless(0.);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-nav-optimization");
    let mut saved = json!({"maxFps":165,"limitFps":1,"reflex":2,"vsync":0,"multithreaded":1});
    crate::optimization_settings::apply_preset(&mut saved, 0);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"valorantOptimization":"read"}));
        settings(saved.clone(), "ready", false)
    });
    if rt.find("optimization-scene-haven").is_none() {
        press(&mut rt, "optimization-scene");
    }
    assert!(rt.find("optimization-scene-haven").is_some());
    capture(&mut rt, "clean");
    press(&mut rt, "optimization-scene");
    assert!(rt.find("optimization-scene-range").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(rt.find("optimization-preview").is_some());
    assert!(rt.find("optimization-comparison").is_none());
    press(&mut rt, "optimization-account");
    assert!(rt.find("optimization-account-1").is_some());
    press(&mut rt, "optimization-account-0");
    press(&mut rt, "optimization-sync");
    assert!(rt.find("optimization-comparison").is_some());
    press(&mut rt, "optimization-sync");
    assert!(rt.find("optimization-comparison").is_none());
    let (x, y) = rt.find("optimization-preset").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 335., y);
    rt.step_headless(0.017);
    rt.pointer_up(x + 335., y);
    rt.step_headless(0.017);
    assert!(rt.find("optimization-comparison").is_some());
    assert!(rt.find("optimization-scene-range").is_some());
    capture(&mut rt, "compare");
    press(&mut rt, "optimization-scene");
    assert!(rt.find("optimization-comparison").is_some());
    capture(&mut rt, "haven");
    press(&mut rt, "optimization-discard");
    assert!(rt.find("optimization-comparison").is_none());
    rt.set_viewport((1440., 900.), 1.);
    rt.step_headless(0.017);
    press(&mut rt, "optimization-preset-4");
    press(&mut rt, "optimization-sync");
    assert!(rt.find("optimization-scene-haven").is_some());
    capture(&mut rt, "wide-haven");
    press(&mut rt, "optimization-scene");
    capture(&mut rt, "wide");
    press(&mut rt, "optimization-advanced");
    rt.step_headless(0.017);
    capture(&mut rt, "advanced");
    assert!(rt.find("optimization-scene-range").is_some());
    assert!(rt.find("optimization-comparison").is_some());
    press(&mut rt, "optimization-material-1");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "optimization-save");
    receive(&mut rt, &worker, &peer, |wire| {
        let p = &wire["payload"];
        assert_eq!(p["accountId"], A);
        assert_eq!(p["valorantOptimization"]["sync"], true);
        crate::optimization_settings::apply_preset(&mut saved, 4);
        saved["material"] = json!(1);
        assert_eq!(p["valorantOptimization"]["values"], saved);
        settings(Value::Null, "running", false)
    });
    assert!(rt.find("optimization-discard").is_some());
    press(&mut rt, "optimization-save");
    receive(&mut rt, &worker, &peer, |_| {
        settings(saved.clone(), "saved", true)
    });
    assert!(rt.find("optimization-discard").is_none());
    rt.update(|_, tx| {
        tx.scroll_to_instant("optimization-scroll", 0., 0.);
    });
    rt.step_headless(0.017);
    assert!(rt.find("optimization-comparison").is_none());
    assert!(rt.find("optimization-preview").is_some());
    press(&mut rt, "product-nav-accounts");
    assert!(rt.find("optimization-page").is_none());
}

#[test]
fn optimization_missing_profiles_and_manual_edits_are_account_scoped() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(ProductGate::default(), Locale::Fr);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-nav-optimization");
    receive(&mut rt, &worker, &peer, |_| {
        settings(Value::Null, "ready", false)
    });
    assert!(rt.find("optimization-preview").is_some());
    assert!(rt.find("optimization-comparison").is_none());
    assert!(rt.find("optimization-preset").is_none());
    press(&mut rt, "optimization-reload");
    receive(&mut rt, &worker, &peer, |_| {
        let mut data = settings(json!({"material":2}), "ready", false);
        data["optimization"]["profiles"][1] =
            json!({"material":1,"texture":1,"detail":0,"limitFps":0});
        data
    });
    press(&mut rt, "optimization-account");
    press(&mut rt, "optimization-account-1");
    capture(&mut rt, "french");
    press(&mut rt, "optimization-advanced");
    rt.update(|_, tx| {
        tx.scroll_to_instant("optimization-scroll", 0., 100000.);
    });
    rt.step_headless(0.017);
    capture(&mut rt, "limits");
    press(&mut rt, "optimization-limitFps-1");
    assert!(rt.find("optimization-comparison").is_some());
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "optimization-undo-limitFps");
    assert!(rt.find("optimization-comparison").is_none());
    press(&mut rt, "optimization-limitFps-1");
    press(&mut rt, "optimization-limitFps-0");
    assert!(rt.find("optimization-comparison").is_none());
    press(&mut rt, "optimization-limitBatteryFps-0");
    press(&mut rt, "optimization-save");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"]["accountId"], B);
        assert_eq!(
            wire["payload"]["valorantOptimization"]["values"],
            json!({"limitBatteryFps":0})
        );
        settings(Value::Null, "stale", false)
    });
    assert!(rt.find("optimization-comparison").is_some());
    press(&mut rt, "optimization-discard");
    assert!(rt.find("optimization-comparison").is_none());
}

#[test]
fn one_time_windows_fixes_preserve_the_graphics_draft(){
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt,&worker,&peer,false);
    press(&mut rt,"product-nav-optimization");
    let mut profile=json!({"vsync":0,"limitFps":0});
    crate::optimization_settings::apply_preset(&mut profile,0);
    receive(&mut rt,&worker,&peer,|_|{
        let mut v=settings(profile.clone(),"ready",false);
        v["optimization"]["windows"]=json!(["valorant","league","gameMode","capture","unknown"]);
        v
    });
    press(&mut rt,"optimization-sync");
    rt.update(|_,tx|tx.scroll_to_instant("optimization-scroll",0.,100000.));
    rt.step_headless(0.017);
    capture(&mut rt,"windows-fixes");
    assert!(rt.find("optimization-windows-unknown").is_none());
    press(&mut rt,"optimization-windows-valorant");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["payload"]["valorantOptimization"]["windows"],"valorant");
        let mut v=settings(profile.clone(),"ready",false);
        v["optimization"]["windowsOnly"]=json!(true);
        v["optimization"]["windows"]=json!(["league"]);
        v
    });
    assert!(rt.find("optimization-windows-valorant").is_none());
    assert!(rt.find("optimization-windows-league").is_some());
    assert!(rt.find("optimization-comparison").is_some());
}
