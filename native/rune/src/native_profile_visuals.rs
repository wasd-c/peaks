//! Shared game-profile view vocabulary. Glyphs are vectors and carry no data,
//! navigation or authority. Real product callers can use these same controls
//! when their own projections and intents are available.
use crate::native_lucide::{self, Glyph as Lucide};
use rune::{Color, El, row, text, tok::TextStyle};

#[derive(Clone, Copy)]
pub enum Glyph {
    Sliders, Refresh, Region, Star, Swords, Calendar, User, Map,
    ChevronDown, ChevronRight, Rank, Trophy, Lightning, Target, Chart, History,
    CalendarRange, Users, Clock, Gamepad, Flame, Hourglass,
}

pub fn glyph(kind: Glyph, side: f32, ink: Color) -> El {
    // Keep host-facing semantics stable and source every vector from the
    // same Lucide catalogue as the Electron component. 24pt viewBox, 2pt
    // round stroke, decorative accessibility treatment, no substitute art.
    let lucide = match kind {
        Glyph::Sliders => Lucide::Settings2,
        Glyph::Refresh => Lucide::RefreshCw,
        Glyph::Region => Lucide::MapPin,
        Glyph::Star => Lucide::Star,
        Glyph::Swords => Lucide::Swords,
        Glyph::Calendar => Lucide::CalendarDays,
        Glyph::CalendarRange => Lucide::CalendarRange,
        Glyph::User => Lucide::UserRound,
        Glyph::Users => Lucide::UsersRound,
        Glyph::Map => Lucide::Map,
        Glyph::ChevronDown => Lucide::ChevronDown,
        Glyph::ChevronRight => Lucide::ChevronRight,
        Glyph::Rank => Lucide::Medal,
        Glyph::Trophy => Lucide::Trophy,
        Glyph::Lightning => Lucide::Zap,
        Glyph::Target => Lucide::Crosshair,
        Glyph::Chart => Lucide::ChartColumn,
        Glyph::History => Lucide::History,
        Glyph::Clock => Lucide::Clock3,
        Glyph::Gamepad => Lucide::Gamepad2,
        Glyph::Flame => Lucide::Flame,
        Glyph::Hourglass => Lucide::Hourglass,
    };
    native_lucide::icon(lucide, side, ink)
}

/// Icon and value in an existing semantic group; no fake control.
pub fn icon_text(kind: Glyph, size: f32, value: impl Into<String>, font: f32, weight: f32, ink: Color) -> El {
    row().gap(6.).center_y().child(glyph(kind,size,ink))
        .child(text(value.into()).font(TextStyle::new(font,weight)).color(ink))
}
