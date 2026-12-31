//! Reusable sections for the preview settings. Window controls deliberately
//! use a separate native command stub, never PeaksBridge or a real OS setting.
use crate::labels::PREVIEW_TITLE;
use crate::preview_app_preferences::{self as app, Change};
use crate::preview_snapshot_status::snapshot_status;
use crate::preview_window_preferences::{self as window, Key, Request as WindowRequest};
use crate::{
    AccountPhase, Operation, Route, Shell, action, body, preference_row, subdued, theme as t,
};
use crate::{
    labels, panel, preview_discord_flow, preview_discord_native, preview_preferences_flow,
    preview_privacy_settings, preview_updates_flow, preview_window_preferences,
};
use peaks_rune::bridge_commands::NativeAction;
use rune::{El, ScrollSpec, col, el, row};
use peaks_rune::native_lucide::{Glyph as Lucide, icon as lucide};
use peaks_rune::native_ui::selected_action;

fn pending(s: &Shell) -> bool {
    matches!(s.account_phase,AccountPhase::Pending(job)
        if matches!(job.operation,Operation::AppPreference(_)))
}
fn error(s: &Shell) -> Option<El> {
    let AccountPhase::Failed(job) = s.account_phase else {
        return None;
    };
    let Operation::AppPreference(change) = job.operation else {
        return None;
    };
    let l = s.language;
    let retry = ["Retry", "Réessayer", "다시 시도"][l];
    Some(
        row()
            .gap(12.)
            .px(16.)
            .center_y()
            .child(
                subdued(
                    [
                        "Preference was not confirmed",
                        "Préférence non confirmée",
                        "설정이 확인되지 않음",
                    ][l],
                )
                .role("status").grow(1.).min_w(0.).wrap(),
            )
            .child(
                action("preview-preference-retry", retry)
                    .child(body(retry))
                    .on_press(move |s: &mut Shell| {
                        if !pending(s) {
                            s.request_account(Operation::AppPreference(change));
                        }
                    }),
            ),
    )
}
fn toggle(key: &'static str, label: &'static str, on: bool, wait: bool, l: usize) -> El {
    let state = if on {
        ["On", "Activé", "켬"][l]
    } else {
        ["Off", "Désactivé", "끔"][l]
    };
    if wait {
        return row()
            .key(key)
            .h(32.)
            .px(10.)
            .center()
            .role("status")
            .child(body(state));
    }
    action(key, label).h(32.).child(body(state))
}
fn appearance(s: &Shell) -> El {
    let l = s.language;
    let language = ["Language", "Langue", "언어"][l];
    let reduced = ["Reduce motion", "Réduire les animations", "모션 줄이기"][l];
    let detail = [
        "Limit animations and ambient effects.",
        "Limite les animations et les effets d’ambiance.",
        "애니메이션과 효과를 줄입니다.",
    ][l];
    let mut locales = row().key("preview-language-selector").gap(6.).center_y();
    for (i, (key, label)) in [
        ("settings-language-en", "English"),
        ("settings-language-fr", "Français"),
        ("settings-language-ko", "한국어"),
    ]
    .into_iter()
    .enumerate()
    {
        locales = locales.child(
            selected_action(key, label, i == l)
                .h(32.)
                .checked(i == l)
                .child(body(label).color(t::selected_foreground(i == l)))
                .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                    tx.instant();
                    s.update_preview_language(i);
                }),
        );
    }
    let mut reduced_toggle = toggle(
        "settings-reduce-motion",
        reduced,
        s.app_preferences.reduce_motion,
        pending(s),
        l,
    );
    if !pending(s) {
        reduced_toggle = reduced_toggle.on_press(|s: &mut Shell| {
            if !pending(s) {
                s.request_account(Operation::AppPreference(Change::ReduceMotion(
                    !s.app_preferences.reduce_motion,
                )));
            }
        });
    }
    let mut pane = col()
        .w_full()
        .child(preference_row(language, None, Lucide::Languages, t::secondary(), locales))
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(preference_row(
            reduced,
            Some(detail.into()),
            Lucide::Sparkles,
            t::secondary(),
            reduced_toggle,
        ));
    if let Some(e) = error(s) {
        pane = pane.child(e);
    }
    pane
}
fn game_prefs(s: &Shell) -> El {
    let l = s.language;
    let title = [
        "Game launch on sign-in",
        "Démarrage du jeu à la connexion",
        "로그인 시 게임 실행",
    ][l];
    let fallback = [
        "Favorite game: VALORANT",
        "Jeu favori : VALORANT",
        "즐겨찾는 게임: VALORANT",
    ][l];
    let value = app::label(s.preview_launch_mode(), l);
    let mut trigger = row()
        .h(32.)
        .radius(8.)
        .px(10.)
        .center()
        .fill(t::muted())
        .key("settings-game-mode")
        .child(body(value));
    if !pending(s) {
        trigger = trigger
            .role("button")
            .label(format!("{title} : {value}"))
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                s.game_mode_menu = !s.game_mode_menu;
                if s.game_mode_menu {
                    tx.focus("settings-game-favorite", true);
                }
            });
    } else {
        trigger = trigger.role("status");
    }
    let mut pane = col().w_full().child(preference_row(
        title,
        Some(fallback.into()),
        Lucide::Rocket,
        t::secondary(),
        trigger,
    ));
    if s.game_mode_menu {
        let mut options = row()
            .key("settings-game-mode-options")
            .w_full()
            .min_h(48.)
            .px(16.)
            .py(6.)
            .gap(8.)
            .flex_wrap()
            .center_y();
        for (i, mode) in app::MODES.into_iter().enumerate() {
            let label = app::label(mode, l);
            options = options.child(
                action(
                    [
                        "settings-game-favorite",
                        "settings-game-ask",
                        "settings-game-off",
                    ][i],
                    label,
                )
                .h(34.)
                .child(body(label))
                .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                    s.game_mode_menu = false;
                    if !pending(s) && s.preview_launch_mode() != mode {
                        s.request_account(Operation::AppPreference(Change::Launch(mode)));
                    }
                    tx.focus("settings-game-mode", true);
                }),
            );
        }
        pane = pane.child(options);
    }
    if let Some(e) = error(s) {
        pane = pane.child(e);
    }
    pane
}
impl Shell {
    pub(crate) fn request_demo_window_preference(&mut self, req: WindowRequest) {
        if self.is_locked() || self.route != Route::Settings || self.settings_tab != 2 {
            return;
        }
        let Some(ticket) = self.window_controls.begin(req) else {
            return;
        };
        let epoch = self.vault_epoch;
        self.window_request_serial = self.window_request_serial.wrapping_add(1);
        let serial = self.window_request_serial;
        let apply = move |s: &mut Shell| {
            if s.is_locked()
                || s.vault_epoch != epoch
                || s.route != Route::Settings
                || s.settings_tab != 2
                || s.window_request_serial != serial
                || s.window_controls.pending() != Some(req)
            {
                return false;
            }
            // This simulation implements the native window_behavior endpoint,
            // not a call to a Python worker or a registry-backed ShellHost.
            let value = s
                .window_fixture
                .invoke(Some(&req.payload()))
                .and_then(|state| window::State::project(&state.to_wire()));
            let accepted = s.window_controls.complete(ticket, value);
            if accepted && s.window_controls.error().is_none() {
                s.save_preview_preferences();
            }
            accepted
        };
        debug_assert_eq!(
            NativeAction::WindowBehavior.as_wire(),
            window::NATIVE_COMMAND
        );
        if let Some(handle) = self.app_handle.clone() {
            handle.update_if(move |s, _| apply(s));
        } else {
            apply(self);
        }
    }
}
fn window_settings(s: &Shell) -> El {
    let l = s.language;
    let notice = [
        "Preview only. No Windows settings are changed.",
        "Simulation : aucun réglage Windows n’est modifié.",
        "미리보기: Windows 설정은 바뀌지 않습니다.",
    ][l];
    let mut rows = col().w_full().child(
        row()
            .min_h(48.)
            .w_full()
            .px(16.)
            .py(8.)
            .center_y()
            .child(subdued(notice).grow(1.).min_w(0.).wrap()),
    );
    for (key, id) in [
        (Key::StartAtLogin, "settings-window-login"),
        (Key::StartMinimized, "settings-window-start-minimized"),
        (Key::MinimizeOnClose, "settings-window-close-tray"),
    ] {
        if !s.window_controls.shown(key) {
            continue;
        }
        let label = key.label(l);
        let mut tail = toggle(
            id,
            label,
            s.window_controls.value(key),
            s.window_controls.is_disabled(key),
            l,
        );
        if !s.window_controls.is_disabled(key) {
            tail = tail.on_press(move |s: &mut Shell| {
                s.request_demo_window_preference(WindowRequest::Set(
                    key,
                    !s.window_controls.value(key),
                ));
            });
        }
        rows = rows
            .child(el().w_full().h(1.).fill(t::edge()))
            .child(preference_row(
                label,
                key.description(l).map(str::to_owned),
                match key {
                    Key::StartAtLogin => Lucide::Power,
                    Key::StartMinimized | Key::MinimizeOnClose => Lucide::MonitorDown,
                },
                t::secondary(),
                tail,
            ));
    }
    if s.window_controls.is_pending() && s.window_controls.state().is_none() {
        rows = rows.child(
            row()
                .h(40.)
                .px(16.)
                .center_y()
                .child(subdued(["Loading", "Chargement", "불러오는 중"][l]).role("status")),
        );
    }
    if let Some(error) = s.window_controls.error() {
        let retry = ["Reload", "Recharger", "새로 불러오기"][l];
        rows = rows.child(
            row()
                .gap(8.)
                .px(16.)
                .center_y()
                .child(subdued(error.label(l)).role("status").grow(1.).min_w(0.).wrap())
                .child(
                    action("settings-window-retry", retry)
                        .child(body(retry))
                        .on_press(|s: &mut Shell| {
                            s.request_demo_window_preference(WindowRequest::Read)
                        }),
                ),
        );
    }
    rows
}
pub(crate) fn section(s: &Shell) -> Option<El> {
    match s.settings_tab {
        1 => Some(appearance(s)),
        2 => Some(window_settings(s)),
        3 => Some(game_prefs(s)),
        _ => None,
    }
}

