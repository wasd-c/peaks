//! The supervisor owns the vault lease. A secondary launch can request a
//! window action but never supplies command lines or credentials to the UI.
use crate::product_read_view::ReadSurface;
use rune::{
    App, AppHandle, CloseResponse, JumpItem, JumpList, Tray, TrayEvent, TrayIcon, TrayItem,
    TraySpec,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const ID: &str = "local.peaks.desktop.rune";
static AVAILABLE: AtomicBool = AtomicBool::new(false);
static HIDE: AtomicBool = AtomicBool::new(false);
thread_local! {static HANDLE:RefCell<Option<AppHandle<ReadSurface>>>=const{RefCell::new(None)};}

thread_local! {
    static TRAY:RefCell<Option<Tray>>=const{RefCell::new(None)};
    static RECENT:RefCell<Vec<(usize,String,String)>>=const{RefCell::new(Vec::new())};
}

fn choose(handle: &AppHandle<ReadSurface>, token: String) {
    handle.open();
    handle.update_if(move |s, _| s.connect_recent(&token));
}

fn shortcuts(entries: &[(usize, String, String)]) {
    let mut menu = vec![
        TrayItem::action("open", "Ouvrir Peaks Rune"),
        TrayItem::Separator,
    ];
    let mut list = JumpList::new().task(JumpItem::new("Ouvrir Peaks Rune", "--peaks-open"));
    for (n, (_, token, label)) in entries.iter().enumerate() {
        menu.push(TrayItem::action(token.clone(), label.clone()));
        // Windows can retain pinned tasks after exit. Keep names in the volatile tray menu.
        list = list.task(JumpItem::new(
            format!("Compte récent {}", n + 1),
            format!("--peaks-recent={token}"),
        ));
    }
    if !entries.is_empty() {
        menu.push(TrayItem::Separator);
    }
    menu.push(TrayItem::action("quit", "Quitter"));
    TRAY.with(|tray| {
        if let Some(t) = tray.borrow().as_ref() {
            t.set_menu(menu);
        }
    });
    rune::set_jump_list(list.task(JumpItem::new("Quitter", "--peaks-quit")));
}
pub(crate) fn recent(entries: &[(usize, String, String)]) {
    if !HANDLE.with(|h| h.borrow().is_some()) {
        return;
    }
    RECENT.with(|old| {
        if old.borrow().as_slice() != entries {
            *old.borrow_mut() = entries.to_vec();
            shortcuts(entries);
        }
    });
}

pub(crate) fn minimize(enabled: bool) {
    HIDE.store(enabled, Ordering::Release);
}

fn install(handle: AppHandle<ReadSurface>) -> Option<Tray> {
    let icon = TrayIcon::from_png_resized(
        include_bytes!("../../../src/renderer/assets/peaks-mark.png"),
        32,
    )
    .ok()?;
    let spec = TraySpec::new(ID, "Peaks Rune", icon)
        .tooltip("Peaks Rune")
        .menu(vec![
            TrayItem::action("open", "Ouvrir Peaks Rune"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quitter"),
        ]);
    let tray = Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => handle.open(),
        TrayEvent::Menu(id) if id == "open" => handle.open(),
        TrayEvent::Menu(id) if id == "quit" => handle.quit(),
        TrayEvent::Menu(id) if id.len() == 32 => choose(&handle, id),
        TrayEvent::HostChanged(shown) => {
            AVAILABLE.store(shown, Ordering::Release);
            if !shown {
                handle.open();
            }
        }
        _ => {}
    })
    .ok()?;
    AVAILABLE.store(tray.host_shown() == Some(true), Ordering::Release);
    Some(tray)
}

fn hide_on_close(available: bool, preference: bool) -> bool {
    available && preference
}

pub(crate) fn run(app: App<ReadSurface>) {
    let handle = app.handle();
    HANDLE.with(|h| *h.borrow_mut() = Some(handle.clone()));
    let _ = rune_notify::adopt(&rune_notify::Identity::new(ID, "Peaks Rune"));
    TRAY.with(|t| *t.borrow_mut() = install(handle.clone()));
    minimize(std::env::var("PEAKS_RUNE_TRAY").as_deref() == Ok("1"));
    let hidden = AVAILABLE.load(Ordering::Acquire)
        && std::env::var("PEAKS_RUNE_HIDDEN").as_deref() == Ok("1");
    let app = app.on_close_request(|_, _| {
        if hide_on_close(
            AVAILABLE.load(Ordering::Acquire),
            HIDE.load(Ordering::Acquire),
        ) {
            HANDLE.with(|h| {
                if let Some(handle) = h.borrow().as_ref() {
                    handle.hide()
                }
            });
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    });
    if let Some(folder) = std::env::var_os("PEAKS_RUNE_HOME").map(PathBuf::from) {
        shortcuts(&[]);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(400));
                let connect = folder.join("connect-window");
                if connect.metadata().is_ok_and(|m| m.len() == 32)
                    && let Ok(token) = std::fs::read_to_string(&connect)
                    && std::fs::remove_file(&connect).is_ok()
                {
                    choose(&handle, token);
                }
                for (name, quit) in [("show-window", false), ("quit-window", true)] {
                    let path = folder.join(name);
                    if path.is_file() && std::fs::remove_file(path).is_ok() {
                        if quit {
                            handle.quit();
                            return;
                        } else {
                            handle.open();
                        }
                    }
                }
            }
        });
    }
    (if hidden { app.windowless() } else { app }).run();
    recent(&[]);
    TRAY.with(|t| t.borrow_mut().take());
    HANDLE.with(|h| h.borrow_mut().take());
}
#[test]
fn window_close_always_exits_if_tray_is_unavailable() {
    assert!(!hide_on_close(false, true));
    assert!(!hide_on_close(true, false));
    assert!(hide_on_close(true, true));
}
