//! JSON adapter for the existing Python sidecar. It is not a view API:
//! native-only results (notably a generated TOTP) must be consumed by the
//! privileged host, which returns only the presentation-safe part to views.

use crate::{
    bridge_client::{BridgeCodec, BridgeError, RemoteError, Reply},
    bridge_commands::BridgeCommand,
};
use serde_json::{Map, Value, json};

const MAX_JSON_ID: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Default)]
pub struct JsonBridgeCodec;

fn automatic_riot_payload(payload: &Map<String, Value>) -> Value {
    let account_id = payload
        .get("accountId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut trusted = json!({"accountId": account_id, "qrCaptureState": "automatic"});
    if let Some(game @ ("VALORANT" | "League of Legends" | "Teamfight Tactics")) =
        payload.get("game").and_then(Value::as_str)
    {
        trusted["game"] = Value::String(game.to_owned());
    }
    trusted
}

impl BridgeCodec for JsonBridgeCodec {
    type Payload = Value;
    type Output = Value;

    fn encode_request(
        &self,
        id: u64,
        command: BridgeCommand,
        payload: &Value,
    ) -> Result<String, BridgeError> {
        // Use the move-only fixed frame path instead of retaining a PIN
        // inside a JSON Value or a heap-allocated String.
        if id == 0 || id > MAX_JSON_ID || command == BridgeCommand::Pin {
            return Err(BridgeError::InvalidRequest);
        }

        let empty = Map::new();
        let data = if payload.is_null() {
            &empty
        } else {
            payload.as_object().ok_or(BridgeError::InvalidRequest)?
        };
        let request = match command {
            BridgeCommand::ConnectRiotClient => {
                json!({"id": id, "command": command.as_wire(), "payload": automatic_riot_payload(data)})
            }
            // Only Daily can request the supervisor's bounded image reader.
            // Never proxy renderer-provided pixels/URLs as a trusted capture.
            #[cfg(feature = "daily")]
            BridgeCommand::ConnectRiotQrImage if data.get("accountId").is_some_and(Value::is_string)
                && match data.get("source").and_then(Value::as_str) {
                    Some("clipboard") => data.len() == 2,
                    Some("file") => data.len() == 3 && data.get("path").and_then(Value::as_str)
                        .is_some_and(|p| p.len() <= 4096 && std::path::Path::new(p).is_absolute() && !p.chars().any(char::is_control)),
                    _ => false,
                } => json!({"id": id, "command": command.as_wire(), "payload": data}),
            BridgeCommand::ConnectRiotQrImage => return Err(BridgeError::InvalidRequest),
            _ => json!({"id": id, "command": command.as_wire(), "payload": data}),
        };
        serde_json::to_string(&request).map_err(|_| BridgeError::InvalidRequest)
    }

    fn decode_reply(&self, frame: &str) -> Result<Option<Reply<Value>>, BridgeError> {
        // Match the Electron host's handling of non-protocol output (ignored);
        // do not log the text, raw errorType or serde parser's diagnostics.
        let Ok(Value::Object(mut object)) = serde_json::from_str(frame) else {
            return Ok(None);
        };
        let Some(id) = object.get("id").and_then(Value::as_u64) else {
            return Ok(None);
        };
        if id == 0 || id > MAX_JSON_ID {
            return Ok(None);
        }
        let result = match (object.remove("result"), object.remove("error")) {
            (Some(value), None) => Ok(value),
            (None, Some(Value::String(_))) => Err(object
                .get("errorType")
                .and_then(Value::as_str)
                .map(RemoteError::from_wire_type)
                .unwrap_or(RemoteError::Other)),
            _ => return Err(BridgeError::InvalidResponse),
        };

        Ok(Some(Reply { id, result }))
    }
}

#[cfg(test)]
#[path = "bridge_json_tests.rs"]
mod tests;
