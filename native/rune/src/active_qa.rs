//! Opt-in instrumentation for the synthetic Windows preview only.
//! Normal runs never open a trace or start a script.

use crate::{Route, Shell, live_preview::Scene};
use rune::App;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

const CASES: &str = include_str!("../fixtures/active-rune-bench.json");

pub(crate) fn requested() -> bool {
    matches!(
        std::env::var("PEAKS_QA_NATIVE_ACTIVE").as_deref(),
        Ok("1" | "transactions")
    )
}

fn verified_fixture_root() -> Result<PathBuf, String> {
    let dir = std::env::current_dir().map_err(|e| e.to_string())?;
    if std::env::var("PEAKS_DEMO").as_deref() != Ok("1")
        || !dir
            .file_name()
            .and_then(|p| p.to_str())
            .is_some_and(|p| p.starts_with("perf-active-run-"))
    {
        return Err("benchmark requires a fresh synthetic working directory".into());
    }
    for (variable, name) in [
        ("APPDATA", "roaming"),
        ("LOCALAPPDATA", "local"),
        ("TEMP", "temp"),
    ] {
        let expected = dir.join(name).canonicalize().map_err(|e| e.to_string())?;
        let actual = std::env::var_os(variable)
            .map(PathBuf::from)
            .and_then(|p| p.canonicalize().ok());
        if actual.as_deref() != Some(expected.as_path())
            || !expected.starts_with(&dir.canonicalize().map_err(|e| e.to_string())?)
        {
            return Err(format!("benchmark directory mismatch: {variable}"));
        }
    }
    Ok(dir)
}
fn arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

pub(crate) fn run(app: App<Shell>) -> Result<(), String> {
    let dir = verified_fixture_root()?;
    let input = dir.join("active-fixture.json");
    let summary = dir.join("frame-timing.json");
    let trace = dir.join("native-trace.jsonl");
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&input)
        .map_err(|e| e.to_string())?;
    f.write_all(CASES.as_bytes()).map_err(|e| e.to_string())?;
    drop(f);
    if summary.exists() || trace.exists() {
        return Err("benchmark results already exist".into());
    }
    let app = crate::perf_frames::attach(app, summary);
    if std::env::var("PEAKS_QA_NATIVE_ACTIVE").as_deref() == Ok("transactions") {
        return transactions(app, &dir);
    }
    app.args([
        "--native".to_owned(),
        "--size".into(),
        "1080x680".into(),
        "--scale".into(),
        "1".into(),
        "--window-script".into(),
        arg(&input),
        "--trace".into(),
        arg(&trace),
    ])
    .try_run()
}

