//! Protected product form. The daily session controls have their own scoped
//! requests and never handle the PIN.
use super::{HEADING, ROOT, ReadSurface, button, language_view, status, unlock_view};
use crate::{
    locked_session::RiotSession,
    native_shell_glyphs::{Glyph, icon},
    native_lucide::{Glyph as Lucide, icon as lucide},
    native_ui::{action, body, subdued, workspace_wordmark},
    product_bridge::PinMode,
    product_reader::{Intent, Page},
    theme as t,
};
use rune::{Color, El, Tx, col, el, row, text, tok::TextStyle};

fn circle(side: f32, color: Color) -> El {
    row()
        .size(side, side)
        .radius(side / 2.)
        .center()
        .fill(color)
}

/// Entry, transition and recovery views retain the same non-sensitive outer
/// chrome. Neither construction nor locale selection authorizes a read.
fn protected_root(s: &ReadSurface, width: f32, chrome: Option<El>) -> El {
    let brand = row()
        .gap(8.)
        .center_y()
        .child(lucide(Lucide::Mountain,20.,t::primary()))
        .child(
            workspace_wordmark("P E A K S", 12., 650., 0.)
                .key(HEADING)
                .role("heading")
                .focusable(true)
                .tab_index(-1),
        );
    let mut bar = row()
        .h(72.)
        .w_full()
        .px(if width < 600. { 16. } else { 40. })
        .center_y()
        .child(brand)
        .child(el().grow(1.));
    #[cfg(feature = "daily")]
    if live_board(s).is_some() {
        bar = bar.child(unlock_view::form(s, s.locale, true)).child(el().grow(1.));
    }
    if language_view::entry_visible(s) {
        bar = bar.child(language_view::entry(s));
    }
    let mut root = col()
        .key(ROOT)
        .w_full()
        .h_full()
        .fill(t::body())
        .radial_gradient(
            [0.5, 0.4],
            [416., 316.],
            [(0., t::muted()), (1., t::body())],
        )
        .child(bar);
    if let Some(chrome) = chrome {
        root = root.child(chrome);
    }
    root
}

fn emblem(glyph: Glyph, key: &'static str) -> El {
    circle(128., t::primary().alpha(0.01)).child(
        circle(104., t::primary().alpha(0.02)).child(
            circle(80., t::surface())
                .key(key)
                .border(1., t::edge())
                .child(if matches!(glyph,Glyph::Lock) {lucide(Lucide::LockKeyhole,20.,t::primary())} else {icon(glyph,20.,t::primary())}),
        ),
    )
}

#[cfg(feature = "daily")]
fn live_board(s: &ReadSurface) -> Option<&crate::product_live_snapshot::Board> {
    s.reader.lock_preview.as_ref()?.board.as_ref()
}

fn content(s: &ReadSurface, mode: PinMode, width: f32) -> El {
    #[cfg(feature = "daily")]
    if let Some(board) = live_board(s) {
        return super::live_view::locked_board(s.locale, board, width);
    }
    let l = s.locale;
    let name = l.text(["Vault locked", "Coffre verrouillé", "보관함 잠김"]);
    #[cfg(feature="dev-vault")]
    let name=if s.reader.is_dev_read_only(){l.text(["Peaks is locked","Peaks est verrouillé","Peaks가 잠겨 있습니다"])}else{name};
    #[cfg(feature="daily")]
    let name = match mode {
        PinMode::Create => l.text(["Choose a new PIN", "Choisis un nouveau code", "새 PIN을 설정하세요"]),
        PinMode::Confirm => l.text(["Confirm your new PIN", "Confirme le nouveau code", "새 PIN을 확인하세요"]),
        PinMode::Unlock if s.reader.dev_status() == "current_pin" => l.text(["Enter your current PIN", "Valide avec ton code actuel", "현재 PIN을 입력하세요"]),
        _ => name,
    };
    let mut center = col()
        .key("product-lock-content")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .center()
        .gap(12.)
        .px(16.)
        .child(emblem(Glyph::Lock, "product-lock-emblem"))
        .child(
            text(name)
                .font(TextStyle::new(30., 700.))
                .color(t::primary())
                .key("product-locked")
                .role("status")
                .label(name),
        );
    if mode != PinMode::Unlock && !cfg!(feature="daily") {
        center = center.child(
            subdued(l.text([
                "Vault setup is not connected",
                "Configuration du coffre non raccordée",
                "보관함 설정 연결 안 됨",
            ]))
            .wrap(),
        );
    } else if s.reader.loading() && !s.editing_pin() {
        center = center.child(status(
            "product-loading",
            l.text(["Loading.", "Chargement.", "\u{B85C}\u{B529} \u{C911}."]),
        ));
    } else if s.editing_pin() {
        // Do not touch the protected editor view; it stays exactly as wired.
        center = center.child(
            col()
                .w((width - 32.).clamp(0., 376.))
                .child(unlock_view::form(s, l, false)),
        );
    }
    center
}

