//! Presentation of the truly empty owned-accounts page. The injected add
//! callback owns all eligibility, synthetic worker and vault-epoch checks.
use crate::{Shell, theme as t};
use rune::{Color, El, LineCap, Shape, Tx, col, el, row, text};

type Lang = [&'static str; 3];
const TITLE: Lang = ["Accounts", "Comptes", "계정"];
const EMPTY: Lang = [
    "No accounts yet",
    "Aucun compte pour l’instant",
    "아직 계정이 없어요",
];
const ADD: Lang = ["Add account", "Ajouter un compte", "계정 추가"];
const FIRST: Lang = [
    "Add your first account",
    "Ajouter ton premier compte",
    "첫 계정 추가",
];
fn button_color() -> Color {
    Color::srgb(0xccc8c2)
}

fn label(value: &'static str, size: f32, weight: f32) -> El {
    text(value)
        .font(rune::tok::TextStyle::new(size, weight))
        .color(t::primary())
}

fn plus(size: f32) -> El {
    let c = t::body();
    let m = size * 0.5;
    let a = size * 0.22;
    let b = size - a;
    let width = if size == 18.0 { 1.65 } else { 1.55 };
    el().shape(
        Shape::new()
            .line([a, m], [b, m], width, LineCap::Round, c)
            .line([m, a], [m, b], width, LineCap::Round, c),
    )
    .size(size, size)
    .a11y_hidden()
}

fn add_control(id: &'static str, title: &'static str) -> El {
    row()
        .key(id)
        .label(title)
        .role("button")
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .fill(button_color())
        .hover_fill(t::accent())
        .radius(11.0)
        .center()
}

pub(crate) fn view(
    s: &Shell,
    add_top: fn(&mut Shell, &mut Tx),
    add_first: fn(&mut Shell, &mut Tx),
) -> El {
    let l = s.language.min(2);
    let allowed = crate::account_view::enrollment_add_allowed(s);
    let title = text(TITLE[l])
        .font(rune::tok::TextStyle::new(23.0, 600.0).tracking(-0.35))
        .color(t::primary())
        .role("heading")
        .level(1);
    let heading = row()
        .key("accounts-empty-header")
        .w_full()
        .h(64.0)
        .px(24.0)
        .center_y()
        .justify_between()
        .child(title)
        .child(
            add_control("accounts-add", ADD[l])
                .size(34.0, 34.0)
                .disabled(!allowed)
                .child(plus(18.0))
                .on_press(add_top),
        );
    let state = col()
        .key("accounts-empty-body")
        .w_full()
        .min_w(0.0)
        .grow(1.0)
        .pt(72.0)
        .px(16.0)
        .items_center()
        .child(peaks_rune::native_account_grid::empty_accounts_mark(
            "accounts-empty-icon",
        ))
        .child(el().key("accounts-empty-icon-gap").h(32.0))
        .child(
            label(EMPTY[l], 23.0, 420.0)
                .min_h(30.)
                .role("heading")
                .level(2)
                .key("accounts-empty-title")
                .wrap(),
        )
        .child(el().key("accounts-empty-cta-gap").h(23.0))
        .child(
            add_control("accounts-add-first", FIRST[l])
                .w(if l == 1 {
                    228.0
                } else if l == 2 {
                    160.0
                } else {
                    208.0
                })
                .h(34.0)
                .gap(8.0)
                .disabled(!allowed)
                .child(plus(16.0))
                .child(
                    text(FIRST[l])
                        .font(rune::tok::TextStyle::new(13.0, 470.0))
                        .color(t::body())
                        .a11y_hidden(),
                )
                .on_press(add_first),
        );
    col()
        .key("accounts-empty")
        .role("region")
        .label(TITLE[l])
        .w_full()
        .h_full()
        .min_w(0.0)
        .child(heading)
        .child(
            el().key("accounts-empty-divider")
                .w_full()
                .h(1.0)
                .fill(Color::srgb(0x232425)),
        )
        .child(state)
}
