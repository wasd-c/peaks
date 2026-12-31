//! Canonical immutable rank image payloads for existing preview consumers.
//! Game scoped IDs avoid conflating different rank artwork with the same name.
//! Keeping a single accessor preserves bytes and allows independent decode sizes.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RankArt {
    LeagueDiamond,
    LeagueEmerald,
    LeaguePlatinum,
    TftEmerald,
    ValAscendant1,
    ValAscendant2,
    ValAscendant3,
    ValDiamond1,
    ValDiamond2,
    ValDiamond3,
    ValGold2,
    ValImmortal1,
    ValImmortal2,
    #[cfg(feature = "product-read-ui")]
    LeagueBronze,
    #[cfg(feature = "product-read-ui")]
    LeagueChallenger,
    #[cfg(feature = "product-read-ui")]
    LeagueGold,
    #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
    LeagueGrandmaster,
    #[cfg(feature = "product-read-ui")]
    LeagueIron,
    #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
    LeagueMaster,
    #[cfg(feature = "product-read-ui")]
    LeagueSilver,
    #[cfg(feature = "product-read-ui")]
    TftBronze,
    #[cfg(feature = "product-read-ui")]
    TftChallenger,
    #[cfg(feature = "product-read-ui")]
    TftDiamond,
    #[cfg(feature = "product-read-ui")]
    TftGold,
    #[cfg(feature = "product-read-ui")]
    TftGrandmaster,
    #[cfg(feature = "product-read-ui")]
    TftIron,
    #[cfg(feature = "product-read-ui")]
    TftMaster,
    #[cfg(feature = "product-read-ui")]
    TftPlatinum,
    #[cfg(feature = "product-read-ui")]
    TftSilver,
    #[cfg(feature = "product-read-ui")]
    ValBronze1,
    #[cfg(feature = "product-read-ui")]
    ValBronze2,
    #[cfg(feature = "product-read-ui")]
    ValBronze3,
    #[cfg(feature = "product-read-ui")]
    ValGold1,
    #[cfg(feature = "product-read-ui")]
    ValGold3,
    #[cfg(feature = "product-read-ui")]
    ValImmortal3,
    #[cfg(feature = "product-read-ui")]
    ValIron1,
    #[cfg(feature = "product-read-ui")]
    ValIron2,
    #[cfg(feature = "product-read-ui")]
    ValIron3,
    #[cfg(feature = "product-read-ui")]
    ValPlatinum1,
    #[cfg(feature = "product-read-ui")]
    ValPlatinum2,
    #[cfg(feature = "product-read-ui")]
    ValPlatinum3,
    #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
    ValRadiant,
    #[cfg(feature = "product-read-ui")]
    ValSilver1,
    #[cfg(feature = "product-read-ui")]
    ValSilver2,
    #[cfg(feature = "product-read-ui")]
    ValSilver3,
    #[cfg(feature = "product-read-ui")]
    ValUnranked,
}

