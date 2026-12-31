//! Locked Riot controls share the existing game marks, progress copy and
//! sign-out warning. Starting a new session still requires unlocking.
use super::{Locale, ROOT, ReadSurface, dev_panel, unlock_view};
use crate::{
    native_account_grid::artwork,
    native_lucide::{Glyph, icon},
    native_ui::{action, action_chrome, body, subdued},
    product_bridge::{LaunchGame, LockPreview, LockedAction, LockedNotice, MatchGame},
    product_game_launch_toast::{ToastLocale, progress_message},
    theme as t,
};
use rune::{Color, El, Tx, col, row, text, tok::TextStyle};

#[derive(Clone, Copy)]
pub(super) enum Dialog {
    Menu,
    SignOut,
    Close(LaunchGame),
}

fn dismiss(s: &mut ReadSurface, tx: &mut Tx) {
    s.dev.lock_dialog = None;
    tx.focus_when_shown_in(ROOT, unlock_view::KEY, false);
}

fn open(s: &mut ReadSurface, tx: &mut Tx, dialog: Dialog) {
    if s.reader.loading()
        || s.reader
            .lock_preview
            .as_ref()
            .is_none_or(|p| !p.has_controls())
    {
        return;
    }
    s.dev.lock_dialog = Some(dialog);
    let focus = if matches!(dialog, Dialog::Menu) {
        "locked-sign-out"
    } else {
        "locked-cancel"
    };
    tx.focus_when_shown_in(ROOT, focus, true);
}

fn submit(s: &mut ReadSurface, tx: &mut Tx, request: LockedAction) {
    if s.reader.locked_action(request) {
        s.dev.lock_poll = true;
        s.dev.lock_confirm_pending = matches!(request, LockedAction::SignOut { close_game: false });
        s.dispatch_if_bound();
    }
    dismiss(s, tx);
}

fn game_label(locale: Locale, game: LaunchGame, closing: bool) -> String {
    let name = game.label();
    match (locale, closing) {
        (Locale::En, false) => format!("Launch {name}"),
        (Locale::Fr, false) => format!("Lancer {name}"),
        (Locale::Ko, false) => format!("{name} 실행"),
        (Locale::En, true) => format!("Close {name}"),
        (Locale::Fr, true) => format!("Fermer {name}"),
        (Locale::Ko, true) => format!("{name} 종료"),
    }
}

fn identity<'a>(l: Locale, preview: &'a LockPreview) -> &'a str {
    preview.riot_id.as_deref().unwrap_or_else(|| {
        l.text([
            "Active Riot account",
            "Compte Riot actif",
            "활성 라이엇 계정",
        ])
    })
}

fn feedback(s: &ReadSurface, p: &LockPreview) -> Option<String> {
    let l = s.locale;
    if p.busy {
        return Some(
            l.text([
                "Waiting for Riot Client…",
                "En attente du client Riot…",
                "라이엇 클라이언트 대기 중…",
            ])
            .into(),
        );
    }
    let notice = match p.notice {
        Some(LockedNotice::Changed) => l.text([
            "Riot session changed. Check the game and account.",
            "La session Riot a changé. Vérifie le jeu et le compte.",
            "라이엇 세션이 변경되었습니다. 게임과 계정을 확인하세요.",
        ]),
        Some(LockedNotice::Failed) => l.text([
            "Check Riot Client and try again.",
            "Vérifie le client Riot et réessaie.",
            "라이엇 클라이언트를 확인한 후 다시 시도하세요.",
        ]),
        Some(LockedNotice::Closed) => l.text(["Game closed", "Jeu fermé", "게임 종료됨"]),
        Some(LockedNotice::Launched) => l.text([
            "Launch request sent",
            "Lancement demandé",
            "실행 요청 전송됨",
        ]),
        Some(LockedNotice::LoggedOut) => l.text([
            "Signed out of Riot",
            "Déconnecté de Riot",
            "라이엇 로그아웃됨",
        ]),
        Some(LockedNotice::ConfirmClose) => l.text([
            "A game is running.",
            "Un jeu est en cours.",
            "게임이 실행 중입니다.",
        ]),
        None => {
            if let Some(update) = p.progress {
                return Some(progress_message(
                    update,
                    match l {
                        Locale::Fr => ToastLocale::Fr,
                        Locale::En => ToastLocale::En,
                        Locale::Ko => ToastLocale::Ko,
                    },
                ));
            }
            if s.reader.locked_status().is_some_and(|status| {
                status.session == crate::locked_session::RiotSession::SignedOut
            }) {
                return Some(
                    l.text([
                        "Unlock Peaks to sign back in to Riot.",
                        "Déverrouille Peaks pour te reconnecter à Riot.",
                        "Riot에 다시 로그인하려면 Peaks의 잠금을 해제하세요.",
                    ])
                    .into(),
                );
            }
            return None;
        }
    };
    Some(notice.into())
}

