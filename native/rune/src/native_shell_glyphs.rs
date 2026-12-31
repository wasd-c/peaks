//! Presentation-only vector icons shared by the shell and account views.
use rune::{Color, El};
use crate::native_lucide::{self, Glyph as Lucide};

#[derive(Clone, Copy)]
pub enum Glyph {
    Accounts,
    Search,
    Players,
    Live,
    Optimization,
    Settings,
    PanelLeft,
    Grid,
    Carousel,
    Edit,
    Play,
    SignOut,
    Shield,
    User,
    ChevronUp,
    ChevronDown,
    Plus,
    Lock,
    Status,
    Disconnected,
    Connecting,
}

pub fn icon(kind: Glyph, side: f32, color: Color) -> El {
    let glyph = match kind {
        Glyph::Accounts => Lucide::Fingerprint,
        Glyph::Search => Lucide::Search,
        Glyph::Players => Lucide::UsersRound,
        Glyph::Live => Lucide::Crosshair,
        Glyph::Optimization => Lucide::Zap,
        Glyph::Settings => Lucide::Settings2,
        Glyph::PanelLeft => Lucide::PanelLeft,
        Glyph::Grid => Lucide::Grid2x2,
        Glyph::Carousel => Lucide::GalleryHorizontal,
        Glyph::Edit => Lucide::PencilLine,
        Glyph::Play => Lucide::Play,
        Glyph::SignOut => Lucide::LogOut,
        Glyph::Shield => Lucide::ShieldCheck,
        Glyph::User => Lucide::UserRound,
        Glyph::ChevronUp => Lucide::ChevronUp,
        Glyph::ChevronDown => Lucide::ChevronDown,
        Glyph::Plus => Lucide::Plus,
        Glyph::Lock => Lucide::LockKeyhole,
        Glyph::Status => Lucide::CircleCheck,
        Glyph::Disconnected => Lucide::MonitorOff,
        Glyph::Connecting => Lucide::Clock3,
    };
    native_lucide::icon(glyph, side, color)
}