impl RankArt {
    /// Maps the product's validated game-specific rank projection to local art.
    /// A missing division of a tier with multiple badges is intentionally not guessed.
    #[cfg(feature = "product-read-ui")]
    pub(crate) fn for_rank(rank: crate::product_watchlist::Rank) -> Option<Self> {
        use crate::product_match_contract::MatchGame;
        match (rank.game, rank.tier, rank.division) {
            (MatchGame::League, 2, _) => Some(Self::LeagueBronze),
            (MatchGame::League, 12, _) => Some(Self::LeagueChallenger),
            (MatchGame::League, 7, _) => Some(Self::LeagueDiamond),
            (MatchGame::League, 6, _) => Some(Self::LeagueEmerald),
            (MatchGame::League, 4, _) => Some(Self::LeagueGold),
            (MatchGame::League, 11, _) => Some(Self::LeagueGrandmaster),
            (MatchGame::League, 1, _) => Some(Self::LeagueIron),
            (MatchGame::League, 10, _) => Some(Self::LeagueMaster),
            (MatchGame::League, 5, _) => Some(Self::LeaguePlatinum),
            (MatchGame::League, 3, _) => Some(Self::LeagueSilver),
            (MatchGame::Tft, 2, _) => Some(Self::TftBronze),
            (MatchGame::Tft, 12, _) => Some(Self::TftChallenger),
            (MatchGame::Tft, 7, _) => Some(Self::TftDiamond),
            (MatchGame::Tft, 6, _) => Some(Self::TftEmerald),
            (MatchGame::Tft, 4, _) => Some(Self::TftGold),
            (MatchGame::Tft, 11, _) => Some(Self::TftGrandmaster),
            (MatchGame::Tft, 1, _) => Some(Self::TftIron),
            (MatchGame::Tft, 10, _) => Some(Self::TftMaster),
            (MatchGame::Tft, 5, _) => Some(Self::TftPlatinum),
            (MatchGame::Tft, 3, _) => Some(Self::TftSilver),
            (MatchGame::Valorant, 8, Some("1")) => Some(Self::ValAscendant1),
            (MatchGame::Valorant, 8, Some("2")) => Some(Self::ValAscendant2),
            (MatchGame::Valorant, 8, Some("3")) => Some(Self::ValAscendant3),
            (MatchGame::Valorant, 2, Some("1")) => Some(Self::ValBronze1),
            (MatchGame::Valorant, 2, Some("2")) => Some(Self::ValBronze2),
            (MatchGame::Valorant, 2, Some("3")) => Some(Self::ValBronze3),
            (MatchGame::Valorant, 7, Some("1")) => Some(Self::ValDiamond1),
            (MatchGame::Valorant, 7, Some("2")) => Some(Self::ValDiamond2),
            (MatchGame::Valorant, 7, Some("3")) => Some(Self::ValDiamond3),
            (MatchGame::Valorant, 4, Some("1")) => Some(Self::ValGold1),
            (MatchGame::Valorant, 4, Some("2")) => Some(Self::ValGold2),
            (MatchGame::Valorant, 4, Some("3")) => Some(Self::ValGold3),
            (MatchGame::Valorant, 9, Some("1")) => Some(Self::ValImmortal1),
            (MatchGame::Valorant, 9, Some("2")) => Some(Self::ValImmortal2),
            (MatchGame::Valorant, 9, Some("3")) => Some(Self::ValImmortal3),
            (MatchGame::Valorant, 1, Some("1")) => Some(Self::ValIron1),
            (MatchGame::Valorant, 1, Some("2")) => Some(Self::ValIron2),
            (MatchGame::Valorant, 1, Some("3")) => Some(Self::ValIron3),
            (MatchGame::Valorant, 5, Some("1")) => Some(Self::ValPlatinum1),
            (MatchGame::Valorant, 5, Some("2")) => Some(Self::ValPlatinum2),
            (MatchGame::Valorant, 5, Some("3")) => Some(Self::ValPlatinum3),
            (MatchGame::Valorant, 13, None | Some("1" | "2" | "3")) => Some(Self::ValRadiant),
            (MatchGame::Valorant, 3, Some("1")) => Some(Self::ValSilver1),
            (MatchGame::Valorant, 3, Some("2")) => Some(Self::ValSilver2),
            (MatchGame::Valorant, 3, Some("3")) => Some(Self::ValSilver3),
            (MatchGame::Valorant, 0, None | Some("1" | "2" | "3")) => Some(Self::ValUnranked),
            _ => None,
        }
    }