pub(super) fn controls(s: &ReadSurface, p: &LockPreview, width: f32) -> El {
    let l = s.locale;
    let mut group = col().min_w(0.).gap(4.);
    if let Some(message) = feedback(s, p) {
        group = group.child(
            subdued(message.clone())
                .key("locked-feedback")
                .role("status")
                .label(message.clone())
                .help(message)
                .truncate_fade(),
        );
    }
    let mut line = row().min_w(0.).center_y().gap(8.);
    let enabled = p.has_controls();
    if p.recognized || p.riot_id.is_some() {
        let name = identity(l, p);
        let label = format!(
            "{} · {name}",
            l.text(["Account options", "Options du compte", "계정 옵션"])
        );
        let mut badge = action_chrome()
            .key("locked-account-menu")
            .label(label.clone())
            .help(label)
            .h(48.)
            .min_w(0.)
            .max_w((width - 400.).clamp(120., 320.))
            .radius(16.)
            .gap(8.)
            .fill(t::surface())
            .hover_fill(t::muted())
            .border(1., t::edge())
            .child(icon(Glyph::UserRound, 18., t::secondary()))
            .child(
                body(name)
                    .key("product-locked-status")
                    .role("status")
                    .label(name.to_owned())
                    .min_w(0.)
                    .truncate_fade(),
            );
        if enabled && p.recognized {
            badge = badge
                .child(icon(Glyph::ChevronUp, 16., t::secondary()))
                .on_press(|s: &mut ReadSurface, tx: &mut Tx| open(s, tx, Dialog::Menu));
        } else {
            badge = badge.aria_disabled(true).focusable(false);
        }
        line = line.child(badge);
    }
    if enabled {
        for (game, mark, key, fallback) in [
            (
                LaunchGame::Valorant,
                MatchGame::Valorant,
                "locked-valorant",
                "V",
            ),
            (
                LaunchGame::League,
                MatchGame::League,
                "locked-league",
                "LoL",
            ),
            (LaunchGame::Tft, MatchGame::Tft, "locked-tft", "TFT"),
        ] {
            let closing = p.running(game);
            if !closing && !p.recognized {
                continue;
            }
            let request = if closing {
                LockedAction::Close(game)
            } else {
                LockedAction::Launch(game)
            };
            let allowed = p.allows(request);
            let name = game_label(l, game, closing);
            let mut button = action_chrome()
                .key(key)
                .label(name.clone())
                .help(name)
                .size(48., 48.)
                .px(0.)
                .radius(12.)
                .fill(Color::TRANSPARENT)
                .hover_fill(t::muted())
                .focus_ring(2., 2., t::accent())
                .child(artwork(s.portraits.mark(mark), 32., fallback))
                .child(
                    row()
                        .absolute(30., 30.)
                        .size(18., 18.)
                        .radius(9.)
                        .center()
                        .fill(t::card())
                        .child(if closing {
                            icon(Glyph::LogOut, 12., t::valorant())
                        } else {
                            icon(Glyph::Play, 12., t::primary())
                        }),
                );
            if allowed {
                button = button.on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                    if closing {
                        open(s, tx, Dialog::Close(game));
                    } else {
                        submit(s, tx, request);
                    }
                });
            } else {
                button = button.aria_disabled(true).focusable(false).opacity(0.45);
            }
            line = line.child(button);
        }
    }
    group.child(line)
}

