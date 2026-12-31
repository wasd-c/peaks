//! Windows policy from electron/{main,accountJumpList,windowBehavior}.ts.
//! No OS calls here. Only the primary owns a tray and publishes shortcuts.

use std::{ffi::OsStr, io};

#[cfg(all(windows, feature = "windows-shell-preview"))]
#[path = "windows_shell_win32.rs"]
pub mod win32;

/// The preview must not share the production or Electron dev taskbar, login
/// entry, preferences, or single-instance endpoint.
pub const APP_ID: &str = "local.peaks.desktop.rune.preview";
pub const STARTUP_SWITCH: &str = "--peaks-startup";
pub const QUIT_SWITCH: &str = "--quit-peaks";
const CONNECT_PREFIX: &str = "--peaks-connect-account=";
const RECENT_LIMIT: usize = 3;

pub struct Labels {
    pub open: &'static str,
    pub quit: &'static str,
    pub quit_description: &'static str,
    pub recent: &'static str,
    pub connect: &'static str,
    pub connect_failed: &'static str,
}

fn labels(locale: &str) -> &'static Labels {
    match locale.get(..2).map(str::to_ascii_lowercase).as_deref() {
        Some("fr") => &Labels {
            open: "Ouvrir Peaks",
            quit: "Quitter Peaks",
            quit_description: "Fermer complètement Peaks",
            recent: "Comptes récents",
            connect: "Se connecter à ce compte Riot",
            connect_failed: "Connexion impossible",
        },
        Some("ko") => &Labels {
            open: "Peaks 열기",
            quit: "Peaks 종료",
            quit_description: "Peaks 완전히 종료",
            recent: "최근 계정",
            connect: "이 Riot 계정으로 로그인",
            connect_failed: "로그인할 수 없음",
        },
        _ => &Labels {
            open: "Open Peaks",
            quit: "Quit Peaks",
            quit_description: "Close Peaks completely",
            recent: "Recent accounts",
            connect: "Sign in to this Riot account",
            connect_failed: "Could not sign in",
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct WindowBehavior {
    pub start_minimized: bool,
    pub minimize_on_close: bool,
}

impl WindowBehavior {
    /// Missing or invalid fields fall back independently, including older files.
    pub fn from_saved(start_minimized: Option<bool>, minimize_on_close: Option<bool>) -> Self {
        Self {
            start_minimized: start_minimized.unwrap_or(true),
            minimize_on_close: minimize_on_close.unwrap_or(true),
        }
    }
}

impl Default for WindowBehavior {
    fn default() -> Self {
        Self::from_saved(None, None)
    }
}

/// One validated boolean change per invocation. Login is an OS setting, not a
/// third field in window-behavior.json.
pub enum Preference {
    StartMinimized(bool),
    MinimizeOnClose(bool),
    StartAtLogin(bool),
}

pub trait WindowSettings {
    /// Replace the preview's window-behavior.json atomically.
    fn save(&mut self, value: WindowBehavior) -> io::Result<()>;
    fn set_login(&mut self, app_id: &str, argument: &str, enabled: bool) -> io::Result<()>;
    /// Check the exact user-scoped, enabled entry for this executable and args.
    fn login_enabled(&self, app_id: &str, argument: &str) -> io::Result<bool>;
}

// Do not derive Debug for types carrying a display name or session handle.
#[derive(PartialEq, Eq)]
pub struct AccountHandle(String);

fn valid_handle(id: &str) -> bool {
    let Some(uuid) = id.strip_prefix("account-") else {
        return false;
    };
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

pub enum Launch {
    Open,
    Startup,
    Quit,
    Connect(AccountHandle),
}

impl Launch {
    /// Parse both initial and forwarded launches. Never forward the original argv.
    pub fn parse(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        let mut startup = false;
        let mut first = None;
        for arg in args {
            let Some(value) = arg.as_ref().to_str() else {
                continue;
            };
            if value == QUIT_SWITCH {
                return Self::Quit;
            }
            if value == STARTUP_SWITCH {
                startup = true;
            }
            if first.is_none()
                && let Some(id) = value.strip_prefix(CONNECT_PREFIX)
            {
                first = Some(if valid_handle(id) {
                    Self::Connect(AccountHandle(id.to_owned()))
                } else {
                    Self::Open
                });
            }
        }
        if startup {
            Self::Startup
        } else {
            first.unwrap_or(Self::Open)
        }
    }

    /// The only payload the secondary may hand off. None means ordinary open.
    pub fn argument(&self) -> Option<String> {
        match self {
            Self::Open => None,
            Self::Startup => Some(STARTUP_SWITCH.to_owned()),
            Self::Quit => Some(QUIT_SWITCH.to_owned()),
            Self::Connect(handle) => Some(format!("{CONNECT_PREFIX}{}", handle.0)),
        }
    }
}

/// Borrow a projection of a validated AppState, never an activity/search reply.
pub struct Account<'a> {
    pub id: &'a str,
    pub riot_id: &'a str,
    pub nickname: Option<&'a str>,
    pub can_connect_qr: bool,
    pub last_connected_at: Option<f64>,
}

pub struct AccountSnapshot<'a> {
    pub locked: bool,
    pub streamer_mode: bool,
    pub accounts: &'a [Account<'a>],
}