const PREVIEW_DETAIL: [&str; 3] = [
    "Settings are not connected in this preview.",
    "Les réglages ne sont pas reliés dans cet aperçu.",
    "미리보기에서는 설정이 연결되지 않습니다.",
];

const PREVIEW_ON_OFF: [[&str; 2]; 3] = [["Off", "On"], ["Désactivé", "Activé"], ["끔", "켬"]];

fn privacy_interval_selector(s: &Shell, label: &str) -> El {
    let existing = s.snapshot.is_some();
    let pending = matches!(s.account_phase, AccountPhase::Pending(job)
        if matches!(job.operation, Operation::PrivacyInterval(_)));
    let toggle = row()
        .key("preview-autolock-select")
        .h(28.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .border(1.0, t::edge())
        .child(subdued(label));
    if !existing || pending {
        return toggle.role("status");
    }
    toggle
        .role("button")
        .label(format!(
            "{} : {label}",
            labels::PRIVACY_LABELS[s.language][0]
        ))
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 2., t::accent())
        .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
            s.privacy_interval_menu = !s.privacy_interval_menu;
            if s.privacy_interval_menu {
                tx.focus("preview-autolock-0", true);
            }
        })
}

fn privacy_interval_options(s: &Shell) -> El {
    use preview_privacy_settings::Interval;
    let mut list = row()
        .key("preview-autolock-options")
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .py(5.)
        .gap(8.0)
        .flex_wrap()
        .center_y();
    for interval in Interval::OPTIONS {
        let label = interval.label(s.language);
        let key = format!("preview-autolock-{}", interval.minutes());
        list = list.child(
            row()
                .key(key)
                .role("button")
                .label(label)
                .focusable(true)
                .press_on_return()
                .h(34.0)
                .px(8.0)
                .center()
                .radius(8.0)
                .fill(t::muted())
                .hover_fill(t::surface())
                .child(body(label))
                .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                    s.privacy_interval_menu = false;
                    s.request_account(Operation::PrivacyInterval(interval));
                    tx.focus("preview-autolock-select", true);
                }),
        );
    }
    list
}

