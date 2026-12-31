//! Rank tooltip presentation for the Accounts grid.
use crate::{
    product_match_contract::MatchGame,
    product_read_view::{Locale, watchlist_view},
    product_watchlist::Rank,
    theme,
};
use rune::Color;

pub(super) fn name(locale: Locale, rank: Rank) -> String {
    watchlist_view::rank_label(
        locale,
        &Rank {
            rating: None,
            leaderboard: None,
            ..rank
        },
    )
}

/// Match the game's crest, keeping the lettering legible on a dark tooltip.
pub(super) fn tint(rank: Rank) -> Color {
    Color::srgb(match (rank.game, rank.tier) {
        (MatchGame::Valorant, 4) => 0xffd170,
        (MatchGame::Valorant, 5) => 0x81dcfa,
        (MatchGame::Valorant, 7) => 0xd99bff,
        (_, 1) => 0xc3b6b0,  // Iron
        (_, 2) => 0xeda479,  // Bronze
        (_, 3) => 0xc1d5e9,  // Silver
        (_, 4) => 0xffcf70,  // Gold
        (_, 5) => 0x62d8d1,  // Platinum
        (_, 6) => 0x53e4ae,  // Emerald
        (_, 7) => 0x88caff,  // Diamond
        (_, 8) => 0x67f0ac,  // Ascendant
        (_, 9) => 0xff7495,  // Immortal
        (_, 10) => 0xdc96ff, // Master
        (_, 11) => 0xff827b, // Grandmaster
        (_, 12) => 0x91e4ff, // Challenger
        (_, 13) => 0xffed9b, // Radiant
        _ => return theme::secondary(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diamond_uses_each_games_color_and_division() {
        let valorant = Rank::valorant(19).unwrap();
        let league = Rank {
            game: MatchGame::League,
            division: Some("II"),
            ..valorant
        };
        let tft = Rank {
            game: MatchGame::Tft,
            ..league
        };
        assert_eq!(name(Locale::En, valorant), "Diamond 2");
        assert_eq!(name(Locale::Fr, league), "Diamant II");
        assert_eq!(name(Locale::Ko, tft), "다이아몬드 II");
        assert_eq!(tint(valorant), Color::srgb(0xd99bff));
        assert_eq!(tint(league), Color::srgb(0x88caff));
        assert_eq!(tint(tft), tint(league));
    }

    #[test]
    fn tooltip_omits_rating_and_leaderboard_position() {
        let radiant = Rank {
            rating: Some(550),
            leaderboard: Some(42),
            ..Rank::valorant(27).unwrap()
        };
        assert_eq!(name(Locale::En, radiant), "Radiant");
        assert_eq!(tint(Rank::valorant(0).unwrap()), theme::secondary());
    }
}
