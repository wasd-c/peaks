//! Shared UI primitives. Keep host actions in the callers.
use crate::theme as t;
pub(crate) use peaks_rune::native_ui::{action, body, panel, subdued};
use rune::{El, col, row, text};
use peaks_rune::native_lucide::{Glyph, icon};

pub(crate) fn player_line(name: &str, region: &str, rank: Option<(&str, &str, usize)>) -> El {
    peaks_rune::native_watchlist::player_line(name, region, rank)
}

pub(crate) fn preference_row(
    label: &str,
    description: Option<String>,
    symbol: Glyph,
    color: rune::Color,
    tail: El,
) -> El {
    let mut copy = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(label)
            .font(rune::tok::TextStyle::new(14.0, 600.0))
            .color(t::primary())
            .w_full().min_w(0.).wrap(),
    );
    if let Some(description) = description {
        copy = copy.child(subdued(description).w_full().min_w(0.).wrap());
    }
    row()
        .w_full()
        .min_w(0.)
        // Maintain the 64pt reference minimum; multi-line translated labels
        // must be measured to their available width, not clipped at a fixed height.
        .min_h(64.0)
        .px(16.0)
        .py(10.)
        .gap(12.0)
        .center_y()
        .child(
            row()
                .size(32.0, 32.0)
                .radius(8.0)
                .fill(t::muted())
                .center()
                .child(icon(symbol, 16., color)),
        )
        .child(copy)
        .child(tail)
}

// Keep the existing status key shared by both fallback routes.
pub(crate) fn search_status(message: &'static str) -> El {
    row()
        .key("search-status")
        .role("status")
        .h(t::step(14.0))
        .center_y()
        .px(t::step(4.0))
        .child(subdued(message))
}
