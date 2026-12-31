use super::*;

const A: &str = "account-aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const B: &str = "account-bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
const C: &str = "account-cccccccc-cccc-cccc-cccc-cccccccccccc";
const D: &str = "account-dddddddd-dddd-dddd-dddd-dddddddddddd";

#[derive(Default)]
struct Mock {
    secondary: bool,
    forwarded: Option<String>,
    no_tray: bool,
    trays: i32,
    loading: bool,
    focused: bool,
    published: Vec<(Option<&'static str>, Vec<String>)>,
    reject_category: bool,
    blocked: bool,
    removals: usize,
    actions: Vec<Action>,
    saved: Option<WindowBehavior>,
    login: bool,
}

impl ShellHost for Mock {
    fn claim_or_forward(&mut self, id: &str, request: &Launch) -> io::Result<bool> {
        assert_eq!(id, APP_ID);
        if self.secondary {
            self.forwarded = request.argument();
        }
        Ok(!self.secondary)
    }
    fn install_tray(&mut self, _: &'static Labels) -> bool {
        if self.no_tray {
            return false;
        }
        self.trays += 1;
        true
    }
    fn remove_tray(&mut self) {
        self.trays = 0;
    }
    fn publish(
        &mut self,
        _: &'static Labels,
        category: Option<&'static str>,
        items: &[Shortcut],
    ) -> bool {
        self.published
            .push((category, items.iter().map(|a| a.title.clone()).collect()));
        !(self.blocked || self.reject_category && category.is_some())
    }
    fn remove_jump_list(&mut self) {
        self.removals += 1;
    }
    fn window_ready(&self) -> bool {
        !self.loading
    }
    fn visible_and_focused(&self) -> bool {
        self.focused
    }
    fn apply(&mut self, action: Action) {
        self.actions.push(action);
    }
}

impl WindowSettings for Mock {
    fn save(&mut self, value: WindowBehavior) -> io::Result<()> {
        if self.blocked {
            return Err(io::Error::other("write failed"));
        }
        self.saved = Some(value);
        Ok(())
    }
    fn set_login(&mut self, id: &str, arg: &str, enabled: bool) -> io::Result<()> {
        assert_eq!((id, arg), (APP_ID, "--peaks-startup"));
        if !self.blocked {
            self.login = enabled;
        }
        Ok(())
    }
    fn login_enabled(&self, _: &str, _: &str) -> io::Result<bool> {
        Ok(self.login)
    }
}

fn primary(host: &mut Mock, launch: Launch) -> WindowsShell {
    WindowsShell::launch(host, "FR-fr", launch, WindowBehavior::default())
        .unwrap()
        .unwrap()
}

fn account(id: &str, time: f64) -> Account<'_> {
    Account {
        id,
        riot_id: "  Demo#NA  ",
        nickname: None,
        last_connected_at: Some(time),
        can_connect_qr: true,
    }
}

