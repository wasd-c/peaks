//! Account carousel geometry. The shell supplies accounts, imagery, strings
//! and allowed actions; this module cannot acquire authority from a tile.
use crate::{native_account_grid, theme as t};
use rune::{Color, El, Image, SurfaceFit, col, el, row, text, Shape, LineCap, tok::TextStyle};

pub fn window(ids: &[usize], focus: usize) -> [Option<(usize, bool)>; 3] {
    if ids.is_empty() {
        return [None; 3];
    }
    let n = ids.len();
    let at = focus.min(n - 1);
    [
        (n > 2).then(|| (ids[(at + n - 1) % n], false)),
        Some((ids[at], true)),
        (n > 1).then(|| (ids[(at + 1) % n], false)),
    ]
}

pub fn track(key: &'static str, label: &'static str) -> El {
    native_account_grid::grid(key, label)
        .px(16.)
        .gap(40.)
        .center_y()
}

pub fn shade(featured: bool) -> Color {
    if featured {
        t::card()
    } else {
        Color::srgb(0x151619)
    }
}

pub enum Art<'a> {
    None,
    Placeholder,
    Banner(&'a Image),
    Portrait(&'a Image),
}

pub fn cover(button: El, featured: bool, top: Color, art: Art<'_>, active: Option<&'static str>) -> El {
    // Electron's radial art and distinct bottom/diagonal scrims. The labels
    // and existing profile action remain caller-owned.
    let shade = t::card();
    let height = if featured { 164. } else { 145. };
    let mut cover = button.w_full().h(height).clip_rounded(16.).center()
        .fill(shade).radial_gradient([0.64, 0.22], [210., 158.], [(0., top), (1., shade)]);
    cover = match art {
        Art::None => cover,
        Art::Placeholder => cover.child(
            row().size(80., 80.).radius(40.).center().border(1.,t::edge())
                .fill(Color::srgba(0x1d1d1fb8))
                .child(crate::native_shell_glyphs::icon(crate::native_shell_glyphs::Glyph::User,24.,t::secondary()))
                .a11y_hidden(),
        ),
        Art::Banner(image) => cover.pixels_fit(image.pixels(), SurfaceFit::Fill),
        Art::Portrait(image) => cover.pixels_fit(image.pixels(), SurfaceFit::Fit),
    };
    cover = cover.child(el().absolute(0.,0.).w_full().h_full().linear_gradient(0.,
        [(0., shade), (0.55, shade.alpha(0.)), (1., shade.alpha(0.))]).a11y_hidden())
        .child(el().absolute(0.,0.).w_full().h_full().linear_gradient(120_f32.to_radians(),
            [(0.,t::body().alpha(0.44)),(0.62,t::body().alpha(0.)),(1.,t::body().alpha(0.))]).a11y_hidden());
    if featured {
        cover=cover.child(row().absolute(0.,0.).w_full().pt(16.).px(16.).justify_end()
            .child(row().size(40.,40.).radius(12.).fill(t::body().alpha(0.78))
                .border(1.,Color::srgba(0xffffff4d)).center()
                .child(el().size(19.,19.).shape(Shape::new().stroke_svg("M6 18 18 6 M8 6h10v10",1.7,LineCap::Round,t::primary()).view_box(24.,24.)).a11y_hidden()).a11y_hidden()).a11y_hidden());
    }
    if let Some(label) = active {
        cover=cover.help(label).child(row().key("carousel-active-tag").absolute(16.,16.).h(30.).px(8.).radius(15.).gap(6.).center_y()
            .fill(Color::srgb(0x1b2b23)).border(1.,Color::srgb(0x355d49))
            .child(el().size(6.,6.).radius(3.).fill(Color::srgb(0x8ab7a0)).a11y_hidden())
            .child(text(label).font(TextStyle::new(9.,650.)).color(Color::srgb(0xbbf7d0))).a11y_hidden());
    }
    cover
}

pub fn details() -> El {
    col()
        .key("carousel-card-details")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(20.)
        .pb(12.)
        .gap(5.)
}

pub fn divider() -> El {
    el().w_full().h(1.).fill(t::edge())
}


pub fn card(key: impl Into<String>, label: impl Into<String>, featured: bool, active: bool) -> El {
    col()
        .key(key.into())
        .role("listitem")
        .label(label.into())
        .flex_basis(0.).grow(if featured { 1.14 } else { 1.0 })
        .min_w(0.)
        .h(if featured { 366. } else { 322. })
        .radius(18.)
        .fill(shade(featured))
        .border(
            1.,
            if featured && active {
                Color::srgb(0x4c6359)
            } else {
                t::edge()
            },
        )
}

pub fn pager(index: usize, total: usize, previous: El, next: El) -> El {
    let progress = index as f32 / total.saturating_sub(1).max(1) as f32;
    row()
        .key("account-carousel-pager")
        .w_full()
        .center()
        .gap(12.)
        .pt(27.)
        .child(previous)
        .child(
            col()
                .w(96.)
                .items_center()
                .gap(2.)
                .child(text(format!("{} / {}", index + 1, total)).font(TextStyle::new(10.,400.)).color(t::secondary()))
                .child(row().w_full().h(12.).center_y()
                    .child(el().absolute(0.,4.).w_full().h(4.).radius(2.).fill(Color::srgb(0x404040)).a11y_hidden())
                    .child(el().grow(progress))
                    .child(el().size(12.,12.).radius(6.).fill(t::accent()))
                    .child(el().grow(1. - progress))),
        )
        .child(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_never_duplicates_two_or_fewer_accounts_and_wraps_three() {
        assert_eq!(window(&[], 9), [None, None, None]);
        assert_eq!(window(&[4], 0), [None, Some((4, true)), None]);
        assert_eq!(
            window(&[4, 6], 1),
            [None, Some((6, true)), Some((4, false))]
        );
        assert_eq!(
            window(&[2, 4, 6], 0),
            [Some((6, false)), Some((2, true)), Some((4, false))]
        );
    }
}
