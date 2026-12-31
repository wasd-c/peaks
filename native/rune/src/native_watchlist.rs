//! Shared watchlist screen geometry. Hosts provide permitted display text
//! and attach their own actions. No app state, wire contract or fixtures.
use crate::{native_ui::panel, theme as t};
use rune::{Color, El, ScrollSpec, TextEdit, col, el, row, text, text_input, tok::TextStyle};

pub const TITLES: [&str; 3] = ["Watchlist", "Joueurs suivis", "관심 플레이어"];
pub const LABELS: [[&str; 4]; 3] = [
    [
        "Find a watched player",
        "Current",
        "Peak",
        "No matching players",
    ],
    [
        "Rechercher un joueur suivi",
        "Actuel",
        "Meilleur",
        "Aucun joueur correspondant",
    ],
    [
        "관심 플레이어 찾기",
        "현재",
        "최고",
        "일치하는 플레이어가 없어요",
    ],
];
pub const EMPTY: [&str; 3] = [
    "No followed players yet",
    "Aucun joueur suivi pour le moment",
    "아직 관심 플레이어가 없어요",
];
pub const CLEAR: [&str; 3] = ["Clear filter", "Effacer le filtre", "필터 지우기"];
const EXPERIMENTAL: [&str; 3] = ["Experimental", "Expérimental", "실험적"];

// Exact Lucide icon catalogue, shared by both native hosts.
pub use crate::native_lucide::{Glyph, icon};

pub fn copy(s: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(s.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}
pub fn experimental_badge(language: usize) -> El {
    let gold = Color::srgb(0xe4af3c);
    row()
        .h(22.)
        .radius(7.)
        .px(8.)
        .gap(5.)
        .center_y()
        .fill(Color::srgb(0x302512))
        .child(icon(Glyph::FlaskConical, 12., gold))
        .child(copy(EXPERIMENTAL[language], 11., 500., gold))
}
pub fn filter_box(edit: &TextEdit, key: &'static str, language: usize) -> El {
    let label = LABELS[language][0];
    text_input(edit, TextStyle::new(12., 400.))
        .key(key)
        .label(label)
        .placeholder(label, t::secondary())
        .color(t::primary())
        .grow(1.)
        .min_w(0.)
        .h(32.)
        .px(2.)
        .py(7.)
        .no_focus_ring()
}
pub fn filter_bar(input: El, clear: Option<El>) -> El {
    let root = row()
        .w(240.)
        .min_w(0.)
        .h(34.)
        .gap(4.)
        .radius(12.)
        .fill(t::card())
        .border(1., Color::srgb(0x39393b))
        .px(10.)
        .center_y()
        .focus_within_ring(1., 0., t::accent())
        .child(icon(Glyph::Search, 14., t::secondary()))
        .child(input);
    if let Some(clear) = clear {
        root.child(clear)
    } else {
        root
    }
}
pub fn clear_button(key: &'static str, language: usize) -> El {
    row()
        .key(key)
        .role("button")
        .label(CLEAR[language])
        .size(20., 20.)
        .center()
        .focusable(true)
        .radius(5.)
        .focus_border(t::accent())
        .hover_fill(t::muted())
        .press_on_return()
        .child(icon(Glyph::X, 15., t::secondary()))
}

fn rank_copy(title: &str, rank: &str) -> El {
    col()
        .gap(4.)
        .min_w(0.)
        .child(copy(title, 9.5, 500., t::secondary()))
        .child(copy(rank, 12., 650., t::primary()).truncate_fade())
}
pub fn player_line(name: &str, region: &str, rank: Option<(&str, &str, usize)>) -> El {
    player_line_width(name, region, rank, false, None)
}

/// Geometry shared by fixture player rows; host owns all actions.
pub fn player_line_width(
    name: &str,
    region: &str,
    rank: Option<(&str, &str, usize)>,
    compact: bool,
    tail: Option<El>,
) -> El {
    let first = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .collect::<String>();
    let mut summary = col()
        .grow(1.)
        .min_w(0.)
        .gap(3.)
        .child(copy(name, 13., 500., t::primary()).truncate_fade())
        .child(copy(region, 10., 440., t::secondary()).truncate_fade());
    let metadata = rank.map(|(current, peak, l)| {
        let labels = LABELS[l];
        row()
            .gap(9.)
            .min_w(0.)
            .center_y()
            .child(rank_copy(&labels[1].to_uppercase(), current))
            .child(rank_copy(&labels[2].to_uppercase(), peak))
    });
    let metadata = if compact {
        if let Some(ranks) = metadata {
            summary = summary.child(ranks);
        }
        None
    } else {
        metadata
    };
    let mut line = row()
        .w_full()
        .min_w(0.)
        .min_h(72.)
        .px(12.)
        .py(12.)
        .gap(12.)
        .center_y()
        .child(
            row()
                .size(48., 48.)
                .center()
                .radius(24.)
                .fill(Color::srgb(0x4c4c4e))
                .child(copy(first, 17., 400., t::primary()))
                .a11y_hidden(),
        )
        .child(summary);
    if let Some(ranks) = metadata {
        line = line.child(ranks);
    }
    if let Some(tail) = tail {
        line = line.child(tail);
    }
    line
}
pub fn saved_star() -> El {
    row()
        .size(24., 24.)
        .radius(7.)
        .border(1., Color::srgb(0x535356))
        .center()
        .child(icon(Glyph::Star, 16., t::primary()))
}
pub fn saved_indicator() -> El {
    row()
        .gap(12.)
        .center_y()
        .child(saved_star().a11y_hidden())
        .child(icon(Glyph::ChevronRight, 14., t::secondary()))
}
pub fn player_button(key: impl Into<String>, label: String, contents: El) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(label)
        .w_full()
        .min_w(0.)
        .radius(t::step(3.))
        .hover_fill(t::muted())
        .focusable(true)
        .focus_border(t::accent())
        .press_on_return()
        .child(contents)
}
pub fn player_list(
    key: &'static str,
    title: &'static str,
    entries: impl IntoIterator<Item = El>,
) -> El {
    entries.into_iter().fold(
        col()
            .w_full()
            .key(key)
            .role("list")
            .label(title)
            .radius(16.)
            .border(1., t::edge())
            .px(6.)
            .py(6.),
        |rows, button| rows.child(row().role("listitem").w_full().child(button)),
    )
}
pub fn status_card(key: &'static str, message: &'static str, empty: bool) -> El {
    col()
        .w_full()
        .py(36.)
        .gap(16.)
        .center()
        .child(icon(
            if empty { Glyph::Star } else { Glyph::Search },
            40.,
            t::secondary(),
        ))
        .child(
            copy(message, 13., 400., t::secondary())
                .key(key)
                .role("status")
                .wrap(),
        )
}
fn divider() -> El {
    el().w_full().h(1.).fill(t::edge())
}

