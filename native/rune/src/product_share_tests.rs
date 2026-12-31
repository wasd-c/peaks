//! Actual product share UI via fake, explicitly correlated report peer.
//! No external files, native save dialog, OS clipboard, networking or user profile.
use super::*;
use rune::{Key, KeyEvent};
use std::time::{Duration, Instant};
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

const OPEN: &str = "product-share-open";
const DIALOG: &str = "product-share-dialog";
const IMAGE: &str = "product-share-image";
const CLOSE: &str = "product-share-close";

fn until(rt: &mut Runtime<ReadSurface>, key: &str) {
    let deadline = Instant::now() + WAIT;
    while rt.find(key).is_none() {
        assert!(Instant::now() < deadline, "missing {key}");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
}

fn prepare_report(rt: &mut Runtime<ReadSurface>, worker: &ProductWorker, peer: &Peer) {
    start(rt, worker, peer, false);
    press(rt, "product-account-0");
    receive(rt, worker, peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"], json!({"accountId":A}));
        archive_fixture(1)
    });
    receive(rt, worker, peer, |wire| {
        assert_eq!(wire["command"], "account_match");
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchIds":["reader-archive-0"]})
        );
        json!([archived("reader-archive-0")])
    });
    press(rt, "product-report-0");
    receive(rt, worker, peer, |wire| {
        assert_eq!(wire["command"], "account_match");
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"reader-archive-0"})
        );
        let mut data = archived("reader-archive-0");
        data["teams"] = json!([
            {"won":true,"score":13,"players":[
                {"self":true,"riotId":"share-self-secret-canary","puuid":"share-puuid-canary",
                 "agent":"Omen","stats":{"kills":24,"deaths":13,"assists":6,"roundsPlayed":21,
                 "combatScore":6678,"damage":4977}},
                {"riotId":"share-teammate-canary","hidden":true,"agent":"Veto",
                 "stats":{"kills":987654}}
            ]},
            {"won":false,"score":8,"players":[{"riotId":"share-opponent-canary","agent":"Jett",
                "stats":{"kills":876543}}]}
        ]);
        data
    });
    until(rt, "product-recap-open");
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

fn assert_modal_is_local_and_anonymous(rt: &mut Runtime<ReadSurface>) {
    let tree = rt.accessibility_json();
    let dialog = keyed(&tree, DIALOG).expect("share modal");
    assert_eq!(dialog["role"], "dialog");
    assert!(
        dialog["states"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "modal")
    );
    assert!(keyed(dialog, IMAGE).is_some());
    let text = tree.to_string();
    for marker in [
        A,
        "reader-archive-0",
        "share-self-secret-canary",
        "share-puuid-canary",
        "share-teammate-canary",
        "share-opponent-canary",
        "987654",
        "876543",
        "Veto",
    ] {
        assert!(!text.contains(marker), "share exposed {marker}");
    }
    for key in [
        "product-account-0",
        "product-lock-vault",
        "product-recap-full-report",
        "product-share-copy",
        "product-share-send",
    ] {
        assert!(keyed(&tree, key).is_none(), "{key}: exposed scope");
    }
    #[cfg(not(all(windows, feature = "product-poster-export")))]
    assert!(keyed(&tree, "product-share-save").is_none());
    #[cfg(all(windows, feature = "product-poster-export"))]
    {
        let save = keyed(dialog, "product-share-save").expect("visible save action");
        let a = &save["bounds"];
        let d = &dialog["bounds"];
        let (x, y, w, h) = (
            a[0].as_f64().unwrap(),
            a[1].as_f64().unwrap(),
            a[2].as_f64().unwrap(),
            a[3].as_f64().unwrap(),
        );
        assert!(x >= d[0].as_f64().unwrap() && y >= d[1].as_f64().unwrap());
        assert!(
            x + w <= d[0].as_f64().unwrap() + d[2].as_f64().unwrap()
                && y + h <= d[1].as_f64().unwrap() + d[3].as_f64().unwrap()
        );
        assert!(
            x + w <= 1080. && y + h <= 680.,
            "save action clipped at 1080×680"
        );
    }
    assert!(rt.file_dialog().is_none(), "must not open an OS chooser");
    // Active image should be visually nonempty, not a label claiming a raster exists.
    let pixels = rt
        .capture_subtree_pixels(IMAGE)
        .expect("share subtree pixels");
    pixels
        .with_rgba(|w, h, bytes| {
            assert!(w >= 200 && h >= 110, "{w}x{h}");
            assert_eq!(bytes.len(), (w * h * 4) as usize);
            let first = bytes.chunks_exact(4).next().unwrap();
            assert!(
                bytes.chunks_exact(4).any(|p| p != first),
                "blank export preview"
            );
        })
        .unwrap();
}

