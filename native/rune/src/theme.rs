// Values mirrored from src/renderer/theme/tokens.css for the initial native
// surface; keep RGB values in this adapter, and use 4pt spacing in views.
use rune::Color;

pub const fn step(count: f32) -> f32 {
    count * 4.0
}
pub fn body() -> Color {
    Color::srgb(0x08090b)
}
pub fn surface() -> Color {
    Color::srgb(0x101113)
}
pub fn card() -> Color {
    Color::srgb(0x17181b)
}
pub fn muted() -> Color {
    Color::srgb(0x1d1d1f)
}
pub fn primary() -> Color {
    Color::srgb(0xf0f1f3)
}
pub fn secondary() -> Color {
    Color::srgb(0xa5a8b0)
}
pub fn accent() -> Color {
    Color::srgb(0xece8e1)
}
pub fn success() -> Color {
    Color::srgb(0x8ab7a0)
}
pub fn icon_green() -> Color {
    Color::srgb(0x4ade80)
}
pub fn error() -> Color {
    Color::srgb(0xfb7185)
}
pub fn edge_emphasized() -> Color {
    Color::srgb(0x656460)
}
pub fn text_blue() -> Color {
    Color::srgb(0xbfdbfe)
}
pub fn text_purple() -> Color {
    Color::srgb(0xddd6fe)
}
pub fn gold_light() -> Color {
    Color::srgb(0xf1d792)
}
pub fn valorant() -> Color {
    Color::srgb(0xff6776)
}

/// A selected control is a light surface. Its ink must always stay dark.
/// Keep the same polarity on hover, press, focus and disabled states.
pub fn selected_foreground(selected: bool) -> Color {
    if selected { body() } else { primary() }
}

pub fn selected_fill(selected: bool) -> Color {
    if selected { accent() } else { muted() }
}

pub fn selected_hover(selected: bool) -> Color {
    if selected { primary() } else { card() }
}

pub fn selected_press(selected: bool) -> Color {
    if selected { Color::srgb(0xccc8c2) } else { surface() }
}

pub fn edge() -> Color {
    Color::srgba(0xece8e117)
}
