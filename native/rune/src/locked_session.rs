//! Presentation-safe locked status from PeaksBridge. The account badge and
//! progress are deliberately ignored: this projection carries no identity.
use crate::bridge_client::BridgeError;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiotSession {
    Active,
    SignedOut,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LockedStatus {
    pub session: RiotSession,
    pub running_games: usize,
}

impl LockedStatus {
    pub fn project(reply: &Value) -> Result<Self, BridgeError> {
        let session = match reply["sessionState"].as_str() {
            Some("active") => RiotSession::Active,
            // Current Python uses signed_out. These two older fixture
            // aliases still map to signed out, not an unavailable service.
            Some("signed_out" | "inactive" | "none") => RiotSession::SignedOut,
            Some("unavailable") => RiotSession::Unavailable,
            _ => return Err(BridgeError::InvalidResponse),
        };
        let running = reply["runningGames"]
            .as_array()
            .ok_or(BridgeError::InvalidResponse)?;
        if running.len() > 1000 || running.iter().any(|game| !game.is_string()) {
            return Err(BridgeError::InvalidResponse);
        }
        Ok(Self {
            session,
            running_games: running.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn distinguishes_signed_out_from_unavailable() {
        for (wire, expected) in [
            ("active", RiotSession::Active),
            ("signed_out", RiotSession::SignedOut),
            ("inactive", RiotSession::SignedOut),
            ("none", RiotSession::SignedOut),
            ("unavailable", RiotSession::Unavailable),
        ] {
            let result = LockedStatus::project(&json!({"sessionState":wire,"runningGames":[]}));
            assert_eq!(
                result,
                Ok(LockedStatus {
                    session: expected,
                    running_games: 0
                })
            );
        }
    }

    #[test]
    fn unknown_state_and_malformed_running_games_fail_closed() {
        for reply in [
            json!({"sessionState":"unknown","runningGames":[]}),
            json!({"sessionState":"active"}),
            json!({"sessionState":"active","runningGames":[{"name":"foo"}]}),
            json!({"sessionState":"active","runningGames":vec!["VALORANT";1001]}),
        ] {
            assert_eq!(
                LockedStatus::project(&reply),
                Err(BridgeError::InvalidResponse)
            );
        }
    }

    #[test]
    fn never_retains_or_logs_the_locked_badge_or_progress() {
        let result=LockedStatus::project(&json!({"sessionState":"active","runningGames":["VALORANT"],
            "account":{"id":"fixture-marker","riotId":"not-rendered-in-summary"},"gameLaunchUpdate":{"note":"not-rendered-in-summary"}})).unwrap();
        assert_eq!(
            result,
            LockedStatus {
                session: RiotSession::Active,
                running_games: 1
            }
        );
        let debug = format!("{result:?}");
        assert!(!debug.contains("fixture-marker") && !debug.contains("not-rendered-in-summary"));
    }
}