pub(super) fn view(s: &ReadSurface, mode: PinMode, width: f32, chrome: Option<El>) -> El {
    let l = s.locale;
    let center = content(s, mode, width);
    let mut footer = row()
        .key("product-lock-footer")
        .w_full()
        .h(88.)
        .px(28.)
        .gap(12.)
        .center_y();
    if mode == PinMode::Unlock && (!s.reader.loading() || s.editing_pin()) {
        let status = s.reader.locked_status();
        #[cfg(feature = "daily")]
        let status = status.filter(|status| !s.reader.is_dev_read_only()
            || (status.session != RiotSession::Unavailable && s.reader.lock_preview.is_none()));
        #[cfg(feature = "daily")]
        if s.reader.is_dev_read_only() && let Some(preview) = s.reader.lock_preview.as_ref() {
            footer = footer.child(super::locked_controls::controls(s, preview, width));
        }
        if let Some(locked) = status {
            let name = match locked.session {
                RiotSession::Active => {
                    l.text(["Client active", "Client actif", "클라이언트 실행 중"])
                }
                RiotSession::SignedOut => l.text(["Signed out", "Déconnecté", "로그아웃됨"]),
                RiotSession::Unavailable => l.text([
                    "Service unavailable",
                    "Service indisponible",
                    "\u{C11C}\u{BE44}\u{C2A4} \u{BD88}\u{AC00}",
                ]),
            };
            #[cfg(feature = "daily")]
            let name = match s.reader.lock_preview.as_deref() {
                Some(preview) => preview.riot_id.as_deref().unwrap_or_else(||
                    l.text(["Signed in to Riot", "Connecté à Riot", "라이엇 로그인됨"])),
                None => name,
            };
            footer = footer.child(
                row()
                    .min_w(0.)
                    .h(60.)
                    .px(12.)
                    .gap(10.)
                    .center_y()
                    .radius(18.)
                    .border(1., t::edge())
                    .fill(t::surface())
                    .child(lucide(Lucide::UserRound, 18., t::secondary()))
                    .child(
                        body(name).min_w(0.).truncate()
                            .key("product-locked-status")
                            .role("status")
                            .label(name.to_owned()),
                    ),
            );
        }
        #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
        let allow_check = !s.reader.is_dev_read_only();
        #[cfg(not(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault"))))]
        let allow_check = true;
        #[cfg(feature="dev-vault")]
        if s.reader.is_dev_read_only() {
            let help=l.text(["Forgot code?","Code oublié ?","코드를 잊으셨나요?"]);
            footer=footer.child(el().grow(1.));
                if s.dev.pin_help {
                footer=footer.child(subdued(if cfg!(feature="daily") {
                    l.text([
                        "Use your Rune PIN or the PIN of the imported profile. Quit Rune to cancel a PIN change.",
                        "Utilise ton code Rune ou le code du profil importé. Ferme Rune pour annuler un changement de code.",
                        "Rune PIN 또는 가져온 프로필의 PIN을 사용하세요. PIN 변경을 취소하려면 Rune을 종료하세요.",
                    ])
                } else { l.text([
                    "Use the code from when you copied your Electron vault.",
                    "Utilise le code que tu avais lors de la copie du coffre Electron.",
                    "Electron 보관함을 복사할 때 사용한 코드를 입력하세요."
                ]) }).wrap().min_w(0.).max_w(340.));
            }
            footer=footer.child(action("dev-code-help",help).fill(Color::TRANSPARENT)
                .child(body(help)).on_press(|s:&mut ReadSurface,tx:&mut Tx|{
                    s.dev.pin_help=!s.dev.pin_help;
                    tx.focus_when_shown_in(ROOT,unlock_view::KEY,false);
                }));
        }
        if allow_check {
            footer = footer.child(button(
                "product-locked-check",
                l.text([
                    "Check client status",
                    "Vérifier le client",
                    "클라이언트 상태 확인",
                ]),
                Intent::LockedStatus,
            ));
        }
    }
    let root = protected_root(s, width, chrome).child(center).child(footer);
    #[cfg(feature = "daily")]
    if let Some(overlay) = super::locked_controls::overlay(s) {
        return root.child(overlay);
    }
    root
}