pub(super) fn overlay(s: &ReadSurface) -> Option<El> {
    let dialog = s.dev.lock_dialog?;
    let preview = s.reader.lock_preview.as_ref()?;
    let l = s.locale;
    if matches!(dialog, Dialog::Menu) {
        let title = l.text([
            "Sign out of Riot",
            "Se déconnecter de Riot",
            "라이엇 로그아웃",
        ]);
        return Some(
            col()
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .justify_end()
                .pl(28.)
                .pb(76.)
                .child(
                    col()
                        .key("locked-menu")
                        .role("dialog")
                        .label(title)
                        .radius(16.)
                        .px(8.)
                        .py(8.)
                        .fill(t::surface())
                        .border(1., t::edge())
                        .modal_tx(true, dismiss)
                        .child(
                            action("locked-sign-out", title)
                                .gap(8.)
                                .child(icon(Glyph::LogOut, 16., t::secondary()))
                                .child(body(title))
                                .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                                    open(s, tx, Dialog::SignOut)
                                }),
                        ),
                ),
        );
    }
    let (question, confirm, request) = match dialog {
        Dialog::SignOut => {
            let (question, confirm) =
                dev_panel::sign_out_copy(l, identity(l, preview), preview.closing);
            (
                question,
                confirm,
                LockedAction::SignOut {
                    close_game: preview.closing,
                },
            )
        }
        Dialog::Close(game) => {
            let subject = game_label(l, game, true);
            (
                format!("{subject}{}", if l == Locale::Fr { " ?" } else { "?" }),
                l.text(["Close game", "Fermer le jeu", "게임 종료"]),
                LockedAction::Close(game),
            )
        }
        Dialog::Menu => unreachable!(),
    };
    let mut panel = col()
        .key("locked-confirm-dialog")
        .w_full()
        .max_w(440.)
        .role("dialog")
        .label(question.clone())
        .modal_tx(true, dismiss)
        .radius(20.)
        .fill(t::surface())
        .border(1., t::edge())
        .px(24.)
        .py(24.)
        .gap(16.)
        .child(
            text(question)
                .color(t::primary())
                .font(TextStyle::new(18., 650.))
                .wrap(),
        );
    if matches!(dialog, Dialog::SignOut) {
        panel = panel.child(
            subdued(l.text([
                "Unlock Peaks to sign back in from Accounts.",
                "Déverrouille Peaks pour te reconnecter depuis Comptes.",
                "다시 로그인하려면 Peaks 잠금을 해제한 후 계정으로 이동하세요.",
            ]))
            .wrap(),
        );
        if preview.closing {
            panel = panel.child(dev_panel::close_warning(l));
        }
    } else {
        panel = panel.child(
            subdued(l.text([
                "This will also end a match in progress.",
                "Une partie en cours sera interrompue.",
                "진행 중인 대전도 종료됩니다.",
            ]))
            .color(t::gold_light())
            .wrap(),
        );
    }
    let cancel = l.text(["Cancel", "Annuler", "취소"]);
    Some(
        col()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .px(16.)
            .fill(t::body().alpha(0.68))
            .child(
                panel.child(
                    row()
                        .gap(8.)
                        .justify_end()
                        .child(
                            action("locked-cancel", cancel)
                                .child(body(cancel))
                                .on_press(dismiss),
                        )
                        .child(
                            action("locked-confirm", confirm)
                                .fill(t::valorant().alpha(0.12))
                                .hover_fill(t::valorant().alpha(0.22))
                                .child(body(confirm).color(t::valorant()))
                                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                                    submit(s, tx, request)
                                }),
                        ),
                ),
            ),
    )
}
