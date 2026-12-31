//! Presentation fields from the authoritative owned snapshot, independent
//! of the fixture renderer. No wire handle or service action in this type.
#[cfg(feature = "product-read-ui")]
use crate::native_portrait_catalog::{Game as PortraitGame, Id as PortraitId};
use crate::{
    product_match_contract::MatchGame,
    product_watchlist::{Rank, player_label, project_ranks, safe_display_char},
};
use serde_json::Value;

const GAME_ORDER: [MatchGame; 3] = [MatchGame::League, MatchGame::Valorant, MatchGame::Tft];

#[derive(Clone)]
pub(crate) struct AccountCard {
    #[cfg(feature = "dev-vault")]
    pub alias: Option<String>,
    #[cfg(feature = "dev-vault")]
    pub riot: Option<String>,
    #[cfg(feature = "dev-vault")]
    pub region: Option<String>,
    #[cfg(feature = "dev-vault")]
    pub level: Option<u64>,
    title: Option<String>,
    pub ranks: Vec<Rank>,
    // Presentation only. This never enables retrieving an authenticator code.
    pub authenticator_available: bool,
    #[cfg(feature = "product-read-ui")]
    pub portrait: Option<PortraitId>,
    #[cfg(feature = "dev-vault")]
    pub automatic: Option<PortraitId>,
    #[cfg(feature = "dev-vault")]
    pub equipped: [Option<crate::daily_art::Equipped>; 2],
    #[cfg(feature = "product-read-ui")]
    pub appearance: Appearance,
}

/// These are presentation preferences, not mutation permissions. The existing
/// backend intentionally omits an inherited favorite and automatic icon, and
/// clears an empty nickname by removing the key. Invalid present values do
/// not become defaults.
#[cfg(feature = "product-read-ui")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FavoriteAppearance {
    Global,
    Ask,
    Game(MatchGame),
    Unknown,
}
#[cfg(feature = "product-read-ui")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NicknameAppearance {
    None,
    Saved,
    Unknown,
}
#[cfg(feature = "product-read-ui")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PortraitAppearance {
    Automatic,
    Catalogue(PortraitId),
    Equipped(PortraitGame),
    Unknown,
}
#[cfg(feature = "product-read-ui")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Appearance {
    pub nickname: NicknameAppearance,
    pub favorite: FavoriteAppearance,
    pub portrait: PortraitAppearance,
}
#[cfg(feature = "product-read-ui")]
impl Appearance {
    fn project(row: &Value, portrait: Option<PortraitId>) -> Self {
        let nickname = match row.get("nickname") {
            None | Some(Value::Null) => NicknameAppearance::None,
            Some(Value::String(s)) if s.is_empty() => NicknameAppearance::None,
            Some(value) if nickname(value).is_some() => NicknameAppearance::Saved,
            _ => NicknameAppearance::Unknown,
        };
        let favorite = match row.get("favoriteGame") {
            None | Some(Value::Null) => FavoriteAppearance::Global,
            Some(Value::String(game)) => match game.as_str() {
                "ask" => FavoriteAppearance::Ask,
                "VALORANT" => FavoriteAppearance::Game(MatchGame::Valorant),
                "League of Legends" => FavoriteAppearance::Game(MatchGame::League),
                "Teamfight Tactics" => FavoriteAppearance::Game(MatchGame::Tft),
                _ => FavoriteAppearance::Unknown,
            },
            _ => FavoriteAppearance::Unknown,
        };
        let portrait = match row.get("accountIcon") {
            None | Some(Value::Null) => PortraitAppearance::Automatic,
            Some(value) => {
                if let Some(id) = portrait {
                    PortraitAppearance::Catalogue(id)
                } else if value.as_object().is_some_and(|o| o.len() == 2)
                    && value["characterId"] == "@equipped"
                {
                    match value["game"].as_str() {
                        Some("VALORANT") => PortraitAppearance::Equipped(PortraitGame::Valorant),
                        Some("League of Legends") => {
                            PortraitAppearance::Equipped(PortraitGame::League)
                        }
                        _ => PortraitAppearance::Unknown,
                    }
                } else {
                    PortraitAppearance::Unknown
                }
            }
        };
        Self {
            nickname,
            favorite,
            portrait,
        }
    }
}