pub fn screen(
    key: &'static str,
    heading_key: &'static str,
    language: usize,
    total: Option<usize>,
    toolbar: Option<El>,
    content: El,
    width: f32,
) -> El {
    let title = TITLES[language];
    let padding = if width < 540. { 16. } else { 24. };
    let mut heading = row().center_y().gap(12.).min_w(0.).child(
        copy(title, 22., 600., t::primary())
            .font(TextStyle::new(22., 600.).tracking(-0.65))
            .key(heading_key)
            .role("heading")
            .level(1)
            .focusable(true)
            .tab_index(-1)
            .truncate_fade(),
    );
    if let Some(count) = total.filter(|n| *n > 0) {
        heading = heading.child(
            row()
                .key("watch-count")
                .h(20.)
                .min_w(20.)
                .px(5.)
                .radius(10.)
                .fill(t::muted())
                .center()
                .child(copy(count.to_string(), 11., 500., t::secondary())),
        );
    }
    heading = heading.child(experimental_badge(language));
    let header = if width < 610. {
        let mut compact = col().w_full().px(padding).py(10.).gap(8.).child(heading);
        if let Some(toolbar) = toolbar {
            compact = compact.child(toolbar);
        }
        compact
    } else {
        let mut wide = row().w_full().h(64.).px(padding).center_y().child(heading);
        if let Some(toolbar) = toolbar {
            wide = wide.child(el().grow(1.)).child(toolbar);
        }
        wide
    };
    panel()
        .key(key)
        .role("region")
        .label(title)
        .grow(1.)
        .min_w(0.)
        .min_h(0.)
        .fill(t::surface())
        .child(header)
        .child(divider())
        .child(
            col()
                .grow(1.)
                .min_h(0.)
                .px(padding + 1.)
                .py(24.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        )
}
