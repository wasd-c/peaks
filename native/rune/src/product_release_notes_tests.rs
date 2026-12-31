use super::*;
use rune::{Key, KeyEvent};
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

fn snapshot(rt: &mut Runtime<ReadSurface>, file: &'static str) {
    capture::capture_in(
        rt,
        "product-reader-root",
        file,
        "PEAKS_QA_RELEASE_NOTES_DIR",
    );
}

#[test]
fn product_historical_notes_use_real_source_content_and_modal_focus_without_release_side_effects() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    assert!(rt.find("product-release-notes").is_none());
    press(&mut rt, "product-settings");
    press(&mut rt, "product-release-notes");
    let tree = rt.accessibility_json();
    let dialog = keyed(&tree, "product-release-notes-dialog").expect("notes dialog");
    assert_eq!(dialog["name"], "Notes de version");
    assert_eq!(
        keyed(&tree, "reference-notes-version").unwrap()["name"],
        "Archive Electron 0.7.4"
    );
    assert!(keyed(&tree, "reference-notes-summary").is_some());
    assert!(keyed(&tree, "reference-note-added-0").is_some());
    assert!(
        keyed(&tree, "product-settings-privacy").is_none(),
        "modal must hide background accessibility"
    );
    assert!(focussed(&tree, "product-release-notes-dismiss"));
    let star = keyed(dialog, "product-release-notes-star").unwrap();
    assert_eq!(star["role"], "link");
    assert_eq!(star["name"], "Donner une étoile sur GitHub");
    assert!(rt.take_url_requests().is_empty());
    snapshot(&mut rt, "product-release-notes.rgba");

    let (x, y) = rt.find("product-release-notes-star").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.step_headless(0.017);
    assert_eq!(rt.take_url_requests(), ["https://github.com/wasd-c/peaks"]);
    assert!(rt.find("product-release-notes-dialog").is_some());

    // Closing a historical read-only reference cannot ack an updater,
    // modify a preference or dispatch a bridge operation.
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find("product-release-notes-dialog").is_none());
    assert!(focussed(&rt.accessibility_json(), "product-release-notes"));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());

    press(&mut rt, "product-release-notes");
    press(&mut rt, "product-release-notes-close");
    assert!(rt.find("product-release-notes-dialog").is_none());
    press(&mut rt, "product-release-notes");
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-release-notes-dialog").is_none());
    assert!(rt.find("product-private").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn short_window_scrolls_the_notes_but_keeps_both_actions_in_place() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    rt.set_viewport((800., 480.), 1.);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-settings");
    press(&mut rt, "product-release-notes");
    let actions = ["product-release-notes-star", "product-release-notes-close"];
    let positions = actions.map(|key| rt.find(key).unwrap());
    assert!(positions.iter().all(|(_, y)| *y < 480.));
    rt.key(KeyEvent::from(Key::Tab));
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::End));
    for _ in 0..24 {
        rt.step_headless(0.017);
    }
    snapshot(&mut rt, "notes-short.rgba");
    let tree = rt.accessibility_json();
    let scroll = &keyed(&tree, "product-release-notes-scroll").unwrap()["scroll"];
    assert!(scroll[1].as_f64().unwrap() > 0., "{scroll:?}");
    assert_eq!(actions.map(|key| rt.find(key).unwrap()), positions);
}

#[test]
fn release_notes_link_is_reachable_by_keyboard_in_each_language() {
    for (locale, title, action, frame) in [
        (
            Locale::En,
            "Release notes",
            "Star Peaks on GitHub",
            "notes-en.rgba",
        ),
        (
            Locale::Fr,
            "Notes de version",
            "Donner une étoile sur GitHub",
            "notes-fr.rgba",
        ),
        (
            Locale::Ko,
            "릴리스 노트",
            "GitHub에서 Peaks에 별 주기",
            "notes-ko.rgba",
        ),
    ] {
        let (gate, worker, peer) = pair();
        #[cfg(not(feature = "daily"))]
        let mut rt = new_runtime(gate, locale);
        #[cfg(feature = "daily")]
        let mut rt = {
            let mut rt = new_runtime(ProductGate::default(), locale);
            rt.state = ReadSurface::new(Reader::dev_read_only(gate), locale);
            rt.step_headless(0.);
            rt
        };
        start(&mut rt, &worker, &peer, false);
        press(&mut rt, "product-settings");
        if locale == Locale::En {
            snapshot(&mut rt, "notes-entry.rgba");
        }
        assert_eq!(
            keyed(&rt.accessibility_json(), "product-release-notes").unwrap()["name"],
            title
        );
        press(&mut rt, "product-release-notes");
        snapshot(&mut rt, frame);
        let tree = rt.accessibility_json();
        let body = keyed(&tree, "product-release-notes-scroll").unwrap();
        assert_eq!(
            body["scroll"][2], 0.,
            "the bundled notes should fit at 1080×680"
        );
        assert!(keyed(body, "reference-note-changed-0").is_some());
        assert_eq!(
            keyed(&tree, "product-release-notes-star").unwrap()["name"],
            action
        );
        for key in ["product-release-notes-scroll", "product-release-notes-star"] {
            rt.key(KeyEvent::from(Key::Tab));
            rt.step_headless(0.017);
            assert!(focussed(&rt.accessibility_json(), key), "{key}");
        }
        if locale == Locale::En {
            snapshot(&mut rt, "notes-focus.rgba");
        }
        rt.key(KeyEvent::from(Key::Enter));
        rt.step_headless(0.017);
        assert_eq!(rt.take_url_requests(), ["https://github.com/wasd-c/peaks"]);
        assert!(rt.find("product-release-notes-dialog").is_some());
        rt.key(KeyEvent::from(Key::Tab));
        rt.step_headless(0.017);
        assert!(focussed(
            &rt.accessibility_json(),
            "product-release-notes-close"
        ));
        assert!(rt.state.take_job().is_none());
        assert!(peer.requests.try_recv().is_err());
    }
}