pub(crate) fn settings_view(s: &Shell, width: f32) -> El {
    const TAB_KEYS: [&str; 7] = [
        "settings-privacy",
        "settings-appearance",
        "settings-window",
        "settings-games",
        "settings-data",
        "settings-discord",
        "settings-updates",
    ];
    const TAB_ICONS: [Lucide; 7] = [
        Lucide::ShieldCheck, Lucide::Monitor, Lucide::Power, Lucide::Gamepad2,
        Lucide::Database, Lucide::MessageCircle, Lucide::RefreshCw,
    ];
    const STREAMER_DESC: [&str; 3] = [
        "Replace player names with aliases such as Player 1.",
        "Remplace les noms par des alias comme Joueur 1.",
        "\u{D50C}\u{B808}\u{C774}\u{C5B4} \u{C774}\u{B984}\u{C744} \u{BCC4}\u{CE6D}\u{C73C}\u{B85C} \u{D45C}\u{C2DC}\u{D569}\u{B2C8}\u{B2E4}.",
    ];
    const PIN_STATUS: [&str; 3] = [
        "Unavailable in this preview",
        "Indisponible dans cet aper\u{e7}u",
        "\u{BBF8}\u{B9AC}\u{BCF4}\u{AE30}\u{C5D0}\u{C11C} \u{C0AC}\u{C6A9}\u{D560} \u{C218} \u{C5C6}\u{C74C}",
    ];
    const DIAGNOSTICS_DESC: [&str; 3] = [
        "No diagnostic data is sent by this preview.",
        "Cet aper\u{e7}u n'envoie aucune donn\u{e9}e de diagnostic.",
        "\u{C774} \u{BBF8}\u{B9AC}\u{BCF4}\u{AE30}\u{B294} \u{C9C4}\u{B2E8} \u{B370}\u{C774}\u{D130}\u{B97C} \u{BCF4}\u{B0B4}\u{C9C0} \u{C54A}\u{C2B5}\u{B2C8}\u{B2E4}.",
    ];
    let l = s.language;
    let titles = labels::SETTINGS_LABELS[l];
    // Width is the available content area inside the page padding. Below the
    // two-column minimum keep all sections mounted in a responsive rail;
    // the detail is never allowed to establish its own intrinsic minimum width.
    let horizontal = width < 670.;
    let mut tabs = if horizontal { row().w_full().min_w(0.).flex_wrap().gap(4.) }
        else { col().w(200.0).gap(4.0) };
    tabs = tabs.key("preview-settings-tabs");
    for (index, label) in titles.into_iter().enumerate() {
        tabs = tabs.child(
            (if horizontal { row().w(((width-8.)/3.).max(112.).min(width)).min_h(44.).py(6.) }
                else { row().w_full().h(54.) })
                .key(TAB_KEYS[index])
                .label(label)
                .role("button")
                .focusable(true)
                .press_on_return()
                .gap(8.0)
                .center_y()
                .px(12.0)
                .radius(10.0)
                .fill(if s.settings_tab == index {
                    t::muted()
                } else {
                    t::surface()
                })
                .hover_fill(t::muted())
                .on_press(move |s: &mut Shell| {
                    s.updates.close();
                    s.discord.reset();
                    s.settings_tab = index;
                    s.privacy_interval_menu = false;
                    s.game_mode_menu = false;
                    s.window_controls.cancel();
                    if index == 2 {
                        s.request_demo_window_preference(preview_window_preferences::Request::Read);
                    }
                    if index == 5 {
                        preview_discord_flow::request(s, preview_discord_native::Request::Read);
                    }
                })
                .child(lucide(TAB_ICONS[index], 16., t::secondary()))
                .child(body(label).min_w(0.).grow(1.).wrap()),
        );
    }
    // Intrinsic card height: only the divider and footer alignment span the pane.
    let mut detail = panel().key("preview-settings-detail").role("region").label(titles[s.settings_tab]).min_w(0.).radius(16.0).fill(t::card());
    if s.settings_tab == 0 {
        let labels = labels::PRIVACY_LABELS[l];
        let private = s.accounts.private_mode();
        let value = PREVIEW_ON_OFF[l][usize::from(private)];
        let rule = || el().w_full().h(1.0).fill(t::edge());
        let green = rune::Color::srgb(0x7ad29f);
        let yellow = rune::Color::srgb(0xdfb66f);
        let (autolock, clipboard) = match s.snapshot {
            Some(snapshot) => {
                let minutes = snapshot.auto_lock_minutes;
                let seconds = snapshot.clipboard_clear_seconds;
                let clip = match l {
                    1 => format!(
                        "Les codes d'authentification copi\u{e9}s s'effacent apr\u{e8}s {seconds} secondes."
                    ),
                    2 => format!(
                        "\u{BCF5}\u{C0AC}\u{D55C} \u{C778}\u{C99D} \u{CF54}\u{B4DC}\u{B294} {seconds}\u{CD08} \u{D6C4} \u{C0AD}\u{C81C}\u{B429}\u{B2C8}\u{B2E4}."
                    ),
                    _ => format!("Copied authentication codes clear after {seconds} seconds."),
                };
                let display = preview_privacy_settings::Interval::from_minutes(minutes)
                    .map(|interval| {
                        if minutes == 0 {
                            interval.label(l).to_string()
                        } else {
                            format!("{minutes} min")
                        }
                    })
                    .unwrap_or_else(|| snapshot_status(s).to_string());
                (display, Some(clip))
            }
            None => (snapshot_status(s).to_string(), None),
        };
        detail = detail.child(preference_row(
            labels[0],
            None,
            Lucide::LockKeyhole,
            green,
            privacy_interval_selector(s, &autolock),
        ));
        if s.privacy_interval_menu {
            detail = detail.child(privacy_interval_options(s));
        }
        if let AccountPhase::Failed(job) = s.account_phase {
            if let Operation::PrivacyInterval(interval) = job.operation {
                let label = ["Retry", "Réessayer", "다시 시도"][l];
                detail = detail.child(
                    row()
                        .gap(8.0)
                        .px(12.0)
                        .center_y()
                        .child(subdued(snapshot_status(s)).role("status").grow(1.).min_w(0.).wrap())
                        .child(
                            action("preview-autolock-retry", label)
                                .child(body(label))
                                .on_press(move |s: &mut Shell| {
                                    s.request_account(Operation::PrivacyInterval(interval))
                                }),
                        ),
                );
            }
        }
        detail = detail
            .child(rule())
            .child(preference_row(
                labels[1],
                Some(STREAMER_DESC[l].into()),
                Lucide::EyeOff,
                t::secondary(),
                action("preview-streamer", labels[1])
                    .child(body(value))
                    .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                        tx.instant();
                        s.set_preview_private(!s.accounts.private_mode());
                    }),
            ))
            .child(rule())
            .child(preference_row(
                labels[2],
                clipboard,
                Lucide::ClipboardCheck,
                green,
                lucide(Lucide::ShieldCheck, 16., green).label(["Always on", "Toujours actif", "\u{D56D}\u{C0C1} \u{CF1C}\u{C9D0}"][l]),
            ))
            .child(rule())
            .child(preference_row(
                labels[3],
                Some(PIN_STATUS[l].into()),
                Lucide::KeyRound,
                yellow,
                el(),
            ))
            .child(rule())
            .child(preference_row(
                labels[4],
                Some(DIAGNOSTICS_DESC[l].into()),
                Lucide::ChartColumn,
                t::secondary(),
                subdued(PREVIEW_ON_OFF[l][0]),
            ));
    } else if s.settings_tab == 5 {
        detail = detail.child(preview_discord_flow::section(s));
    } else if s.settings_tab == 6 {
        detail = detail.child(preview_updates_flow::section(s));
    } else if let Some(settings) = section(s) {
        detail = detail.child(settings);
    } else {
        detail = detail.child(
            row()
                .h(64.0)
                .px(16.0)
                .center_y()
                .child(subdued(PREVIEW_DETAIL[l]).grow(1.).min_w(0.).wrap()),
        );
    }
    let mut footer = row().key("preview-settings-footer").w_full()
        .min_w(0.).min_h(28.).gap(14.).flex_wrap().center_y().justify_end()
        .child(preview_updates_flow::notes_button(s));
    if let Some(status) = preview_preferences_flow::status(s) {
        footer = footer.child(status.min_w(0.).wrap());
    }
    footer = footer.child(subdued(PREVIEW_TITLE[l]).min_w(0.).wrap());
    let body = if horizontal {
        col().w_full().grow(1.).min_h(0.).min_w(0.)
            .key("preview-settings-content-scroll")
            .scroll(ScrollSpec{stick_bottom:false})
            .child(col().w_full().min_w(0.).gap(12.).child(tabs).child(detail))
    } else {
        row().grow(1.).w_full().min_w(0.).min_h(0.)
            .child(col().w(200.).min_h(0.).scroll(ScrollSpec{stick_bottom:false}).child(tabs))
            .child(el().w(16.))
            .child(el().w(1.).fill(t::edge()))
            .child(el().w(24.))
            .child(col().key("preview-settings-content-scroll").grow(1.).min_w(0.).min_h(0.)
                .scroll(ScrollSpec{stick_bottom:false}).child(detail))
    };
    col().key("preview-settings-layout").grow(1.).min_h(0.).min_w(0.).w_full()
        .child(body)
        .child(el().h(24.))
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(footer)
}