/// No implicit retry, no registration, no sign-in, and no inferred vault
/// status. Preserve existing fail-closed keys and explicit Reader intents.
/// Startup failures and unconfirmed outcomes offer an actual application
/// quit through Rune rather than asking the renderer to relaunch the service.
pub(super) fn recovery(s: &ReadSurface, width: f32, chrome: Option<El>) -> El {
    let l = s.locale;
    let page = s.reader.page();
    let glyph = match page {
        Page::Disconnected => Glyph::Disconnected,
        Page::Connecting => Glyph::Connecting,
        Page::Private => Glyph::Shield,
        _ => Glyph::Lock,
    };
    let mut card = col()
        .key("product-recovery-content")
        .w_full()
        .max_w(440.)
        .gap(16.)
        .px(24.)
        .py(20.)
        .center()
        .radius(20.)
        .border(1., t::edge())
        .fill(t::surface());
    let (key,title)=match page {
        Page::Disconnected => ("product-unavailable",l.text(["Service unavailable","Service indisponible","\u{C11C}\u{BE44}\u{C2A4} \u{BD88}\u{AC00}"])),
        Page::Connecting => ("product-loading",l.text(["Loading.","Chargement.","\u{B85C}\u{B529} \u{C911}."])),
        Page::Unlocking => ("product-unlock-pending",l.text(["Checking the code.","V\u{E9}rification du code.","\u{CF54}\u{B4DC} \u{D655}\u{C778} \u{C911}."])),
        Page::Locking => ("product-lock-pending",l.text(["Locking the vault.","Verrouillage du coffre.","\u{AE08}\u{ACE0} \u{C7A0}\u{AE08} \u{C911}."])),
        Page::UnlockUnconfirmed => ("product-unlock-unconfirmed",l.text(["Unlock not confirmed. Close and reopen Peaks.","D\u{E9}verrouillage non confirm\u{E9}. Ferme et rouvre Peaks.","\u{C7A0}\u{AE08} \u{D574}\u{C81C} \u{BBF8}\u{D655}\u{C778}. Peaks\u{B97C} \u{B2EB}\u{ACE0} \u{B2E4}\u{C2DC} \u{C5F4}\u{C5B4} \u{C8FC}\u{C138}\u{C694}."])),
        Page::LockUnconfirmed => ("product-lock-unconfirmed",l.text(["Lock not confirmed. Close and reopen Peaks.","Verrouillage non confirm\u{E9}. Ferme et rouvre Peaks.","\u{C7A0}\u{AE08} \u{BBF8}\u{D655}\u{C778}. Peaks\u{B97C} \u{B2EB}\u{ACE0} \u{B2E4}\u{C2DC} \u{C5F4}\u{C5B4} \u{C8FC}\u{C138}\u{C694}."])),
        Page::Private => ("product-private",l.text(["Private mode","Mode priv\u{E9}","\u{AC1C}\u{C778} \u{C815}\u{BCF4} \u{BCF4}\u{D638} \u{BAA8}\u{B4DC}"])),
        _=>unreachable!("workspace and locked form have separate views"),
    };
    card = card.child(
        text(title)
            .key(key)
            .role("status")
            .label(title)
            .font(TextStyle::new(22., 650.))
            .color(t::primary())
            .wrap(),
    );
    let mut actions = row().gap(8.).center();
    if page == Page::Disconnected {
        if s.reader.motion_unconfirmed() {
            card = card.child(status(
                "product-motion-unconfirmed",
                l.text([
                    "The preference update was not confirmed.",
                    "La modification du r\u{E9}glage n'a pas \u{E9}t\u{E9} confirm\u{E9}e.",
                    "\u{C124}\u{C815} \u{BCC0}\u{ACBD} \u{BBF8}\u{D655}\u{C778}.",
                ]),
            ));
        }
        if s.startup_failed {
            card=card.child(status("product-startup-error",l.text(["The local service could not start.","Impossible de d\u{E9}marrer le service local.","\u{B85C}\u{CEEC} \u{C11C}\u{BE44}\u{C2A4}\u{B97C} \u{C2DC}\u{C791}\u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."])));
        } else if s.reader.search_unconfirmed() {
            card=card.child(status("product-search-interrupted",l.text(["Search interrupted. Close and reopen Peaks.","Recherche interrompue. Ferme et rouvre Peaks.","\u{AC80}\u{C0C9} \u{C911}\u{B2E8}. Peaks\u{B97C} \u{B2EB}\u{ACE0} \u{B2E4}\u{C2DC} \u{C5F4}\u{C5B4} \u{C8FC}\u{C138}\u{C694}."])));
        } else if s.transport_available {
            actions = actions.child(button(
                "product-refresh",
                l.text([
                    "Connect to service",
                    "Connecter le service",
                    "\u{C11C}\u{BE44}\u{C2A4} \u{C5F0}\u{ACB0}",
                ]),
                Intent::Refresh,
            ));
        }
    }
    if page == Page::Unlocking {
        actions = actions.child(button(
            "product-unlock-cancel",
            l.text([
                "Cancel request",
                "Annuler la demande",
                "\u{C694}\u{CCAD} \u{CDE8}\u{C18C}",
            ]),
            Intent::CancelUnlock,
        ));
    }
    if matches!(
        page,
        Page::Disconnected | Page::LockUnconfirmed | Page::UnlockUnconfirmed
    ) {
        let quit = l.text(["Quit Peaks", "Quitter Peaks", "Peaks \u{C885}\u{B8CC}"]);
        actions = actions.child(
            action("product-recovery-quit", quit)
                .child(body(quit))
                .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                    // Reject stale controls if a state transition changed the route.
                    if matches!(
                        s.reader.page(),
                        Page::Disconnected | Page::LockUnconfirmed | Page::UnlockUnconfirmed
                    ) {
                        tx.quit(); // existing native host quit cleanup, no relaunch
                    }
                }),
        );
    }
    card = card.child(actions);
    protected_root(s, width, chrome)
        .child(
            col()
                .key("product-recovery-page")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .center()
                .gap(12.)
                .px(16.)
                .child(emblem(glyph, "product-recovery-emblem"))
                .child(card),
        )
        .child(el().h(88.))
}
