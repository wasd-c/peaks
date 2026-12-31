//! Owned-account grid shared by both native hosts. Data, images, commands
//! and authorization are injected by callers; this module owns only geometry.
use crate::{
    native_ui::{account_name_text, account_rank_rail, body, subdued, WORKSPACE_BODY},
    theme as t,
};
use rune::{
    Color, El, Image, ImageCache, LineCap, Shape, SurfaceFit, TextEdit, col, el, row, text,
    text_input, tok::{TextStyle,type_},
};

pub const ROW_CAPACITY: usize = 3;
const PORTRAIT_SIDE: f32 = 132.;

pub fn queue_portrait(cache: &ImageCache, bytes: &'static [u8]) -> Image {
    cache.load_scaled(bytes, PORTRAIT_SIDE, 2.)
}

pub fn find_account(
    model: &TextEdit,
    key: &'static str,
    label: &'static str,
    hint: &'static str,
) -> El {
    let style=TextStyle::new(14.,400.).family(WORKSPACE_BODY).lh(18.);
    // Like the reference native search input, stay one line. An overflowing
    // editable query scrolls horizontally; it is not truncated in the model.
    text_input(model, style)
        .key(key)
        .label(label)
        .single_line()
        .placeholder(hint, Color::srgb(0x747780))
        .placeholder_font(style)
        .color(t::primary())
        .w(t::step(60.))
        .h(34.)
        .px(t::step(3.))
        .py(7.)
        .radius(12.)
        .fill(t::card())
        .border(1., Color::srgb(0x38383c))
        .focus_border(t::accent())
}

pub fn grid(key: impl Into<String>, label: &'static str) -> El {
    row()
        .key(key.into())
        .role("list")
        .label(label)
        .w_full()
        .gap(t::step(4.))
        .justify_center()
}

pub fn tile(key: impl Into<String>, label: impl Into<String>, featured: bool) -> El {
    let tile = col()
        .key(key.into())
        .role("listitem")
        .label(label.into())
        .grow(1.)
        .min_w(0.)
        .items_center()
        .gap(8.)
        .pt(6.);
    if featured {
        tile
    } else {
        tile.hover_group()
            .child(el().key("grid-unfeatured-spacer").h(24.))
    }
}

pub fn face(key: impl Into<String>, portrait: El, name: El, ranks: El) -> El {
    col()
        .key(key.into())
        .role("group")
        .w_full()
        .min_w(0.)
        .items_center()
        .gap(8.)
        .child(portrait)
        .child(name)
        .child(ranks)
}

pub fn portrait_button(key: impl Into<String>, name: impl Into<String>) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(name.into())
        .focusable(true)
        .press_on_return()
        .focus_border(t::primary())
}

pub fn portrait(btn: El, artwork: Option<&Image>) -> El {
    let frame = btn
        .size(PORTRAIT_SIDE, PORTRAIT_SIDE)
        .center()
        .gradient(t::card(), t::body())
        .radius(18.)
        .border(1., t::edge())
        .hover_fill(t::muted());
    match artwork {
        Some(image) => frame.pixels_fit(image.pixels(), SurfaceFit::Fit),
        None => frame.child(body("?")),
    }
}

pub fn name_line(
    name: &str,
    center: bool,
    large: bool,
    dim: bool,
    protected_label: Option<&str>,
) -> El {
    let mut line = row()
        .key("account-card-name")
        .w_full()
        .min_w(0.)
        .center_y()
        .gap(6.)
        .child(account_name_text(name, large, dim));
    if center {
        line = line.center();
    }
    if let Some(label) = protected_label {
        line = line.child(
            text("V")
                .font(type_::LABEL)
                .color(Color::srgb(0x75df8a))
                .label(label.to_owned()),
        );
    }
    line
}

pub fn artwork(image: Option<&Image>, side: f32, fallback: &str) -> El {
    let tile = el().size(side, side).center();
    match image {
        Some(image) => tile.pixels_fit(image.pixels(), SurfaceFit::Fit),
        None => tile.child(subdued(fallback)),
    }
}

pub fn rank_slot(game: &str, icon: El, badge: El, division: &str, compact: bool) -> El {
    let emblem = row()
        .center_y()
        .gap(3.)
        .child(badge)
        .child(subdued(division));
    let slot = if compact {
        row().gap(3.).center_y().child(icon).child(emblem)
    } else {
        col()
            .w(56.)
            .gap(4.)
            .items_center()
            .child(icon)
            .child(emblem)
    };
    slot.role("group").label(game.to_owned())
}

pub fn rank_rail(compact: bool, entries: [Option<El>; 3]) -> El {
    entries
        .into_iter()
        .fold(account_rank_rail(compact), |rail, slot| match slot {
            Some(slot) => rail.child(slot),
            None if !compact => rail.child(el().w(56.)),
            None => rail,
        })
}

// Shared empty-state mark; no action or account state is implied.
pub fn empty_accounts_mark(key: &'static str) -> El {
    let circle = (0..32)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 32.0;
            [18.0 + a.cos() * 8.0, 14.0 + a.sin() * 8.0]
        })
        .collect::<Vec<_>>();
    let shape = Shape::new()
        .stroke_with(circle, true, 4.0, LineCap::Round, Color::srgb(0xccc8c2))
        .stroke_svg(
            "M4 42v-4a8 8 0 0 1 8-8h12a8 8 0 0 1 8 8v4",
            4.0,
            LineCap::Round,
            Color::srgb(0xccc8c2),
        )
        .line(
            [38.0, 16.0],
            [38.0, 28.0],
            4.0,
            LineCap::Round,
            Color::srgb(0xccc8c2),
        )
        .line(
            [32.0, 22.0],
            [44.0, 22.0],
            4.0,
            LineCap::Round,
            Color::srgb(0xccc8c2),
        );
    el().key(key).shape(shape).size(48.0, 48.0).a11y_hidden()
}
