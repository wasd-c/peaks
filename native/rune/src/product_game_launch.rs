//! Presentation-only game launch progress retained from an authorized
//! unlocked state snapshot. No identifiers, error text, commands or OS calls.
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchGame {
    Valorant,
    League,
    Tft,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchPhase {
    Waiting,
    Launched,
    Failed,
    Reconnect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameLaunchProgress {
    pub game: LaunchGame,
    pub phase: LaunchPhase,
}

/// The status is an optional presentation hint. Old replies with just the
/// event still work; malformed or contradictory hints never invalidate an
/// otherwise authorized roster or become user-facing messages.
pub(crate) fn project(reply: &Value) -> Option<GameLaunchProgress> {
    let update = reply.get("gameLaunchUpdate")?.as_object()?;
    // The pinned bridge writes Game.label; no user-controlled text is stored.
    let game = match update.get("game")?.as_str()? {
        "VALORANT" => LaunchGame::Valorant,
        "League of Legends" => LaunchGame::League,
        "Teamfight Tactics" => LaunchGame::Tft,
        _ => return None,
    };
    let phase = match update.get("phase")?.as_str()? {
        "waiting" => LaunchPhase::Waiting,
        "launched" => LaunchPhase::Launched,
        "failed" => LaunchPhase::Failed,
        "reconnect" => LaunchPhase::Reconnect,
        _ => return None,
    };
    // Waiting is the only phase the bridge may emit with a pending launch.
    if let Some(pending) = reply.get("gameLaunchPending")
        && pending.as_bool()? != (phase == LaunchPhase::Waiting)
    {
        return None;
    }
    Some(GameLaunchProgress { game, phase })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn supports_all_three_game_labels_and_all_four_actual_phases() {
        for (wire_game, game) in [
            ("VALORANT", LaunchGame::Valorant),
            ("League of Legends", LaunchGame::League),
            ("Teamfight Tactics", LaunchGame::Tft),
        ] {
            for (wire_phase, phase) in [
                ("waiting", LaunchPhase::Waiting),
                ("launched", LaunchPhase::Launched),
                ("failed", LaunchPhase::Failed),
                ("reconnect", LaunchPhase::Reconnect),
            ] {
                let wire = json!({
                    "gameLaunchPending":phase == LaunchPhase::Waiting,
                    "gameLaunchUpdate":{
                        "game":wire_game, "phase":wire_phase, "identity":"not-for-ui",
                        "operationWarning":"not-for-ui", "error":"not-for-ui"
                    }
                });
                let progress = project(&wire).unwrap();
                assert_eq!(progress, GameLaunchProgress { game, phase });
                assert!(!format!("{progress:?}").contains("not-for-ui"));
                assert_eq!(
                    project(&json!({"gameLaunchUpdate":{"game":wire_game,"phase":wire_phase}})),
                    Some(progress)
                );
            }
        }
    }

    #[test]
    fn absent_unknown_or_contradictory_hint_is_not_a_launch_event() {
        for wire in [
            json!({}),
            json!({"gameLaunchPending":true}),
            json!({"gameLaunchPending":true,"gameLaunchUpdate":null}),
            json!({"gameLaunchUpdate":[]}),
            json!({"gameLaunchUpdate":{"game":"player#TAG","phase":"launched"}}),
            json!({"gameLaunchUpdate":{"game":"VALORANT","phase":"player#TAG"}}),
            json!({"gameLaunchUpdate":{"game":"VALORANT","phase":"waiting"},"gameLaunchPending":false}),
            json!({"gameLaunchUpdate":{"game":"VALORANT","phase":"failed"},"gameLaunchPending":true}),
            json!({"gameLaunchUpdate":{"game":"VALORANT","phase":"launched"},"gameLaunchPending":"false"}),
            json!({"gameLaunchUpdate":{"game":"VALORANT","phase":"reconnect"},"gameLaunchPending":null}),
        ] {
            assert_eq!(project(&wire), None);
        }
    }
}
