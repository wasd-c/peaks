/** Game chooser presentation mirrors renderer/ui/screens.css and ui.css. */
use super::{artwork, t};
use rune::tok::TextStyle;
use rune::{BackdropBlur, Color, El, Image, col, row, text};

pub(super) fn screen(label: &str) -> El {
    col()
        .key("account-game-chooser")
        .role("dialog")
        .label(label)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .min_h(0.0)
        .center()
        .px(16.0)
        .backdrop_blur(BackdropBlur::new(16.0).saturate(0.8))
        .fill(t::body().alpha(0.55))
}

fn button(key: &'static str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 1., t::accent())
        .center()
}

pub(super) fn dismiss(label: &str, title: Option<&str>) -> El {
    let choice = button(
        if title.is_some() {
            "account-skip"
        } else {
            "account-choice-close"
        },
        label,
    )
    .h(44.0)
    .px(14.0)
    .gap(9.0)
    .radius(12.0)
    .hover_fill(t::muted());
    let choice = if let Some(title) = title {
        choice.child(
            text(title)
                .font(TextStyle::new(15.0, 450.0))
                .color(t::primary()),
        )
    } else {
        choice
    };
    choice.child(crate::account_editor_ui::glyph(
        crate::account_editor_ui::CLOSE,
        22.,
        t::primary(),
    ))
}

pub(super) fn header(close: El) -> El {
    row()
        .key("account-choice-header")
        .absolute(0.0, 20.0)
        .w_full()
        .px(24.0)
        .justify_end()
        .child(close)
}

pub(super) fn options() -> El {
    row()
        .key("account-choice-games")
        .w_full()
        .max_w(508.0)
        .center()
        .gap(48.0)
}

pub(super) fn game(key: &'static str, title: &str, width: f32, icon: Option<&Image>) -> El {
    button(key, title)
        .w(width)
        .min_w(0.0)
        .h(156.0)
        .radius(14.0)
        .hover_group()
        .child(
            col()
                .w_full()
                .min_w(0.0)
                .items_center()
                .gap(16.0)
                .group_opacity(0.72, 1.0)
                .child(artwork(icon, 96.0, ""))
                .child(
                    text(title)
                        .font(TextStyle::new(15.0, 650.0))
                        .color(t::primary())
                        .truncate_fade(),
                ),
        )
}

pub(super) fn content(games: El, cancel: El) -> El {
    col()
        .key("account-choice-body")
        .w_full()
        .items_center()
        .gap(32.0)
        .child(games)
        .child(cancel)
}

pub(super) fn cancel(label: &str) -> El {
    button("accounts-back", label)
        .h(44.0)
        .px(16.0)
        .radius(19.0)
        .fill(t::card())
        .border(1.0, Color::srgba(0xece8e134))
        .hover_fill(t::muted())
        .child(
            text(label)
                .font(TextStyle::new(15.0, 450.0))
                .color(t::primary()),
        )
}
