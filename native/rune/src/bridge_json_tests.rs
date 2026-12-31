use crate::{
    bridge_client::{BridgeCodec, BridgeError, RemoteError},
    bridge_commands::{BridgeCommand, NativeAction},
    bridge_json::JsonBridgeCodec,
};
use serde_json::{Value, json};

const CONTRACT: &str = include_str!("../fixtures/bridge-contract.json");

#[test]
fn matches_python_request_and_reply_fixtures() {
    let fixture: Value = serde_json::from_str(CONTRACT).unwrap();
    let codec = JsonBridgeCodec;
    for case in fixture["cases"].as_array().unwrap() {
        let request = &case["request"];
        let response = &case["response"];
        let id = request["id"].as_u64().unwrap();
        let command = BridgeCommand::from_wire(request["command"].as_str().unwrap()).unwrap();
        let encoded = codec
            .encode_request(id, command, &request["payload"])
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded).unwrap(),
            *request,
            "{}",
            case["name"]
        );
        let decoded = codec
            .decode_reply(&serde_json::to_string(response).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(decoded.id, id);
        if let Some(result) = response.get("result") {
            assert_eq!(decoded.result.as_ref(), Ok(result));
        } else {
            let category = match response["errorType"].as_str().unwrap() {
                "PermissionError" => RemoteError::PermissionDenied,
                "ValueError" => RemoteError::InvalidInput,
                unexpected => panic!("missing translation for fixture error type {unexpected}"),
            };
            assert_eq!(decoded.result, Err(category));
        }
    }
}

#[test]
fn inventories_typed_commands_against_desktop_contract() {
    let fixture: Value = serde_json::from_str(CONTRACT).unwrap();
    for (name, commands) in [
        (
            "bridgeCommands",
            BridgeCommand::ALL
                .iter()
                .map(|command| command.as_wire())
                .collect::<Vec<_>>(),
        ),
        (
            "nativeCommands",
            NativeAction::ALL
                .iter()
                .map(|command| command.as_wire())
                .collect(),
        ),
    ] {
        let mut commands = commands;
        commands.sort_unstable();
        assert_eq!(
            commands,
            fixture[name]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect::<Vec<_>>()
        );
    }
    for value in fixture["rejected"].as_array().unwrap() {
        let name = value.as_str().unwrap();
        assert!(BridgeCommand::from_wire(name).is_none());
        assert!(NativeAction::from_wire(name).is_none());
    }
}

#[test]
fn keeps_native_qr_authority_and_valid_game_selection() {
    let forged = json!({
        "accountId": "account-synthetic", "game": "VALORANT",
        "qrCaptureState": "ready", "qr": "not a trusted capture", "qrCaptures": ["injected"],
        "arbitrary": 1
    });
    let wire = JsonBridgeCodec
        .encode_request(1, BridgeCommand::ConnectRiotClient, &forged)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&wire).unwrap()["payload"],
        json!({"accountId":"account-synthetic", "qrCaptureState":"automatic", "game":"VALORANT"})
    );
    let invalid_game = json!({"accountId":"account-synthetic", "game":"Unknown"});
    let wire = JsonBridgeCodec
        .encode_request(1, BridgeCommand::ConnectRiotClient, &invalid_game)
        .unwrap();
    let request = serde_json::from_str::<Value>(&wire).unwrap();
    assert!(request["payload"].get("game").is_none());
    assert_eq!(
        JsonBridgeCodec.encode_request(1, BridgeCommand::ConnectRiotQrImage, &forged),
        Err(BridgeError::InvalidRequest)
    );
}

#[test]
fn ignores_non_protocol_lines_and_never_uses_raw_error_text() {
    for line in [
        "tool diagnostics to ignore",
        r#"{"id":null,"error":"private-parser-detail"}"#,
        r#"{"id":0,"result":{}}"#,
        r#"{"id":"7","result":{}}"#,
    ] {
        assert!(JsonBridgeCodec.decode_reply(line).unwrap().is_none());
    }
    let decoded = JsonBridgeCodec
        .decode_reply(
            r#"{"id":7,"error":"private value","errorType":"unrecognized sensitive error"}"#,
        )
        .unwrap()
        .unwrap();
    assert_eq!(decoded.id, 7);
    assert_eq!(decoded.result, Err(RemoteError::Other));
}

#[test]
fn validates_request_shape_and_rejects_ambiguous_envelopes() {
    assert_eq!(
        JsonBridgeCodec.encode_request(1, BridgeCommand::State, &json!(["not an object"])),
        Err(BridgeError::InvalidRequest)
    );
    for id in [0, (1 << 53), u64::MAX] {
        assert_eq!(
            JsonBridgeCodec.encode_request(id, BridgeCommand::State, &Value::Null),
            Err(BridgeError::InvalidRequest)
        );
    }
    assert!(matches!(
        JsonBridgeCodec.decode_reply(r#"{"id":1,"result":null,"error":"ambiguous"}"#),
        Err(BridgeError::InvalidResponse)
    ));
}
