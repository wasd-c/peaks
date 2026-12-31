//! View primitives shared by the preview and the read-only product surface.
//! No application state, transport or preview fixture crosses this boundary.
use crate::theme as t;
use rune::{
    El, col, row, text,
    tok::{Family, TextStyle, type_},
};

/// Electron's system UI font stacks. The native engine resolves installed
/// family names with its normal platform fallback, so no font is bundled.
pub const WORKSPACE_BODY: Family = Family::Named("Segoe UI Variable, Segoe UI, sans-serif");
pub const WORKSPACE_DISPLAY: Family = Family::Named("Segoe UI Variable Display, Segoe UI, sans-serif");

pub fn workspace_brand() -> El {
    text("PEAKS")
        .font(TextStyle::new(14., 700.).family(WORKSPACE_BODY).tracking(1.6))
        .color(t::primary())
}

/// Shared visual row, never an action or a navigation state.
pub fn workspace_nav_chrome(active: bool, compact: bool) -> El {
    let chrome = row().h(48.).px(12.).gap(12.).radius(12.)
        .center_y().border(1., if active {t::edge()} else {t::body()})
        .fill(if active {t::muted()} else {t::body()});
    if compact {chrome.px(0.).center()} else {chrome.w_full()}
}

pub fn workspace_nav_label(title: &'static str, active: bool) -> El {
    text(title).font(TextStyle::new(13.5, if active {600.} else {500.})
        .family(WORKSPACE_BODY)).color(if active {t::primary()} else {t::secondary()})
        .truncate_fade()
}

pub fn workspace_heading(title: &str, size: f32, weight: f32) -> El {
    text(title.to_owned()).font(TextStyle::new(size,weight).family(WORKSPACE_DISPLAY)
        .tracking(-0.03*size)).color(t::primary())
}

/// Shared workspace chrome, with no route, modal, or transport semantics.
pub fn workspace_row() -> El {
    row().w_full().h_full().fill(t::body())
}

pub fn workspace_column() -> El {
    col().w_full().h_full().fill(t::body())
}

pub fn workspace_wordmark(label: &'static str, size: f32, weight: f32, tracking: f32) -> El {
    text(label)
        .font(TextStyle::new(size, weight).tracking(tracking))
        .color(t::primary())
}

pub fn body(content: impl Into<String>) -> El {
    text(content.into()).font(type_::BODY).color(t::primary())
}

pub fn subdued(content: impl Into<String>) -> El {
    text(content.into())
        .font(type_::LABEL)
        .color(t::secondary())
}

pub fn panel() -> El {
    col().w_full().radius(t::step(4.0)).border(1.0, t::edge())
}

pub fn action_chrome() -> El {
    row()
        .role("button")
        .focusable(true)
        .press_on_return()
        .h(t::step(10.0))
        .px(t::step(3.0))
        .center()
        .radius(t::step(2.0))
        .fill(t::muted())
        .hover_fill(t::card())
}

/// Contrast-safe selection/primary chrome. Do not mix the light surface with
/// the default action's dark hover fill. Callers use t::selected_foreground
/// for the label and any icon; accessibility and action semantics stay local.
pub fn selected_action_chrome(selected: bool) -> El {
    action_chrome()
        .fill(t::selected_fill(selected))
        .hover_fill(t::selected_hover(selected))
        .press_fill(t::selected_press(selected))
        .focus_ring(2., 2., t::accent())
}

pub fn selected_action(key: &'static str, label: &'static str, selected: bool) -> El {
    selected_action_chrome(selected).key(key).label(label)
}

pub fn action(key: &'static str, label: &'static str) -> El {
    action_chrome().key(key).label(label)
}

/// Shared account typography. The caller supplies only the already-permitted
/// text (a real display label or an alias), never an identity handle.
pub fn account_name_text(label: &str, large: bool, dim: bool) -> El {
    text(label.to_owned())
        .font(TextStyle::new(if large { 26. } else { 12. }, if large {700.} else {650.}))
        .color(if dim { t::secondary() } else { t::primary() })
        .truncate_fade()
}

/// Leaves placement, artwork and click actions to each workspace.
pub fn account_rank_rail(compact: bool) -> El {
    row().key("account-card-ranks")
        .gap(if compact { 12. } else { 8. })
        .center_y()
}
