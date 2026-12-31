//! Read-only Games preference summary, using the existing state receipt.
use super::{
    Locale,
    settings_view::{Glyph, rule, tile, value},
};
use crate::{
    product_game_launch::LaunchGame,
    product_game_preferences::{GamePreferences, LaunchMode},
};
use rune::{El, col};

pub(super) fn view(l: Locale, data: GamePreferences, narrow: bool) -> El {
    let title = l.text(["Games", "Jeux", "\u{AC8C}\u{C784}"]);
    let unavailable = l.text([
        "Not reported",
        "Non renseign\u{E9}",
        "\u{C815}\u{BCF4} \u{C5C6}\u{C74C}",
    ]);
    let mode = match data.mode {
        Some(LaunchMode::Favorite) => l.text([
            "Favorite game",
            "Jeu favori",
            "\u{C120}\u{D638} \u{AC8C}\u{C784}",
        ]),
        Some(LaunchMode::Ask) => l.text([
            "Ask every time",
            "Demander \u{E0} chaque fois",
            "\u{B9E4}\u{BC88} \u{BB3B}\u{AE30}",
        ]),
        Some(LaunchMode::Off) => {
            l.text(["No game", "Aucun jeu", "\u{AC8C}\u{C784} \u{C5C6}\u{C74C}"])
        }
        None => unavailable,
    };
    let favorite = match data.favorite {
        Some(LaunchGame::Valorant) => "VALORANT",
        Some(LaunchGame::League) => "League of Legends",
        Some(LaunchGame::Tft) => "Teamfight Tactics",
        None => unavailable,
    };
    col()
        .key("product-games-preferences")
        .role("region")
        .label(title)
        .w_full()
        .child(tile(
            Glyph::Rocket,
            l.text([
                "Game launch on sign-in",
                "Lancement du jeu \u{E0} la connexion",
                "\u{B85C}\u{ADF8}\u{C778} \u{C2DC} \u{AC8C}\u{C784} \u{C2E4}\u{D589}",
            ]),
            None,
            value(l, "product-game-launch-mode", Some(mode.into()), true),
            narrow,
        ))
        .child(rule())
        .child(tile(
            Glyph::Game,
            l.text([
                "Favorite game",
                "Jeu favori",
                "\u{C120}\u{D638} \u{AC8C}\u{C784}",
            ]),
            None,
            value(l, "product-game-favorite", Some(favorite.into()), true),
            narrow,
        ))
}
