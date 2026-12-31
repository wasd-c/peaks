//! Presentation-only Settings projection. No settings request, launch command,
//! default replacement, or profile persistence originates here.
use crate::product_game_launch::LaunchGame;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LaunchMode {
    Favorite,
    Ask,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GamePreferences {
    pub mode: Option<LaunchMode>,
    pub favorite: Option<LaunchGame>,
}

impl GamePreferences {
    pub(crate) fn project(state: &Value) -> Self {
        let Some(settings) = state.get("settings").and_then(Value::as_object) else {
            return Self::default();
        };
        let mode = match settings.get("gameLaunchMode") {
            // Electron's modern explicit selector is authoritative. Old
            // bool-only snapshots may supply the fallback, not an unknown
            // modern value. No absent wire field becomes a confirmed default.
            None | Some(Value::Null) => settings
                .get("autoLaunchFavoriteGame")
                .and_then(Value::as_bool)
                .map(|enabled| {
                    if enabled {
                        LaunchMode::Favorite
                    } else {
                        LaunchMode::Off
                    }
                }),
            Some(Value::String(mode)) => match mode.as_str() {
                "favorite" => Some(LaunchMode::Favorite),
                "ask" => Some(LaunchMode::Ask),
                "off" => Some(LaunchMode::Off),
                _ => None,
            },
            Some(_) => None,
        };
        let favorite = match settings.get("favoriteGame").and_then(Value::as_str) {
            Some("VALORANT") => Some(LaunchGame::Valorant),
            Some("League of Legends") => Some(LaunchGame::League),
            Some("Teamfight Tactics") => Some(LaunchGame::Tft),
            _ => None,
        };
        Self { mode, favorite }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings_game_preferences_modern_selector_wins_over_legacy_flag() {
        for (wire, mode, old) in [
            ("favorite", LaunchMode::Favorite, false),
            ("ask", LaunchMode::Ask, true),
            ("off", LaunchMode::Off, true),
        ] {
            for (game, expected) in [
                ("VALORANT", LaunchGame::Valorant),
                ("League of Legends", LaunchGame::League),
                ("Teamfight Tactics", LaunchGame::Tft),
            ] {
                assert_eq!(
                    GamePreferences::project(&json!({"settings":{
                        "gameLaunchMode":wire,"autoLaunchFavoriteGame":old,
                        "favoriteGame":game,"apiKey":"private-marker"
                    }})),
                    GamePreferences {
                        mode: Some(mode),
                        favorite: Some(expected)
                    }
                );
            }
        }
    }

    #[test]
    fn settings_game_preferences_legacy_only_and_malformed_fields_do_not_invent_values() {
        for (flag, expected) in [(true, LaunchMode::Favorite), (false, LaunchMode::Off)] {
            assert_eq!(
                GamePreferences::project(&json!({"settings":{
                    "autoLaunchFavoriteGame":flag
                }}))
                .mode,
                Some(expected)
            );
            assert_eq!(
                GamePreferences::project(&json!({"settings":{
                    "gameLaunchMode":null,"autoLaunchFavoriteGame":flag,"favoriteGame":null
                }})),
                GamePreferences {
                    mode: Some(expected),
                    favorite: None
                }
            );
        }
        for wire in [
            json!({}),
            json!({"settings":{}}),
            json!({"settings":null}),
            json!({"settings":{"gameLaunchMode":"private-marker","favoriteGame":"wrong","autoLaunchFavoriteGame":true}}),
            json!({"settings":{"gameLaunchMode":1,"autoLaunchFavoriteGame":true}}),
            json!({"settings":{"autoLaunchFavoriteGame":"false","favoriteGame":false}}),
        ] {
            assert_eq!(GamePreferences::project(&wire), GamePreferences::default());
        }
    }
}