fn snapshot<'a>(accounts: &'a [Account<'a>]) -> AccountSnapshot<'a> {
    AccountSnapshot {
        locked: false,
        streamer_mode: false,
        accounts,
    }
}

fn connect(id: &str) -> Launch {
    Launch::parse([format!("--peaks-connect-account={id}")])
}

fn click(shell: &mut WindowsShell, host: &mut Mock) -> Connection {
    shell.event(host, Event::Launch(connect(A)));
    let Some(Action::ConnectInBackground(request)) = host.actions.pop() else {
        panic!("no request")
    };
    request
}

#[test]
fn command_line_accepts_only_renderer_handles_and_obeys_switch_priority() {
    for invalid in [
        "../../bad",
        "internal-id",
        &A.to_uppercase(),
        &format!("{A}\n"),
        &A.replace('-', "x"),
    ] {
        assert!(matches!(connect(invalid), Launch::Open));
    }
    let valid = format!("--peaks-connect-account={A}");
    assert!(matches!(
        Launch::parse(["--peaks-connect-account=bad", &valid]),
        Launch::Open
    ));
    assert!(matches!(
        Launch::parse([valid.as_str(), STARTUP_SWITCH]),
        Launch::Startup
    ));
    assert!(matches!(
        Launch::parse([STARTUP_SWITCH, QUIT_SWITCH, &valid]),
        Launch::Quit
    ));
    assert_eq!(connect(A).argument(), Some(valid));
    assert_eq!(labels("ko-KR").recent, "최근 계정");
    assert_eq!(labels("es").open, "Open Peaks");
}

#[test]
fn secondary_forwards_only_the_action_and_never_touches_existing_entries() {
    let mut host = Mock {
        secondary: true,
        ..Mock::default()
    };
    let args = ["Peaks.exe", "unrelated", &format!("{CONNECT_PREFIX}{A}")];
    let secondary = WindowsShell::launch(
        &mut host,
        "en",
        Launch::parse(args),
        WindowBehavior::default(),
    )
    .unwrap();
    assert!(secondary.is_none());
    assert_eq!(host.forwarded, connect(A).argument());
    host.secondary = false;
    assert!(
        WindowsShell::launch(&mut host, "en", Launch::Quit, WindowBehavior::default())
            .unwrap()
            .is_none()
    );
    assert!(host.actions.is_empty() && host.published.is_empty() && host.trays == 0);
}

#[test]
fn start_hidden_only_for_login_with_tray_and_never_hide_without_it() {
    let mut host = Mock {
        loading: true,
        ..Mock::default()
    };
    let mut shell = primary(&mut host, Launch::Startup);
    shell.event(&mut host, Event::Launch(Launch::Startup));
    shell.event(&mut host, Event::Launch(Launch::Open));
    shell.event(&mut host, Event::CloseRequested);
    assert!(matches!(
        &host.actions[..],
        [
            Action::CreateWindow { hidden: true },
            Action::ShowOrQueue,
            Action::HideToTray
        ]
    ));
    let mut host = Mock {
        no_tray: true,
        ..Mock::default()
    };
    let mut shell = primary(&mut host, Launch::Startup);
    shell.event(&mut host, Event::CloseRequested);
    assert!(matches!(
        &host.actions[..],
        [Action::CreateWindow { hidden: false }, Action::Quit]
    ));
    assert_eq!(host.trays, 0);
}

#[test]
fn preferences_change_only_after_verified_writes() {
    let mut host = Mock::default();
    let mut shell = primary(&mut host, Launch::Open);
    let old = WindowBehavior::from_saved(None, Some(false));
    assert!(old.start_minimized && !old.minimize_on_close);
    shell
        .update_preference(&mut host, Preference::StartAtLogin(true))
        .unwrap();
    assert!(host.login && host.saved.is_none());
    host.blocked = true;
    assert!(
        shell
            .update_preference(&mut host, Preference::StartAtLogin(false))
            .is_err()
    );
    assert!(
        shell
            .update_preference(&mut host, Preference::MinimizeOnClose(false))
            .is_err()
    );
    shell.event(&mut host, Event::CloseRequested);
    assert!(matches!(host.actions.pop(), Some(Action::HideToTray)));
    host.blocked = false;
    shell
        .update_preference(&mut host, Preference::MinimizeOnClose(false))
        .unwrap();
    assert!(host.saved == Some(old));
    shell.event(&mut host, Event::CloseRequested);
    assert!(matches!(host.actions.pop(), Some(Action::Quit)));
}

#[test]
fn recent_shortcuts_use_finite_times_stable_order_and_bounded_titles() {
    let long = format!("{}💎", "가".repeat(63));
    let recent = recent_accounts(&[
        account(A, 1.0),
        Account {
            nickname: Some(" Main "),
            ..account(B, 4.0)
        },
        account(C, f64::NAN),
        Account {
            nickname: Some(&long),
            ..account(D, 4.0)
        },
        Account {
            can_connect_qr: false,
            ..account(C, 7.0)
        },
        Account {
            riot_id: " ",
            ..account(C, 8.0)
        },
        account("private", 9.0),
    ]);
    assert_eq!(
        recent.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
        ["Main", &"가".repeat(63), "Demo#NA"]
    );
    assert_eq!(
        recent.iter().map(Shortcut::argument).collect::<Vec<_>>(),
        [B, D, A].map(|id| format!("{CONNECT_PREFIX}{id}"))
    );
}

#[test]
fn category_rejection_falls_back_to_tasks_and_failed_writes_can_retry() {
    let mut host = Mock {
        reject_category: true,
        ..Mock::default()
    };
    let mut shell = primary(&mut host, Launch::Open);
    let rows = [account(A, 1.0)];
    for _ in 0..2 {
        shell.observe(&mut host, shell.epoch(), snapshot(&rows));
    }
    assert_eq!(
        host.published,
        [
            (None, vec![]),
            (Some("Comptes récents"), vec!["Demo#NA".to_owned()]),
            (None, vec!["Demo#NA".to_owned()])
        ]
    );
    host.blocked = true;
    shell.privacy_clear(&mut host);
    assert_eq!(host.removals, 1);
    assert!(shell.recent.is_empty());
    host.blocked = false;
    shell.privacy_clear(&mut host);
    assert_eq!(host.published.len(), 5);
}

#[test]
fn cold_unknown_and_loading_shortcuts_open_without_connecting() {
    let mut host = Mock::default();
    let mut shell = primary(&mut host, connect(A));
    shell.observe(&mut host, shell.epoch(), snapshot(&[account(A, 1.0)]));
    shell.event(&mut host, Event::Launch(connect(B)));
    host.loading = true;
    shell.event(&mut host, Event::Launch(connect(A)));
    assert!(matches!(
        &host.actions[..],
        [
            Action::CreateWindow { hidden: false },
            Action::ShowOrQueue,
            Action::ShowOrQueue
        ]
    ));
}

#[test]
fn background_connection_does_not_focus_and_only_notifies_when_hidden() {
    let mut host = Mock::default();
    let mut shell = primary(&mut host, Launch::Open);
    shell.observe(&mut host, shell.epoch(), snapshot(&[account(A, 1.0)]));
    let request = click(&mut shell, &mut host);
    assert_eq!(shell.authorized_account(&request), Some(A));
    shell.event(&mut host, Event::ConnectionFailed(request));
    host.focused = true;
    let request = click(&mut shell, &mut host);
    shell.event(&mut host, Event::ConnectionFailed(request));
    assert!(matches!(
        &host.actions[..],
        [
            Action::CreateWindow { .. },
            Action::NotifyFailure("Connexion impossible")
        ]
    ));
}

#[test]
fn privacy_boundaries_drop_late_replies_requests_and_notifications() {
    let mut host = Mock::default();
    let mut shell = primary(&mut host, Launch::Open);
    let rows = [account(A, 1.0)];
    for locked in [true, false] {
        let old = shell.epoch();
        shell.observe(&mut host, old, snapshot(&rows));
        let request = click(&mut shell, &mut host);
        shell.observe(
            &mut host,
            old,
            AccountSnapshot {
                locked,
                streamer_mode: !locked,
                accounts: &rows,
            },
        );
        shell.observe(&mut host, old, snapshot(&rows));
        assert!(host.published.last().unwrap().1.is_empty());
        assert!(shell.recent.is_empty());
        shell.observe(&mut host, shell.epoch(), snapshot(&rows));
        assert!(shell.authorized_account(&request).is_none());
        shell.event(&mut host, Event::ConnectionFailed(request));
    }
    assert_eq!(host.actions.len(), 1);
}

#[test]
fn quit_clears_all_names_once_and_ignores_later_callbacks() {
    let mut host = Mock::default();
    let mut shell = primary(&mut host, Launch::Open);
    let rows = [account(A, 1.0)];
    shell.observe(&mut host, shell.epoch(), snapshot(&rows));
    shell.event(&mut host, Event::Launch(Launch::Quit));
    shell.event(&mut host, Event::BeforeQuit);
    shell.event(&mut host, Event::Launch(Launch::Open));
    shell.observe(&mut host, shell.epoch(), snapshot(&rows));
    assert!(host.published.last().unwrap().1.is_empty());
    assert_eq!(host.trays, 0);
    assert!(matches!(
        &host.actions[..],
        [Action::CreateWindow { .. }, Action::Quit]
    ));
}

#[test]
fn explorer_loss_makes_window_accessible_without_focus_and_disables_hide() {
    let mut host = Mock::default();
    let mut shell = primary(&mut host, Launch::Startup);
    shell.event(&mut host, Event::TrayAvailabilityChanged(false));
    shell.event(&mut host, Event::CloseRequested);
    assert!(matches!(&host.actions[..], [
        Action::CreateWindow { hidden: true },
        Action::ShowWithoutFocus,
        Action::Quit,
    ]));
    assert_eq!(host.trays, 0);
}

#[test]
fn explorer_recovery_restores_hide_on_close() {
    let mut host = Mock { no_tray: true, ..Mock::default() };
    let mut shell = primary(&mut host, Launch::Startup);
    shell.event(&mut host, Event::TrayAvailabilityChanged(true));
    shell.event(&mut host, Event::CloseRequested);
    assert!(matches!(&host.actions[..], [
        Action::CreateWindow { hidden: false },
        Action::HideToTray,
    ]));
}