fn nickname(value: &Value) -> Option<&str> {
    let text = value.as_str()?;
    // Validate before trimming; a multiline or directional name cannot
    // become permitted solely because the invalid part is at an edge.
    if text.len() > 256 || !text.chars().all(safe_display_char) {
        return None;
    }
    let text = text.trim();
    (!text.is_empty() && text.chars().take(65).count() <= 64).then_some(text)
}

impl AccountCard {
    pub(crate) fn project(row: &Value) -> Option<Self> {
        if row["owned"] != true {
            return None;
        }
        let mut ranks = project_ranks(row, &GAME_ORDER);
        ranks.sort_by_key(|r| GAME_ORDER.iter().position(|g| *g == r.game));
        // Keep only the rendered game-name part, never the hidden tag.
        // Legacy rows without a verified tag use the numbered fallback.
        let title = nickname(&row["nickname"])
            .or_else(|| {
                player_label(&row["riotId"])
                    .and_then(|id| id.split_once('#').map(|(game_name, _)| game_name))
            })
            .map(str::to_owned);
        #[cfg(feature = "product-read-ui")]
        let portrait = Self::project_portrait(&row["accountIcon"]);
        #[cfg(feature = "dev-vault")]
        let automatic = match row["autoPortrait"]["game"].as_str() {
            Some("VALORANT") => Some(PortraitGame::Valorant),
            Some("League of Legends") => Some(PortraitGame::League),
            _ => None,
        }
        .and_then(|game| {
            PortraitId::from_history(game, row["autoPortrait"]["characterId"].as_str()?)
        });
        Some(Self {
            #[cfg(feature = "dev-vault")]
            alias: nickname(&row["nickname"]).map(str::to_owned),
            #[cfg(feature = "dev-vault")]
            riot: player_label(&row["riotId"]).map(|v| v.to_owned()),
            #[cfg(feature = "dev-vault")]
            region: row["region"]
                .as_str()
                .filter(|v| v.len() <= 8 && v.bytes().all(|b| b.is_ascii_alphanumeric()))
                .map(str::to_uppercase),
            #[cfg(feature = "dev-vault")]
            level: row["level"].as_u64().filter(|n| *n > 0 && *n <= 100000),
            title,
            ranks,
            authenticator_available: row["hasTotp"] == true,
            #[cfg(all(feature = "product-read-ui", not(feature = "dev-vault")))]
            portrait,
            #[cfg(feature = "dev-vault")]
            portrait: portrait.or(automatic),
            #[cfg(feature = "dev-vault")]
            automatic,
            #[cfg(feature = "dev-vault")]
            equipped: [PortraitGame::Valorant, PortraitGame::League]
                .map(|game| crate::daily_art::Equipped::project(row, game)),
            #[cfg(feature = "product-read-ui")]
            appearance: Appearance::project(row, portrait),
        })
    }

    #[cfg(feature = "product-read-ui")]
    fn project_portrait(value: &Value) -> Option<PortraitId> {
        // The bridge persists a game/character tuple, not an asset path. In
        // particular @equipped is a different capability; never resolve it here.
        let game = match value["game"].as_str()? {
            "VALORANT" => PortraitGame::Valorant,
            "League of Legends" => PortraitGame::League,
            _ => return None,
        };
        PortraitId::resolve(game, value["characterId"].as_str()?)
    }

    #[cfg(feature = "dev-vault")]
    pub fn equipped_for(&self, game: PortraitGame) -> Option<crate::daily_art::Equipped> {
        self.equipped[usize::from(game == PortraitGame::League)]
    }

    #[cfg(feature = "dev-vault")]
    pub fn selected_art(&self) -> Option<crate::daily_art::Equipped> {
        match self.appearance.portrait {
            PortraitAppearance::Equipped(game) => self.equipped_for(game),
            _ => None,
        }
    }

