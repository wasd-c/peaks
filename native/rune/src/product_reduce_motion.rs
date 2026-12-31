//! Narrow reduce-motion wire contract for the product Reader's setting.
//! This is not a transport or permission. A future host must bind each edit
//! to a current authorized receipt on the same connection and settle only its
//! correlated completion; the live bridge is not called by this module.
use crate::{bridge_client::BridgeError, bridge_commands::BridgeCommand};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReduceMotionPreference {
    Missing,
    Null,
    Value(bool),
}

impl ReduceMotionPreference {
    pub fn project_state(state: &Value) -> Result<Self, BridgeError> {
        let settings = state
            .get("settings")
            .and_then(Value::as_object)
            .ok_or(BridgeError::InvalidResponse)?;
        match settings.get("reduceMotion") {
            None => Ok(Self::Missing),
            Some(Value::Null) => Ok(Self::Null),
            Some(Value::Bool(value)) => Ok(Self::Value(*value)),
            Some(_) => Err(BridgeError::InvalidResponse),
        }
    }

    /// Missing, null and explicitly disabled profile preferences must never
    /// override an enabled platform accessibility preference.
    pub fn effective(self, system_reduce_motion: bool) -> bool {
        system_reduce_motion || self == Self::Value(true)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SetReduceMotion(bool);

impl SetReduceMotion {
    pub const fn new(value: bool) -> Self {
        Self(value)
    }

    pub const fn value(self) -> bool {
        self.0
    }

    pub fn wire(self) -> (BridgeCommand, Value) {
        (BridgeCommand::Settings, json!({"reduceMotion":self.0}))
    }

    /// Call only after confirming the envelope's ID/current host scope, and
    /// validating the authoritative snapshot with ProductGate. A returned
    /// preference confirms the accepted in-memory state, not disk durability
    /// (the Python demo/older worker may have no repository).
    pub fn project_ack(self, state: &Value) -> Result<ReduceMotionPreference, BridgeError> {
        if state.get("locked").and_then(Value::as_bool) != Some(false)
            || state.get("hasPasscode").and_then(Value::as_bool) != Some(true)
            || state.get("pinMode").and_then(Value::as_str) != Some("unlock")
            || state["settings"]["streamerMode"].as_bool() != Some(false)
            || !state["accounts"].is_array()
            || !state
                .get("activeAccountId")
                .is_some_and(|v| v.is_null() || v.is_string())
        {
            return Err(BridgeError::InvalidResponse);
        }
        let preference = ReduceMotionPreference::project_state(state)?;
        if preference != ReduceMotionPreference::Value(self.0) {
            return Err(BridgeError::InvalidResponse);
        }
        Ok(preference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bridge_client::{BridgeCodec, RemoteError},
        bridge_json::JsonBridgeCodec,
    };

    fn confirmed(value: bool) -> Value {
        json!({"locked":false,"hasPasscode":true,"pinMode":"unlock","accounts":[],"activeAccountId":null,
               "settings":{"reduceMotion":value,"streamerMode":false,"autoLockMinutes":15}})
    }

    #[test]
    fn legacy_snapshot_fields_remain_distinct_and_cannot_turn_off_platform_accessibility() {
        for (state, expected, effective_without_platform) in [
            (
                json!({"settings":{}}),
                ReduceMotionPreference::Missing,
                false,
            ),
            (
                json!({"settings":{"reduceMotion":null}}),
                ReduceMotionPreference::Null,
                false,
            ),
            (
                json!({"settings":{"reduceMotion":false}}),
                ReduceMotionPreference::Value(false),
                false,
            ),
            (
                json!({"settings":{"reduceMotion":true}}),
                ReduceMotionPreference::Value(true),
                true,
            ),
        ] {
            let actual = ReduceMotionPreference::project_state(&state).unwrap();
            assert_eq!(actual, expected);
            assert!(actual.effective(true));
            assert_eq!(actual.effective(false), effective_without_platform);
        }
        for state in [
            json!({"settings":[]}),
            json!({}),
            json!({"settings":{"reduceMotion":1}}),
            json!({"settings":{"reduceMotion":"false"}}),
        ] {
            assert_eq!(
                ReduceMotionPreference::project_state(&state),
                Err(BridgeError::InvalidResponse)
            );
        }
    }

    #[test]
    fn acknowledgement_requires_exact_bool_and_authoritative_app_state_shape() {
        let edit = SetReduceMotion::new(false);
        assert_eq!(
            edit.project_ack(&confirmed(false)),
            Ok(ReduceMotionPreference::Value(false))
        );
        for state in [
            confirmed(true),
            json!({"settings":{"reduceMotion":false,"streamerMode":false}}),
            {
                let mut s = confirmed(false);
                s["locked"] = json!(true);
                s
            },
            {
                let mut s = confirmed(false);
                s["settings"]["streamerMode"] = json!(true);
                s
            },
            {
                let mut s = confirmed(false);
                s["settings"]["reduceMotion"] = Value::Null;
                s
            },
            {
                let mut s = confirmed(false);
                s["settings"]["reduceMotion"] = json!(0);
                s
            },
            {
                let mut s = confirmed(false);
                s["accounts"] = Value::Null;
                s
            },
        ] {
            assert_eq!(edit.project_ack(&state), Err(BridgeError::InvalidResponse));
        }
    }

    /// A tiny fake repository; failures return a typed error and leave the
    /// persisted value as it was. There is no filesystem or sidecar in use.
    struct FakeRepository {
        stored: bool,
        writes: usize,
        fail: bool,
    }
    impl FakeRepository {
        fn reply(&mut self, wire: &str) -> String {
            let req: Value = serde_json::from_str(wire).unwrap();
            assert_eq!(req["command"], "settings");
            assert_eq!(req["payload"].as_object().unwrap().len(), 1);
            let value = req["payload"]["reduceMotion"].as_bool().unwrap();
            self.writes += 1;
            if self.fail {
                return json!({"id":req["id"],"errorType":"UnavailableError","error":"not-for-ui"})
                    .to_string();
            }
            self.stored = value;
            json!({"id":req["id"],"result":confirmed(self.stored)}).to_string()
        }
    }

    /// Encodes the contract with the real wire codec and models the
    /// transport's existing ID and epoch gate (not a new product capability).
    fn fake_settle(
        id: u64,
        started_epoch: u64,
        current_epoch: u64,
        edit: SetReduceMotion,
        wire: &str,
    ) -> Result<ReduceMotionPreference, BridgeError> {
        if started_epoch != current_epoch {
            return Err(BridgeError::Closed);
        }
        let reply = JsonBridgeCodec
            .decode_reply(wire)?
            .ok_or(BridgeError::InvalidResponse)?;
        if reply.id != id {
            return Err(BridgeError::InvalidResponse);
        }
        edit.project_ack(&reply.result.map_err(BridgeError::Remote)?)
    }

    #[test]
    fn fake_repository_updates_only_reduce_motion_after_real_wire_ack_and_ignores_stale_ack() {
        let mut repo = FakeRepository {
            stored: false,
            writes: 0,
            fail: false,
        };
        let edit = SetReduceMotion::new(true);
        let (command, payload) = edit.wire();
        assert_eq!(command, BridgeCommand::Settings);
        assert_eq!(payload, json!({"reduceMotion":true}));
        let encoded = JsonBridgeCodec
            .encode_request(7, command, &payload)
            .unwrap();
        let reply = repo.reply(&encoded);
        assert_eq!(
            fake_settle(7, 1, 1, edit, &reply),
            Ok(ReduceMotionPreference::Value(true))
        );
        assert_eq!(fake_settle(7, 1, 2, edit, &reply), Err(BridgeError::Closed));
        assert_eq!(
            fake_settle(8, 1, 1, edit, &reply),
            Err(BridgeError::InvalidResponse)
        );
        assert_eq!(repo.writes, 1);
        assert!(repo.stored);
    }

    #[test]
    fn fake_write_failure_neither_echoes_raw_error_nor_changes_value_or_retries() {
        let mut repo = FakeRepository {
            stored: true,
            writes: 0,
            fail: true,
        };
        let edit = SetReduceMotion::new(false);
        let (command, payload) = edit.wire();
        let wire = JsonBridgeCodec
            .encode_request(7, command, &payload)
            .unwrap();
        let error = fake_settle(7, 1, 1, edit, &repo.reply(&wire)).unwrap_err();
        assert_eq!(error, BridgeError::Remote(RemoteError::Other));
        assert!(!format!("{error} {error:?}").contains("not-for-ui"));
        assert!(repo.stored);
        assert_eq!(repo.writes, 1);
    }
}
