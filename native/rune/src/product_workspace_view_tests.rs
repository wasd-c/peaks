use super::*;
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

fn bounds(rt: &Runtime<ReadSurface>, key: &str) -> Vec<f64> {
    keyed(&rt.accessibility_json(), key).expect(key)["bounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect()
}

#[test]
fn shared_workspace_persists_desktop_chrome_and_moves_only_through_existing_routes() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    assert!(rt.find("product-workspace-nav").is_none());
    start(&mut rt, &worker, &peer, false);
    assert_eq!(bounds(&rt, "product-accounts")[..2], [248., 76.]);
    assert!(rt.find("product-open-search").is_none());
    assert!(rt.find("product-nav-search-unavailable").is_some());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "workspace-account.rgba",
        "PEAKS_QA_WORKSPACE_DIR",
    );

    // Same visible shell across Settings and Watchlist rather than four footer route buttons.
    press(&mut rt, "product-settings");
    assert_eq!(bounds(&rt, "product-settings-content")[..2], [248., 76.]);
    press(&mut rt, "product-open-watchlist");
    assert!(rt.find("product-watchlist").is_some());
    assert!(rt.find("product-settings-content").is_none());
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "product-nav-accounts");
    assert!(rt.find("product-accounts").is_some());

    // Real collapse control, local presentation state only.
    press(&mut rt, "product-sidebar-toggle");
    assert_eq!(bounds(&rt, "product-accounts")[..2], [80., 76.]);
    press(&mut rt, "product-settings");
    assert_eq!(bounds(&rt, "product-settings-content")[..2], [80., 76.]);
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "workspace-collapsed.rgba",
        "PEAKS_QA_WORKSPACE_DIR",
    );
    press(&mut rt, "product-sidebar-toggle");
    assert_eq!(bounds(&rt, "product-settings-content")[..2], [248., 76.]);
    assert!(peer.requests.try_recv().is_err());

    // Privacy mounts the pre-existing non-authenticated surface and removes chrome.
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-workspace-nav").is_none());
    assert!(rt.find("product-sidebar-toggle").is_none());
    assert!(rt.find("product-private").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[cfg(windows)]
#[test]
fn layout_preferences_are_real_ui_choices_and_only_persist_the_two_modes() {
    use crate::product_ui_preferences::LayoutPreference;
    use std::{fs,path::Path,sync::atomic::{AtomicU64,Ordering}};
    static NEXT:AtomicU64=AtomicU64::new(0);
    // Synthetic lab under worktree; not a user profile or installed app.
    let target=Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let lab=target.join(format!("product-layout-ui-test-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
    fs::create_dir(&lab).unwrap();
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(gate,Locale::Fr);
    rt.state.attach_layout_preference(LayoutPreference::open(Some(&lab)));
    start(&mut rt,&worker,&peer,false);
    assert!(rt.find("product-accounts-carousel").is_none());
    press(&mut rt,"product-account-carousel-mode");
    assert!(rt.find("product-accounts-carousel").is_some());
    press(&mut rt,"product-sidebar-toggle");
    assert_eq!(bounds(&rt,"product-accounts")[..2],[80.,76.]);
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt,"product-settings");
    press(&mut rt,"product-settings-appearance");
    let tree=rt.accessibility_json().to_string();
    assert!(tree.contains("Carrousel")&&tree.contains("Enregistré sur cet appareil."));
    press(&mut rt,"product-nav-accounts");
    let pref=LayoutPreference::open(Some(&lab));
    assert!(pref.saved());
    assert!(pref.layout().sidebar_collapsed);
    assert_eq!(pref.layout().accounts, crate::product_read_view::AccountLayout::Carousel);
    assert!(peer.requests.try_recv().is_err());
    // Refresh discards the old receipt-local selection but does not wipe the
    // non-identity view preference. The new snapshot supplies the first card.
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|wire|{assert_eq!(wire["command"],"state");state(false,vec![owned(B)],Some(B),false)});
    assert!(rt.find("product-accounts-carousel").is_some());
    assert_eq!(bounds(&rt,"product-carousel-card-0")[3],366.);
    // New Reader instance restores modes with its own separate receipt.
    let (gate2,worker2,peer2)=pair();let mut again=new_runtime(gate2,Locale::Fr);
    again.state.attach_layout_preference(LayoutPreference::open(Some(&lab)));
    start(&mut again,&worker2,&peer2,false);
    assert!(again.find("product-accounts-carousel").is_some());
    assert_eq!(bounds(&again,"product-accounts")[..2],[80.,76.]);
    // Ctrl+B is a mounted-workspace-only command, no global key hook.
    again.update(|_,tx|tx.focus_when_shown_in("product-reader-root","product-sidebar-toggle",true));again.step_headless(0.017);
    again.key(rune::KeyEvent{key:rune::Key::Command('b'),mods:rune::Mods::CMD});again.step_headless(0.017);
    assert_eq!(bounds(&again,"product-accounts")[..2],[248.,76.]);
    assert!(peer2.requests.try_recv().is_err());
    press(&mut again,"product-account-grid-mode");
    assert!(again.find("product-accounts-carousel").is_none());
    again.update(|s,_|s.set_private(true));again.step_headless(0.017);
    again.key(rune::KeyEvent{key:rune::Key::Command('b'),mods:rune::Mods::CMD});again.step_headless(0.017);
    assert!(!LayoutPreference::open(Some(&lab)).layout().sidebar_collapsed);
    assert!(again.find("product-workspace-nav").is_none());
    assert!(peer2.requests.try_recv().is_err());
    drop(again);drop(rt);
    // Remove only verified exact fixture directories, no recursive delete.
    let root=lab.join("PeaksRuneLayout");
    let entries=fs::read_dir(&root).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert_eq!(entries.len(),1);
    assert_eq!(entries[0].file_name().to_string_lossy(),"layout-v1-0000000000000004-open-portraits");
    fs::remove_dir(entries[0].path()).unwrap();fs::remove_dir(root).unwrap();fs::remove_dir(lab).unwrap();
}

#[test]
fn product_command_palette_routes_locally_with_capabilities_and_modal_focus() {
    use rune::{Key, KeyEvent, Mods};
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(gate,Locale::Fr);
    assert!(rt.find("product-command-trigger").is_none());
    start(&mut rt,&worker,&peer,false);
    assert!(rt.find("product-command-trigger").is_some());
    press(&mut rt,"product-command-trigger");
    let tree=rt.accessibility_json();
    assert!(keyed(&tree,"product-command-dialog").is_some());
    assert!(focussed(&tree,"product-command-query"));
    assert!(keyed(&tree,"product-nav-accounts").is_none());
    assert!(rt.find("product-command-search").is_none(),"search capability unavailable");
    assert!(rt.find("product-command-settings").is_some());
    assert!(rt.find("product-command-accounts").is_some());
    capture::capture_in(&mut rt,"product-reader-root","product-command-palette.rgba","PEAKS_QA_WORKSPACE_DIR");
    rt.key(KeyEvent::from(Key::Text("Param".into())));rt.step_headless(0.017);
    assert!(rt.find("product-command-accounts").is_none());
    assert!(rt.find("product-command-settings").is_some());
    rt.key(KeyEvent::from(Key::Enter));rt.step_headless(0.017);
    assert!(rt.find("product-command-dialog").is_none());
    assert!(rt.find("product-settings-content").is_some());
    rt.update(|_,tx|tx.focus_when_shown_in("product-reader-root","product-command-trigger",true));rt.step_headless(0.017);
    rt.key(KeyEvent{key:Key::Command('k'),mods:Mods::CMD});rt.step_headless(0.017);
    assert!(rt.find("product-command-dialog").is_some());
    assert!(rt.find("product-command-accounts").is_some(),"query cleared");
    rt.key(KeyEvent::from(Key::Escape));rt.step_headless(0.017);
    assert!(rt.find("product-command-dialog").is_none());
    assert!(focussed(&rt.accessibility_json(),"product-command-trigger"));
    press(&mut rt,"product-release-notes");
    rt.key(KeyEvent{key:Key::Command('k'),mods:Mods::CMD});rt.step_headless(0.017);
    assert!(rt.find("product-command-dialog").is_none());
    assert!(rt.find("product-release-notes-dialog").is_some());
    press(&mut rt,"product-release-notes-close");
    press(&mut rt,"product-command-trigger");
    rt.key(KeyEvent::from(Key::Text("secret-fixture".into())));rt.step_headless(0.017);
    assert!(rt.find("product-command-settings").is_none());
    rt.update(|s,_|s.set_private(true));rt.step_headless(0.017);
    assert!(rt.find("product-command-dialog").is_none());
    assert!(rt.find("product-command-trigger").is_none());
    assert!(!rt.accessibility_json().to_string().contains("secret-fixture"));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}
