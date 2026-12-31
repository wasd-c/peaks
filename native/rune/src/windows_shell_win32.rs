//! Native Rune adapter for a synthetic, opt-in Windows preview.
//!
//! The pinned Rune Jump List API is asynchronous and offers no commit or purge
//! acknowledgement. It may show Quit, but must never persist account names or
//! session handles, not even by accident when the pure policy is reused later.
//! Rune also forwards raw launch args, may take over an unresponsive primary,
//! and does not guarantee a strict vault-owning singleton. Never attach a real
//! account store or bridge to this preview adapter.

use super::{
    APP_ID, Action, Event, Labels, Launch, QUIT_SWITCH, ShellHost, Shortcut, WindowBehavior,
    WindowsShell,
};
use rune::{
    App, AppHandle, CloseResponse, JumpItem, JumpList, Tray, TrayEvent, TrayIcon, TrayItem,
    TraySpec,
};
use std::{
    cell::RefCell,
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Arc,
};

const OPEN: &str = "open";
const QUIT: &str = "quit";
// Benchmark flag only. Keeping the surface warm is still the default until
// memory saved and the time-to-interactive after reopen have both been measured.
const RELEASE_TRAY_GPU: &str = "--peaks-release-tray-gpu";
const MAX_ICON_BYTES: usize = 1024 * 1024;
const MAX_ICON_SIDE: u32 = 2048;

thread_local! {
    static SESSION: RefCell<Option<(WindowsShell, RuneHost)>> = const { RefCell::new(None) };
}

/// Owns the sole Rune app until quit. The caller must not run a real bridge
/// or install an updater. Call on the main thread, before creating any window.
pub fn run_preview<S: 'static>(
    app: App<S>,
    locale: &str,
    behavior: WindowBehavior,
) -> io::Result<()> {
    if rune::is_headless() {
        return app.try_run().map_err(io::Error::other);
    }

    // Only the app's argument hook receives launches; never interpret an
    // unrelated URL or the caller's working directory as a native command.
    rune::url_schemes(std::iter::empty::<&str>());
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let launch = Launch::parse(&args);
    let mut host = RuneHost::new(app.handle());
    let Some(shell) = WindowsShell::launch(&mut host, locale, launch, behavior)? else {
        return Ok(());
    };

    let hidden = host.start_hidden;
    SESSION.with(|slot| {
        *slot.borrow_mut() = Some((shell, host));
    });

    let app = app
        .on_open_args(|_, launch, _| send(Event::Launch(Launch::parse(launch.args()))))
        .on_close_request(|_, _| {
            send(Event::CloseRequested);
            CloseResponse::Defer
        })
        .on_quit(|_, _| send(Event::BeforeQuit));
    let app = if release_tray_gpu(&args) {
        // Rune applies this to Windows hides as well as closing, retaining
        // the app model while discarding its HWND, renderer and swap chain.
        app.release_gpu_when_closed()
    } else {
        app
    };
    let app = if hidden { app.windowless() } else { app };
    let result = app.try_run();

    // Also covers a windowless exit or failed first window; no UI callbacks are needed.
    send(Event::BeforeQuit);
    SESSION.with(|slot| {
        slot.borrow_mut().take();
    });
    rune::release_instance();
    result.map_err(io::Error::other)
}

fn release_tray_gpu(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    args.into_iter().any(|arg| arg.as_ref() == RELEASE_TRAY_GPU)
}

fn enqueue_shell_effect<S: 'static>(app: &AppHandle<S>, effect: impl FnOnce() + Send + 'static) {
    // Shell actions are already delivered by the window-control handles and
    // issue their own wakes when necessary. Do not mark the view state dirty.
    app.update_if(move |_, _| {
        effect();
        false
    });
}

fn send(event: Event) {
    SESSION.with(|slot| {
        if let Some((shell, host)) = slot.borrow_mut().as_mut() {
            shell.event(host, event);
        }
    });
}

struct WindowControls {
    open: Box<dyn Fn()>,
    show: Box<dyn Fn()>,
    hide: Box<dyn Fn()>,
    quit: Box<dyn Fn()>,
    visible: Box<dyn Fn() -> bool>,
    enqueue: Arc<dyn Fn(Event) + Send + Sync>,
}

impl WindowControls {
    fn new<S: 'static>(app: AppHandle<S>) -> Self {
        let open = app.clone();
        let show = app.clone();
        let hide = app.clone();
        let quit = app.clone();
        let visible = app.clone();
        Self {
            open: Box::new(move || open.open()),
            show: Box::new(move || show.show()),
            hide: Box::new(move || hide.hide()),
            quit: Box::new(move || quit.quit()),
            visible: Box::new(move || visible.is_visible()),
            enqueue: Arc::new(move |event| enqueue_shell_effect(&app, move || send(event))),
        }
    }
}