#[test]
fn product_share_preview_is_anonymous_local_only_and_restores_recap_focus() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    assert!(rt.find(OPEN).is_none());
    prepare_report(&mut rt, &worker, &peer);
    press(&mut rt, "product-recap-open");
    until(&mut rt, OPEN);
    press(&mut rt, OPEN);
    until(&mut rt, IMAGE);
    assert_modal_is_local_and_anonymous(&mut rt);
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-share-preview.rgba",
        "PEAKS_QA_SHARE_DIR",
    );
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());

    press(&mut rt, CLOSE);
    assert!(rt.find(DIALOG).is_none());
    assert!(rt.find("product-match-recap").is_some());
    assert!(focussed(&rt.accessibility_json(), OPEN));
    press(&mut rt, OPEN);
    until(&mut rt, IMAGE);
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find(DIALOG).is_none());
    assert!(rt.find("product-match-recap").is_some());
    assert!(focussed(&rt.accessibility_json(), OPEN));
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-recap-full-report");
    assert!(rt.find("product-match-recap").is_none());
    assert!(rt.find("product-report-player-1").is_some());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_share_preview_never_resurrects_after_privacy_or_revocation() {
    for private in [true, false] {
        let (gate, worker, peer) = pair();
        let mut rt = new_runtime(gate, Locale::Fr);
        prepare_report(&mut rt, &worker, &peer);
        press(&mut rt, "product-recap-open");
        press(&mut rt, OPEN);
        // Some surfaces may render synchronously or after a frame. Revoke
        // immediately, then keep stepping to detect a late capture callback.
        if private {
            rt.update(|s, _| s.set_private(true));
        } else {
            rt.update(|s, _| s.revoked());
        }
        for _ in 0..36 {
            thread::sleep(Duration::from_millis(2));
            rt.step_headless(0.017);
            for key in [DIALOG, IMAGE, OPEN, "product-match-recap"] {
                assert!(rt.find(key).is_none(), "stale {key} reappeared");
            }
        }
        assert!(peer.requests.try_recv().is_err());
        assert!(rt.state.take_job().is_none());
    }
}

#[cfg(all(windows, feature = "product-poster-export"))]
#[test]
fn product_share_opt_in_native_save_chooses_new_png_cancel_no_overwrite_and_invalidates() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    prepare_report(&mut rt, &worker, &peer);
    press(&mut rt, "product-recap-open");
    press(&mut rt, OPEN);
    until(&mut rt, IMAGE);
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "peaks-share-fixture-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let target = dir.join("anon.png");
    let refused = dir.join("wrong.txt");
    let stale = dir.join("stale.png");
    let save = "product-share-save";
    let status = "product-share-save-status";
    let click = |rt: &mut Runtime<ReadSurface>| {
        press(rt, save);
        let (kind, options) = rt.file_dialog().expect("explicit save picker");
        assert_eq!(kind, rune::FileDialogKind::Save);
        assert!(!options.add_to_recent);
        assert_eq!(options.file_name.as_deref(), Some("peaks-match.png"));
    };
    click(&mut rt);
    assert!(!target.exists());
    rt.resolve_file_dialog(None).unwrap();
    rt.step_headless(0.017);
    assert!(!target.exists());
    assert!(
        keyed(&rt.accessibility_json(), status)
            .unwrap()
            .to_string()
            .contains("annul")
    );
    click(&mut rt);
    rt.resolve_file_dialog(Some(target.clone())).unwrap();
    rt.step_headless(0.017);
    let png = fs::read(&target).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(&png[16..24], &[0, 0, 4, 176, 0, 0, 2, 163]);
    assert!(
        keyed(&rt.accessibility_json(), status)
            .unwrap()
            .to_string()
            .contains("PNG enregistr")
    );
    click(&mut rt);
    rt.resolve_file_dialog(Some(target.clone())).unwrap();
    rt.step_headless(0.017);
    assert_eq!(fs::read(&target).unwrap(), png);
    assert!(
        keyed(&rt.accessibility_json(), status)
            .unwrap()
            .to_string()
            .contains("existe")
    );
    click(&mut rt);
    rt.resolve_file_dialog(Some(refused.clone())).unwrap();
    rt.step_headless(0.017);
    assert!(!refused.exists());
    click(&mut rt);
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    if rt.file_dialog().is_some() {
        rt.resolve_file_dialog(Some(stale.clone())).unwrap();
    }
    rt.step_headless(0.017);
    assert!(!stale.exists());
    assert!(rt.find(DIALOG).is_none());
    assert!(peer.requests.try_recv().is_err());
    assert!(rt.state.take_job().is_none());
    fs::remove_file(target).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[path = "../qa/button_contrast.rs"]
mod report_button_contrast;

#[test]
fn french_product_recap_and_share_footer_controls_remain_contrasting_at_1072() {
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(gate,Locale::Fr);
    rt.set_viewport((1072.,700.),1.);
    rt.set_system_reduced_motion(true);
    rt.step_headless(0.);
    prepare_report(&mut rt,&worker,&peer);
    press(&mut rt,"product-recap-open");until(&mut rt,OPEN);
    assert_hover_contrast(&mut rt,"product-recap-full-report",true);
    assert_hover_contrast(&mut rt,OPEN,false);
    press(&mut rt,OPEN);until(&mut rt,IMAGE);
    #[cfg(all(windows,feature="product-poster-export"))]
    {
        assert_hover_contrast(&mut rt,"product-share-save",true);
        let (b,_)=rt.presented("product-share-save").unwrap();
        assert!(b[0]>=0. && b[1]>=0. && b[0]+b[2]<=1072. && b[1]+b[3]<=700.,"save clipped: {b:?}");
        assert!(rt.file_dialog().is_none());
    }
    assert_hover_contrast(&mut rt,CLOSE,false);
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
