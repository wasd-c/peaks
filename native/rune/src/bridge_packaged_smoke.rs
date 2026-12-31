//! Explicit read-only smoke. Only an independently attested fresh stage
//! belongs under this fixed worktree lab root. This is not a general launcher
//! or a security sandbox for arbitrary executable code.
use super::{launch, prepare_command};
use crate::{
    backend_launch::{BackendMode, HostPlatform},
    bridge_client::BridgeError,
    bridge_commands::BridgeCommand,
    bridge_json::JsonBridgeCodec,
    locked_session::{LockedStatus, RiotSession},
    packaged_lab_path::{pin_components, pin_profile, validate_relative},
};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Duration};

pub fn verify_packaged_fixture(profile: &str, check_status: bool) -> Result<(), BridgeError> {
    let lab = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/preview-packaged-bridge-lab");
    let name = validate_relative(Path::new(profile), 1).map_err(|_| BridgeError::InvalidRequest)?;
    let profile = pin_profile(&lab, &name).map_err(|_| BridgeError::Unavailable)?;
    let home = profile.path.join("sandbox");
    let resources = profile.path.join("resources");
    let mut guards = Vec::new();
    for dir in [
        resources.join("backend").join("_internal"),
        resources.join("patchright-browsers"),
        home.join("roaming"),
        home.join("local"),
        home.join("home"),
        home.join("tmp"),
    ] {
        guards.extend(pin_components(&dir).map_err(|_| BridgeError::Unavailable)?);
        if !dir.ends_with("_internal") {
            if fs::read_dir(&dir)
                .map_err(|_| BridgeError::Unavailable)?
                .next()
                .is_some()
            {
                return Err(BridgeError::InvalidRequest);
            }
        }
    }
    let command = prepare_command(
        &resources,
        HostPlatform::Windows,
        BackendMode::Synthetic,
        Some(&home),
    )?;
    let client = launch(command, JsonBridgeCodec)?;
    // No renderer access to the child, command selection, or returned fields.
    // Do not unlock, request live activity, publish or return raw replies.
    let result = (|| {
        let locked = client.request(BridgeCommand::State, &json!({}), Duration::from_secs(8))?;
        assert_locked(&locked)?;
        if check_status {
            // In the pinned Python source this command uses the synthetic
            // account and an empty running-game list when PEAKS_DEMO=1.
            let reply = client.request(
                BridgeCommand::LockedRiotStatus,
                &json!({}),
                Duration::from_secs(4),
            )?;
            if LockedStatus::project(&reply)?
                != (LockedStatus {
                    session: RiotSession::Active,
                    running_games: 0,
                })
            {
                return Err(BridgeError::InvalidResponse);
            }
        }
        Ok(())
    })();
    client.shutdown();
    result
}
fn assert_locked(state: &Value) -> Result<(), BridgeError> {
    if state["locked"] != true
        || state["pinMode"] != "unlock"
        || state["hasPasscode"] != true
        || state["gameDetected"] != false
        || state.get("activeAccountId") != Some(&Value::Null)
        || !state["currentMatch"]
            .as_object()
            .is_some_and(|match_| match_.is_empty())
        || ["accounts", "followed", "searchHistory"]
            .iter()
            .any(|key| !state[*key].as_array().is_some_and(|rows| rows.is_empty()))
    {
        return Err(BridgeError::InvalidResponse);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smoke_checks_genuine_locked_fixture_shape_without_disclosing_state() {
        let mut locked = json!({"locked":true,"hasPasscode":true,"pinMode":"unlock",
            "activeAccountId":null,"gameDetected":false,"currentMatch":{},
            "accounts":[],"followed":[],"searchHistory":[]});
        assert_eq!(assert_locked(&locked), Ok(()));
        locked["accounts"] = json!(["private-marker"]);
        assert_eq!(assert_locked(&locked), Err(BridgeError::InvalidResponse));
        locked["accounts"] = json!([]);
        locked["pinMode"] = json!("create");
        assert_eq!(assert_locked(&locked), Err(BridgeError::InvalidResponse));
    }
    #[test]
    fn refuses_any_path_or_profile_that_was_not_staged() {
        assert_eq!(
            verify_packaged_fixture(r"C:\Peaks", false),
            Err(BridgeError::InvalidRequest)
        );
        assert_eq!(
            verify_packaged_fixture("../peaks", false),
            Err(BridgeError::InvalidRequest)
        );
        assert_eq!(
            verify_packaged_fixture("absent-test-profile-93735", true),
            Err(BridgeError::Unavailable)
        );
    }
}