struct RuneHost {
    view: WindowControls,
    tray: Option<Tray>,
    start_hidden: bool,
}

impl RuneHost {
    fn new<S: 'static>(app: AppHandle<S>) -> Self {
        Self {
            view: WindowControls::new(app),
            tray: None,
            start_hidden: false,
        }
    }
}

fn tray_icon() -> Option<TrayIcon> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let icon = dir.join(Path::new("resources/brand/peaks-mark.png"));
    let mut bytes = Vec::new();
    File::open(icon)
        .ok()?
        .take((MAX_ICON_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if !bounded_png(&bytes) {
        return None;
    }
    TrayIcon::from_png_resized(&bytes, 32).ok()
}

fn bounded_png(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_ICON_BYTES || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR")
    {
        return false;
    }
    let side = |start| {
        let field = bytes.get(start..start + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(field))
    };
    (16..=20)
        .step_by(4)
        .all(|offset| side(offset).is_some_and(|n| (1..=MAX_ICON_SIDE).contains(&n)))
}

fn tray_event(event: TrayEvent) -> Option<Event> {
    match event {
        TrayEvent::Activate { .. } => Some(Event::Launch(Launch::Open)),
        TrayEvent::Menu(id) if id == OPEN => Some(Event::Launch(Launch::Open)),
        TrayEvent::Menu(id) if id == QUIT => Some(Event::Launch(Launch::Quit)),
        TrayEvent::HostChanged(shown) => Some(Event::TrayAvailabilityChanged(shown)),
        _ => None,
    }
}

impl ShellHost for RuneHost {
    fn claim_or_forward(&mut self, app_id: &str, launch: &Launch) -> io::Result<bool> {
        if !rune::single_instance(app_id) {
            return Ok(false);
        }
        if matches!(launch, Launch::Quit) {
            rune::release_instance();
            return Ok(false);
        }

        // set_app_id() sets Rune's Linux id; adopt() sets the process AUMID.
        // Do not call register(): it persists notification keys in the registry.
        if rune_notify::adopt(&rune_notify::Identity::new(APP_ID, "Peaks Rune Preview")).is_err() {
            rune::release_instance();
            return Err(io::Error::other(
                "could not set the preview taskbar identity",
            ));
        }
        Ok(true)
    }

    fn install_tray(&mut self, labels: &'static Labels) -> bool {
        let Some(icon) = tray_icon() else {
            return false;
        };
        let queue = self.view.enqueue.clone();
        let spec = TraySpec::new(APP_ID, "Peaks Rune Preview", icon)
            .tooltip("Peaks Rune Preview")
            .menu(vec![
                TrayItem::action(OPEN, labels.open),
                TrayItem::Separator,
                TrayItem::action(QUIT, labels.quit),
            ]);
        self.tray = Tray::new(spec, move |evt| {
            if let Some(event) = tray_event(evt) {
                queue(event);
            }
        })
        .ok();
        self.tray.as_ref().and_then(Tray::host_shown) == Some(true)
    }

    fn remove_tray(&mut self) {
        self.tray.take();
    }

    fn publish(
        &mut self,
        labels: &'static Labels,
        _category: Option<&'static str>,
        accounts: &[Shortcut],
    ) -> bool {
        if !accounts.is_empty() {
            return false;
        }
        rune::set_jump_list(
            JumpList::new()
                .task(JumpItem::new(labels.quit, QUIT_SWITCH).description(labels.quit_description)),
        );
        true // accepted for queueing, not a COM acknowledgement
    }

    fn remove_jump_list(&mut self) {
        rune::set_jump_list(JumpList::new());
    }

    fn window_ready(&self) -> bool {
        // The preview has no background account connection path.
        false
    }

    fn visible_and_focused(&self) -> bool {
        // No real connection or notification is dispatched here.
        false
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::CreateWindow { hidden } => self.start_hidden = hidden,
            Action::ShowOrQueue => (self.view.open)(),
            Action::HideToTray => (self.view.hide)(),
            Action::ShowWithoutFocus if !(self.view.visible)() => (self.view.show)(),
            Action::Quit => (self.view.quit)(),
            Action::ShowWithoutFocus
            | Action::ConnectInBackground(_)
            | Action::NotifyFailure(_) => {}
        }
    }
}

#[cfg(test)]
#[path = "windows_shell_win32_tests.rs"]
mod tests;