#[derive(PartialEq, Eq)]
pub struct Shortcut {
    handle: AccountHandle,
    pub title: String,
}

impl Shortcut {
    pub fn argument(&self) -> String {
        format!("{CONNECT_PREFIX}{}", self.handle.0)
    }
}

fn recent_accounts(accounts: &[Account<'_>]) -> Vec<Shortcut> {
    // Stable top three, bounded storage even when the vault is large.
    let mut top = Vec::with_capacity(RECENT_LIMIT + 1);
    for a in accounts {
        if !a.can_connect_qr || !valid_handle(a.id) || a.riot_id.trim().is_empty() {
            continue;
        }
        let name = a
            .nickname
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(a.riot_id.trim());
        if name.contains('\0') {
            continue;
        }
        let time = a.last_connected_at.filter(|t| t.is_finite()).unwrap_or(0.0);
        let pos = top.partition_point(|(other, _, _)| *other >= time);
        if pos < RECENT_LIMIT {
            top.insert(pos, (time, a.id, name));
            top.truncate(RECENT_LIMIT);
        }
    }
    top.into_iter()
        .map(|(_, id, name)| {
            // Windows titles are limited in UTF-16 units. Keep surrogate pairs intact.
            let mut units = 0;
            let title = name
                .chars()
                .take_while(|c| {
                    units += c.len_utf16();
                    units <= 64
                })
                .collect();
            Shortcut {
                handle: AccountHandle(id.to_owned()),
                title,
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Epoch(u64);

pub struct Connection {
    handle: AccountHandle,
    epoch: Epoch,
}

pub enum Event {
    /// Use Launch::Open for tray click, Open and notification click; Quit for tray Quit.
    Launch(Launch),
    CloseRequested,
    TrayAvailabilityChanged(bool),
    BeforeQuit,
    ConnectionFailed(Connection),
}

pub enum Action {
    CreateWindow {
        hidden: bool,
    },
    /// Queue until the one window is ready; never construct a second window.
    ShowOrQueue,
    HideToTray,
    ShowWithoutFocus,
    /// Recheck with authorized_account() immediately before the normal UI flow.
    ConnectInBackground(Connection),
    NotifyFailure(&'static str),
    Quit,
}

pub trait ShellHost {
    /// Either hold the per-user endpoint until shutdown or forward the parsed
    /// request to its owner and return false. On error do not start a second UI.
    fn claim_or_forward(&mut self, app_id: &str, launch: &Launch) -> io::Result<bool>;
    /// Install Peaks icon, tooltip and Open | Quit. Clean up partial failures.
    fn install_tray(&mut self, labels: &'static Labels) -> bool;
    /// Idempotent, including a tray handle waiting for Explorer.
    fn remove_tray(&mut self);
    /// Always include the Quit task. None puts the accounts in Tasks as well.
    fn publish(
        &mut self,
        labels: &'static Labels,
        category: Option<&'static str>,
        accounts: &[Shortcut],
    ) -> bool;
    /// Best effort if Explorer refuses the replacement: no stale names.
    fn remove_jump_list(&mut self);
    fn window_ready(&self) -> bool;
    fn visible_and_focused(&self) -> bool;
    fn apply(&mut self, action: Action);
}

pub struct WindowsShell {
    labels: &'static Labels,
    behavior: WindowBehavior,
    tray: bool,
    quitting: bool,
    recent: Vec<Shortcut>,
    published: bool,
    epoch: Epoch,
}

impl WindowsShell {
    /// None means exit this process without installing or clearing OS entries.
    pub fn launch(
        host: &mut impl ShellHost,
        locale: &str,
        launch: Launch,
        behavior: WindowBehavior,
    ) -> io::Result<Option<Self>> {
        if !host.claim_or_forward(APP_ID, &launch)? || matches!(launch, Launch::Quit) {
            return Ok(None);
        }
        let labels = labels(locale);
        let tray = host.install_tray(labels);
        let mut shell = Self {
            labels,
            behavior,
            tray,
            quitting: false,
            recent: Vec::new(),
            published: false,
            epoch: Epoch(0),
        };
        // A cold shortcut contains an old session handle. Open normally.
        shell.replace(host, Vec::new());
        host.apply(Action::CreateWindow {
            hidden: tray && behavior.start_minimized && matches!(launch, Launch::Startup),
        });
        Ok(Some(shell))
    }

    pub fn update_preference(
        &mut self,
        settings: &mut impl WindowSettings,
        change: Preference,
    ) -> io::Result<WindowBehavior> {
        let mut next = self.behavior;
        match change {
            Preference::StartAtLogin(enabled) => {
                settings.set_login(APP_ID, STARTUP_SWITCH, enabled)?;
                if settings.login_enabled(APP_ID, STARTUP_SWITCH)? != enabled {
                    return Err(io::Error::other("Could not update the login item"));
                }
                return Ok(next);
            }
            Preference::StartMinimized(value) => next.start_minimized = value,
            Preference::MinimizeOnClose(value) => next.minimize_on_close = value,
        }
        settings.save(next)?;
        self.behavior = next;
        Ok(next)
    }

    /// Capture at dispatch, not when a possibly stale bridge reply arrives.
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    pub fn observe(
        &mut self,
        host: &mut impl ShellHost,
        epoch: Epoch,
        snapshot: AccountSnapshot<'_>,
    ) {
        if self.quitting || self.epoch != epoch {
            return;
        }
        if snapshot.locked || snapshot.streamer_mode {
            self.privacy_clear(host);
        } else {
            self.replace(host, recent_accounts(snapshot.accounts));
        }
    }

    /// Before lock, reset, enabling streamer mode, or losing the bridge.
    pub fn privacy_clear(&mut self, host: &mut impl ShellHost) {
        self.epoch.0 += 1;
        self.replace(host, Vec::new());
    }

    fn replace(&mut self, host: &mut impl ShellHost, recent: Vec<Shortcut>) {
        if self.published && self.recent == recent {
            return;
        }
        self.recent = recent;
        let category = (!self.recent.is_empty()).then_some(self.labels.recent);
        self.published = host.publish(self.labels, category, &self.recent)
            || (category.is_some() && host.publish(self.labels, None, &self.recent));
        if !self.published {
            host.remove_jump_list();
        }
    }

    /// A valid UUID alone never authorizes a connection. The UI also checks
    /// its current account list and canConnectQr, as for an ordinary button.
    pub fn authorized_account<'a>(&self, request: &'a Connection) -> Option<&'a str> {
        (!self.quitting
            && self.epoch == request.epoch
            && self.recent.iter().any(|a| a.handle == request.handle))
        .then_some(request.handle.0.as_str())
    }

    pub fn event(&mut self, host: &mut impl ShellHost, event: Event) {
        if self.quitting {
            return;
        }
        match event {
            Event::Launch(Launch::Startup) => {}
            Event::Launch(Launch::Open) => host.apply(Action::ShowOrQueue),
            Event::Launch(Launch::Connect(handle)) => {
                let request = Connection {
                    handle,
                    epoch: self.epoch,
                };
                if host.window_ready() && self.authorized_account(&request).is_some() {
                    host.apply(Action::ConnectInBackground(request));
                } else {
                    host.apply(Action::ShowOrQueue);
                }
            }
            Event::ConnectionFailed(request) => {
                if self.authorized_account(&request).is_some() && !host.visible_and_focused() {
                    host.apply(Action::NotifyFailure(self.labels.connect_failed));
                }
            }
            Event::TrayAvailabilityChanged(shown) => {
                if self.tray && !shown {
                    host.apply(Action::ShowWithoutFocus);
                }
                self.tray = shown;
            }
            Event::CloseRequested if self.tray && self.behavior.minimize_on_close => {
                host.apply(Action::HideToTray);
            }
            Event::CloseRequested | Event::Launch(Launch::Quit) | Event::BeforeQuit => {
                self.quitting = true;
                self.privacy_clear(host);
                host.remove_tray();
                if !matches!(event, Event::BeforeQuit) {
                    host.apply(Action::Quit);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "windows_shell_tests.rs"]
mod tests;