    #[inline(never)]
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::LeagueDiamond => include_art!("src/peaks/ui/assets/riot/lol/ranks/diamond.png"),
            Self::LeagueEmerald => include_art!("src/peaks/ui/assets/riot/lol/ranks/emerald.png"),
            Self::LeaguePlatinum => include_art!("src/peaks/ui/assets/riot/lol/ranks/platinum.png"),
            Self::TftEmerald => include_art!("src/peaks/ui/assets/riot/tft/ranks/emerald.png"),
            Self::ValAscendant1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/ascendant-1.png"),
            Self::ValAscendant2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/ascendant-2.png"),
            Self::ValAscendant3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/ascendant-3.png"),
            Self::ValDiamond1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/diamond-1.png"),
            Self::ValDiamond2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/diamond-2.png"),
            Self::ValDiamond3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/diamond-3.png"),
            Self::ValGold2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/gold-2.png"),
            Self::ValImmortal1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/immortal-1.png"),
            Self::ValImmortal2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/immortal-2.png"),
            #[cfg(feature = "product-read-ui")]
            Self::LeagueBronze => include_art!("src/peaks/ui/assets/riot/lol/ranks/bronze.png"),
            #[cfg(feature = "product-read-ui")]
            Self::LeagueChallenger => include_art!("src/peaks/ui/assets/riot/lol/ranks/challenger.png"),
            #[cfg(feature = "product-read-ui")]
            Self::LeagueGold => include_art!("src/peaks/ui/assets/riot/lol/ranks/gold.png"),
            #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
            Self::LeagueGrandmaster => include_art!("src/peaks/ui/assets/riot/lol/ranks/grandmaster.png"),
            #[cfg(feature = "product-read-ui")]
            Self::LeagueIron => include_art!("src/peaks/ui/assets/riot/lol/ranks/iron.png"),
            #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
            Self::LeagueMaster => include_art!("src/peaks/ui/assets/riot/lol/ranks/master.png"),
            #[cfg(feature = "product-read-ui")]
            Self::LeagueSilver => include_art!("src/peaks/ui/assets/riot/lol/ranks/silver.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftBronze => include_art!("src/peaks/ui/assets/riot/tft/ranks/bronze.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftChallenger => include_art!("src/peaks/ui/assets/riot/tft/ranks/challenger.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftDiamond => include_art!("src/peaks/ui/assets/riot/tft/ranks/diamond.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftGold => include_art!("src/peaks/ui/assets/riot/tft/ranks/gold.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftGrandmaster => include_art!("src/peaks/ui/assets/riot/tft/ranks/grandmaster.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftIron => include_art!("src/peaks/ui/assets/riot/tft/ranks/iron.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftMaster => include_art!("src/peaks/ui/assets/riot/tft/ranks/master.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftPlatinum => include_art!("src/peaks/ui/assets/riot/tft/ranks/platinum.png"),
            #[cfg(feature = "product-read-ui")]
            Self::TftSilver => include_art!("src/peaks/ui/assets/riot/tft/ranks/silver.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValBronze1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/bronze-1.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValBronze2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/bronze-2.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValBronze3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/bronze-3.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValGold1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/gold-1.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValGold3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/gold-3.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValImmortal3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/immortal-3.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValIron1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/iron-1.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValIron2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/iron-2.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValIron3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/iron-3.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValPlatinum1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/platinum-1.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValPlatinum2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/platinum-2.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValPlatinum3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/platinum-3.png"),
            #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
            Self::ValRadiant => include_art!("src/peaks/ui/assets/riot/valorant/ranks/radiant.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValSilver1 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/silver-1.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValSilver2 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/silver-2.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValSilver3 => include_art!("src/peaks/ui/assets/riot/valorant/ranks/silver-3.png"),
            #[cfg(feature = "product-read-ui")]
            Self::ValUnranked => include_art!("src/peaks/ui/assets/riot/valorant/ranks/unranked.png"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "product-read-ui")]
    #[test]
    fn product_rank_mapping_covers_every_local_game_asset_without_guessing() {
        use crate::{product_match_contract::MatchGame, product_watchlist::Rank};
        let rank = |game,tier,division| Rank { game, tier, division, rating: None, leaderboard: None };
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 2, None)), Some(RankArt::LeagueBronze));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 12, None)), Some(RankArt::LeagueChallenger));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 7, None)), Some(RankArt::LeagueDiamond));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 6, None)), Some(RankArt::LeagueEmerald));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 4, None)), Some(RankArt::LeagueGold));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 11, None)), Some(RankArt::LeagueGrandmaster));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 1, None)), Some(RankArt::LeagueIron));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 10, None)), Some(RankArt::LeagueMaster));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 5, None)), Some(RankArt::LeaguePlatinum));
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 3, None)), Some(RankArt::LeagueSilver));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 2, None)), Some(RankArt::TftBronze));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 12, None)), Some(RankArt::TftChallenger));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 7, None)), Some(RankArt::TftDiamond));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 6, None)), Some(RankArt::TftEmerald));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 4, None)), Some(RankArt::TftGold));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 11, None)), Some(RankArt::TftGrandmaster));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 1, None)), Some(RankArt::TftIron));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 10, None)), Some(RankArt::TftMaster));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 5, None)), Some(RankArt::TftPlatinum));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Tft, 3, None)), Some(RankArt::TftSilver));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 8, Some("1"))), Some(RankArt::ValAscendant1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 8, Some("2"))), Some(RankArt::ValAscendant2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 8, Some("3"))), Some(RankArt::ValAscendant3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 2, Some("1"))), Some(RankArt::ValBronze1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 2, Some("2"))), Some(RankArt::ValBronze2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 2, Some("3"))), Some(RankArt::ValBronze3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 7, Some("1"))), Some(RankArt::ValDiamond1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 7, Some("2"))), Some(RankArt::ValDiamond2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 7, Some("3"))), Some(RankArt::ValDiamond3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 4, Some("1"))), Some(RankArt::ValGold1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 4, Some("2"))), Some(RankArt::ValGold2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 4, Some("3"))), Some(RankArt::ValGold3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 9, Some("1"))), Some(RankArt::ValImmortal1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 9, Some("2"))), Some(RankArt::ValImmortal2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 9, Some("3"))), Some(RankArt::ValImmortal3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 1, Some("1"))), Some(RankArt::ValIron1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 1, Some("2"))), Some(RankArt::ValIron2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 1, Some("3"))), Some(RankArt::ValIron3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 5, Some("1"))), Some(RankArt::ValPlatinum1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 5, Some("2"))), Some(RankArt::ValPlatinum2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 5, Some("3"))), Some(RankArt::ValPlatinum3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 13, None)), Some(RankArt::ValRadiant));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 3, Some("1"))), Some(RankArt::ValSilver1));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 3, Some("2"))), Some(RankArt::ValSilver2));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 3, Some("3"))), Some(RankArt::ValSilver3));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 0, None)), Some(RankArt::ValUnranked));
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 7, None)), None);
        assert_eq!(RankArt::for_rank(rank(MatchGame::Valorant, 6, Some("2"))), None);
        assert_eq!(RankArt::for_rank(rank(MatchGame::League, 8, None)), None);
        assert_eq!(RankArt::for_rank(rank(MatchGame::Other, 7, Some("2"))), None);
    }
    #[test]
    fn game_scoped_rank_payloads_keep_selected_bytes() {
        assert_eq!(RankArt::LeagueDiamond.bytes(), include_art!("src/peaks/ui/assets/riot/lol/ranks/diamond.png"));
        assert_eq!(RankArt::LeagueEmerald.bytes(), include_art!("src/peaks/ui/assets/riot/lol/ranks/emerald.png"));
        assert_eq!(RankArt::LeaguePlatinum.bytes(), include_art!("src/peaks/ui/assets/riot/lol/ranks/platinum.png"));
        assert_eq!(RankArt::TftEmerald.bytes(), include_art!("src/peaks/ui/assets/riot/tft/ranks/emerald.png"));
        assert_eq!(RankArt::ValAscendant1.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/ascendant-1.png"));
        assert_eq!(RankArt::ValAscendant2.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/ascendant-2.png"));
        assert_eq!(RankArt::ValAscendant3.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/ascendant-3.png"));
        assert_eq!(RankArt::ValDiamond1.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/diamond-1.png"));
        assert_eq!(RankArt::ValDiamond2.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/diamond-2.png"));
        assert_eq!(RankArt::ValDiamond3.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/diamond-3.png"));
        assert_eq!(RankArt::ValGold2.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/gold-2.png"));
        assert_eq!(RankArt::ValImmortal1.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/immortal-1.png"));
        assert_eq!(RankArt::ValImmortal2.bytes(), include_art!("src/peaks/ui/assets/riot/valorant/ranks/immortal-2.png"));
        assert_ne!(RankArt::LeagueEmerald.bytes(), RankArt::TftEmerald.bytes());
    }
}