    pub(crate) fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn card_order_uses_real_structured_game_values_and_preserves_zero() {
        let result = AccountCard::project(&json!({
            "owned":true,"nickname":"Mon compte","riotId":"Crépuscule#ALT","id":"never on a card",
            "ranks":[{"game":"VALORANT","tier":"ascendant","division":"II","rating":74},
                     {"game":"League of Legends","tier":"diamond","division":"IV","rating":0},
                     {"game":"Teamfight Tactics","tier":"emerald","division":"II","rating":null}]
        }))
        .unwrap();
        assert_eq!(result.title(), Some("Mon compte"));
        assert_eq!(
            result
                .ranks
                .iter()
                .map(|rank| rank.game)
                .collect::<Vec<_>>(),
            GAME_ORDER
        );
        assert_eq!(result.ranks[0].rating, Some(0));
        assert_eq!(result.ranks[1].division, Some("2"));
        assert_eq!(result.ranks[2].rating, None);
    }

    #[test]
    fn missing_ownership_never_grants_visible_identity_and_bad_labels_fall_back() {
        assert!(AccountCard::project(&json!({"riotId":"Alias#TAG"})).is_none());
        assert!(AccountCard::project(&json!({"owned":false,"riotId":"Alias#TAG"})).is_none());
        let bad = AccountCard::project(
            &json!({"owned":true,"nickname":"\nSpoof","riotId":"https://alt#token"}),
        )
        .unwrap();
        assert!(bad.title().is_none());
        let result = AccountCard::project(
            &json!({"owned":true,"nickname":"  ","riotId":"남쪽#KR","ranks":[
            {"game":"League of Legends","tier":"bogus","rating":0}]}),
        )
        .unwrap();
        assert_eq!(result.title(), Some("남쪽"));
        assert!(result.ranks.is_empty());
    }

    #[cfg(feature = "product-read-ui")]
    #[test]
    fn only_owned_fixed_character_portraits_are_projected() {
        let portrait = |game, input| {
            AccountCard::project(&json!({
                "owned":true, "accountIcon":{"game":game,"characterId":input}
            }))
            .and_then(|card| card.portrait)
        };
        assert!(portrait("League of Legends", "Ahri").is_some());
        for invalid in [
            "@equipped",
            "Ahri.png",
            "../Ahri",
            "https://fake/Ahri.png",
            "NewChampion",
        ] {
            assert_eq!(portrait("League of Legends", invalid), None);
        }
        assert_eq!(portrait("Teamfight Tactics", "Ahri"), None);
        assert!(
            AccountCard::project(&json!({"owned":false,
            "accountIcon":{"game":"League of Legends","characterId":"Ahri"}}))
            .is_none()
        );
    }

    #[cfg(feature = "product-read-ui")]
    #[test]
    fn appearance_projection_is_closed_and_never_treats_invalid_values_as_defaults() {
        let empty = AccountCard::project(&json!({"owned":true})).unwrap();
        assert_eq!(
            empty.appearance,
            Appearance {
                nickname: NicknameAppearance::None,
                favorite: FavoriteAppearance::Global,
                portrait: PortraitAppearance::Automatic
            }
        );
        let selected=AccountCard::project(&json!({"owned":true,"nickname":"Custom","favoriteGame":"ask","accountIcon":{"game":"VALORANT","characterId":"@equipped"}})).unwrap();
        assert_eq!(
            selected.appearance,
            Appearance {
                nickname: NicknameAppearance::Saved,
                favorite: FavoriteAppearance::Ask,
                portrait: PortraitAppearance::Equipped(PortraitGame::Valorant)
            }
        );
        assert_eq!(selected.portrait, None);
        let invalid=AccountCard::project(&json!({"owned":true,"nickname":"\nHidden","favoriteGame":"bogus","accountIcon":{"game":"VALORANT","characterId":"../hidden"}})).unwrap();
        assert_eq!(
            invalid.appearance,
            Appearance {
                nickname: NicknameAppearance::Unknown,
                favorite: FavoriteAppearance::Unknown,
                portrait: PortraitAppearance::Unknown
            }
        );
        assert_eq!(invalid.title(), None);
        assert!(AccountCard::project(&json!({"owned":false,"nickname":"hidden"})).is_none());
    }
}
