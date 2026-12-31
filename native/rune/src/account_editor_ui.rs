//! Presentation only for the synthetic account editor. The owner supplies
//! already-bound controls, eligibility, state, and the guarded dismiss callback.
use crate::theme as t;
#[cfg(not(feature="dev-vault"))]
use crate::Shell;
#[cfg(feature="dev-vault")]
use crate::product_read_view::ReadSurface as Shell;
use rune::{Color, El, ScrollSpec, Tx, col, el, row, text, tok::TextStyle};
#[cfg(not(feature="dev-vault"))]
use peaks_rune::native_lucide::{Glyph,icon};
#[cfg(feature="dev-vault")]
use crate::native_lucide::{Glyph,icon};

type Lang = [&'static str; 3];
const NICKNAME: Lang = ["Nickname", "Surnom", "별명"];
const FAVORITE: Lang = ["Favorite game", "Jeu favori", "선호 게임"];

pub(crate) struct Form {
    pub locale: usize,
    pub avatar: El,
    pub identity: String,
    pub nickname: Option<El>,
    pub favorites: El,
    pub favorite_context: Option<El>,
    pub status: Option<El>,
    pub primary: El,
    pub secondary: El,
    pub close: El,
    pub confirming_delete: bool,
}

fn caption(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}

// Keep existing layout, roles and actions; all vector geometry comes from
// the same installed Lucide catalogue as the Electron renderer.
pub(crate) fn glyph(glyph: Glyph, size: f32, color: Color) -> El {
    icon(glyph,size,color)
}
pub(crate) const CLOSE: Glyph = Glyph::X;
pub(crate) const GLOBAL: Glyph = Glyph::Globe;
pub(crate) const ASK: Glyph = Glyph::CircleHelp;
pub(crate) const CHECK: Glyph = Glyph::Check;
pub(crate) const FINGERPRINT: Glyph = Glyph::Fingerprint;
pub(crate) const EXTERNAL: Glyph = Glyph::ExternalLink;
pub(crate) const GAMEPAD: Glyph = Glyph::Gamepad2;
fn header(locale: usize, confirming_delete: bool, close: El) -> El {
    let title = if confirming_delete {
        ["Delete account?", "Supprimer le compte ?", "계정을 삭제할까요?"][locale]
    } else {
        ["Edit account", "Modifier le compte", "계정 편집"][locale]
    };
    row()
        .key("account-editor-header")
        .w_full()
        .h(36.0)
        .px(16.0)
        .gap(8.0)
        .justify_between()
        .center_y()
        .child(
            caption(title, 15.0, 650.0, t::primary())
                .key("account-editor-heading")
                .role("heading")
                .level(2)
                .wrap(),
        )
        .child(close.size(36.0, 36.0).px(0.0).center())
}

fn footer(confirming_delete: bool, primary: El, secondary: El) -> El {
    let fill = if confirming_delete {
        Color::srgb(0x9f3241)
    } else {
        Color::srgb(0xccc8c2)
    };
    let primary_hover = if confirming_delete {
        Color::srgb(0xb13c4d)
    } else {
        t::primary()
    };
    let alternate = if confirming_delete {
        Color::srgb(0x1d1d1f)
    } else {
        Color::TRANSPARENT
    };
    col()
        .key("account-editor-footer")
        .w_full()
        .h(118.0)
        .min_h(118.0)
        .fill(t::surface())
        .child(
            el().key("account-editor-footer-rule")
                .w_full()
                .h(1.0)
                .fill(Color::srgb(0x232425))
                .a11y_hidden(),
        )
        .child(
            col()
                .key("account-editor-actions")
                .w_full()
                .px(20.0)
                .pt(20.0)
                .gap(8.0)
                .child(primary.w_full().h(34.0).radius(12.0).center().fill(fill).hover_fill(primary_hover))
                .child(
                    secondary
                        .w_full()
                        .h(34.0)
                        .radius(12.0)
                        .center()
                        .fill(alternate),
                ),
        )
}

fn fields(
    locale: usize,
    identity: String,
    avatar: El,
    nickname: Option<El>,
    favorites: El,
    favorite_context: Option<El>,
    status: Option<El>,
) -> El {
    let preview = col()
        .key("account-editor-preview")
        .w_full()
        .min_w(0.0)
        .items_center()
        .gap(13.0)
        .child(avatar.size(96.0, 96.0).px(0.0).radius(16.0).center())
        .child(
            caption(identity, 12.0, 650.0, t::primary())
                .key("account-editor-identity")
                .max_w(302.0)
                .truncate_fade(),
        );
    let mut fields = col()
        .key("account-editor-fields")
        .w_full()
        .min_w(0.0)
        .gap(22.0)
        .px(20.0)
        .child(preview);
    if let Some(input) = nickname {
        fields = fields.child(
            col()
                .key("account-editor-nickname-field")
                .w_full()
                .min_w(0.0)
                .gap(10.0)
                .child(
                    caption(NICKNAME[locale], 12.0, 530.0, t::secondary())
                        .key("account-editor-nickname-label")
                        .a11y_hidden(),
                )
                .child(input.w_full().h(34.0).radius(12.0)),
        );
    }
    let mut preference = col()
        .key("account-editor-preference")
        .role("group")
        .label(FAVORITE[locale])
        .w_full()
        .min_w(0.0)
        .gap(10.0)
        .child(
            caption(FAVORITE[locale], 12.0, 650.0, t::primary())
                .key("account-editor-favorite-label")
                .a11y_hidden(),
        )
        .child(favorites);
    if let Some(context) = favorite_context {
        preference = preference.child(context);
    }
    fields = fields.child(preference);
    if let Some(notice) = status {
        fields = fields.child(notice);
    }
    fields
}

fn confirmation(locale: usize, identity: String, status: Option<El>) -> El {
    let mut copy = col()
        .key("account-editor-removal-notice")
        .w_full()
        .min_w(0.0)
        .px(20.0)
        .py(10.0)
        .gap(16.0)
        .child(
            caption(identity, 14.0, 650.0, t::primary())
                .key("account-editor-removal-identity")
                .wrap(),
        )
        .child(
            caption(
                ["This removes the account from Peaks. Your Riot account will not be deleted.", "Le compte sera retiré de Peaks. Ton compte Riot ne sera pas supprimé.", "Peaks에서만 계정이 제거돼요. Riot 계정은 삭제되지 않아요."][locale],
                13.0,
                460.0,
                t::secondary(),
            )
            .key("account-editor-removal-explanation")
            .wrap(),
        );
    if let Some(notice) = status {
        copy = copy.child(notice);
    }
    copy
}

pub(crate) fn view(form: Form, on_escape: fn(&mut Shell, &mut Tx)) -> El {
    let Form {
        locale,
        avatar,
        identity,
        nickname,
        favorites,
        favorite_context,
        status,
        primary,
        secondary,
        close,
        confirming_delete,
    } = form;
    let locale = locale.min(2);
    let title = if confirming_delete {
        ["Delete account?", "Supprimer le compte ?", "계정을 삭제할까요?"][locale]
    } else {
        ["Edit account", "Modifier le compte", "계정 편집"][locale]
    };
    let body = if confirming_delete {
        confirmation(locale, identity, status)
    } else {
        fields(
            locale,
            identity,
            avatar,
            nickname,
            favorites,
            favorite_context,
            status,
        )
    };
    let frame = col()
        .key("account-editor")
        .role("dialog")
        .label(title)
        .w_full()
        .max_w(384.0)
        .h(if confirming_delete { 322.0 } else { 582.0 })
        .min_h(0.0)
        .px(21.0)
        .pt(36.0)
        .pb(20.0)
        .radius(40.0)
        .clip_rounded(40.0)
        .fill(Color::srgb(0x141517))
        .border(1.0, Color::srgb(0x656460))
        .shadow(4.0, 12.0, Color::srgba(0x000000b3))
        .shadow(24.0, 52.0, Color::srgba(0x00000099))
        // Trap pointer, focus and accessibility, but delegate Escape to the
        // owner's guard; clicking the scrim never submits or dismisses.
        .transition(rune::Transition::scale(0.96).combined(rune::Transition::opacity()))
        .modal_tx(false, on_escape)
        .child(header(locale, confirming_delete, close))
        .child(
            el().key("account-editor-header-space")
                .h(if confirming_delete { 14.0 } else { 34.0 }),
        )
        .child(
            col()
                .key("account-editor-content")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
        .child(footer(confirming_delete, primary, secondary));
    col()
        .key("account-editor-layer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .px(16.0)
        .py(16.0)
        .fill(Color::srgba(0x00000080))
        .child(frame)
}