// Native state work on the same event loop in both renderers. No injected OS
// events: these numbers are handler-to-drawn/present, not click-to-photon.
fn transactions(app: App<Shell>, dir: &Path) -> Result<(), String> {
    use serde_json::json;
    use std::{
        sync::{Arc, Mutex, mpsc},
        thread,
        time::Duration,
    };
    let handle = app.handle();
    let seen = Arc::new(Mutex::new(Vec::<(bool, f64)>::new()));
    let track = seen.clone();
    let out = dir.join("transactions.json");
    let bench = app.on_frame_drawn(move |rt| {
        let kind = if rt.state.route == Route::Current {
            Some((false, "live-roster-scroll"))
        } else if rt.state.route == Route::LeagueProfile {
            Some((true, "lol-profile-scroll"))
        } else {
            None
        };
        if let Some((profile, key)) = kind {
            if let Some(offset) = rt.scroll_offset_f64(key) {
                let mut trace = track.lock().unwrap();
                let sample = (profile, offset.1);
                if trace.len() < 2048 && trace.last() != Some(&sample) {
                    trace.push(sample);
                }
            }
        }
    });
    let _runner=thread::Builder::new().name("peaks-fixture-activity".into()).spawn(move || {
        fn turn(handle:&rune::AppHandle<Shell>, label:&str, f:impl FnOnce(&mut Shell,&mut rune::Tx)->(bool,bool)+Send+'static) -> Result<(String,bool),String> {
            let txlabel=label.to_owned();
            let (send,recv)=mpsc::sync_channel(1);
            handle.update_if(move |s,tx| {
                let (changed,valid)=f(s,tx);
                let _=send.send(valid);
                changed
            });
            recv.recv_timeout(Duration::from_secs(3)).map(|valid|(txlabel,valid)).map_err(|_|format!("no application update acknowledgement: {label}"))
        }
        let mut steps=Vec::new();
        let result=(||->Result<(),String>{
            let mut work=|label:&str, f:fn(&mut Shell,&mut rune::Tx)->(bool,bool)| -> Result<(),String> {
                steps.push(turn(&handle,label,f)?);
                thread::sleep(Duration::from_millis(310));
                Ok(())
            };
            thread::sleep(Duration::from_millis(1400));
            for _ in 0..3 {
                work("search-route",|s,_| {s.navigate(Route::Search);(true,s.route==Route::Search)})?;
                work("search-submit",|s,_| {
                    s.search=crate::SearchPhase::Idle;
                    s.query.replace_text("quietly#EUW");
                    s.submit_search();
                    (true,matches!(s.search,crate::SearchPhase::Loading(_)))
                })?;
                work("search-result",|s,_| {
                    (false,matches!(&s.search,crate::SearchPhase::Ready(_,hits) if hits.iter().any(|h|h.name=="quietly#EUW")))
                })?;
                work("current-route",|s,_| {s.navigate(Route::Current);(true,s.route==Route::Current)})?;
                work("valorant-choice",|s,_| {s.select_live(Scene::Valorant);(true,s.live_scene==Scene::Valorant)})?;
                work("valorant-recent",|s,_| {
                    let ok=s.live.as_ref().is_some_and(|g|g.scene==Scene::Valorant);
                    if ok { crate::mark_qa(5); s.live_recent=true; }
                    (ok,ok)
                })?;
                work("league-choice",|s,_| {s.select_live(Scene::League);(true,s.live_scene==Scene::League)})?;
                work("league-scroll-down",|s,tx| {
                    let ok=s.live.as_ref().is_some_and(|g|g.scene==Scene::League);
                    if ok { crate::mark_qa(6); tx.scroll_to_y("live-roster-scroll",220.0); }
                    (ok,ok)
                })?;
                work("league-scroll-up",|s,tx| {
                    let ok=s.live.as_ref().is_some_and(|g|g.scene==Scene::League);
                    if ok { crate::mark_qa(6); tx.scroll_to_y("live-roster-scroll",0.0); }
                    (ok,ok)
                })?;
                work("tft-choice",|s,_| {s.select_live(Scene::Tft);(true,s.live_scene==Scene::Tft)})?;
                work("tft-result",|s,_| (false,s.live.as_ref().is_some_and(|g|g.scene==Scene::Tft)))?;
                work("league-profile",|s,_| {s.navigate(Route::LeagueProfile);(true,s.route==Route::LeagueProfile)})?;
                work("profile-scroll-down",|s,tx| {
                    let ok=s.route==Route::LeagueProfile;
                    if ok { crate::mark_qa(6); tx.scroll_to_y("lol-profile-scroll",330.0); }
                    (ok,ok)
                })?;
                work("profile-scroll-up",|s,tx| {
                    let ok=s.route==Route::LeagueProfile;
                    if ok { crate::mark_qa(6); tx.scroll_to_y("lol-profile-scroll",0.0); }
                    (ok,ok)
                })?;
            }
            Ok(())
        })();
        let offsets=seen.lock().unwrap();
        let report=json!({
          "scope":"Own app transactions, not OS input; on-frame offsets only",
          "steps":steps,"error":result.err(),
          "scrollChanged":offsets.iter().any(|&(profile,y)|profile&&y>0.0),
          "scrollOffsets":&*offsets
        });
        if let Ok(mut f)=std::fs::OpenOptions::new().write(true).create_new(true).open(out) {
            let _=serde_json::to_writer(&mut f,&report);
        }
        handle.quit();
    }).map_err(|e|e.to_string())?;
    let done = bench.args(Vec::<String>::new()).try_run();
    if let Err(ref error) = done {
        let _ = std::fs::write(dir.join("run-error.txt"), error);
    }
    done
}
