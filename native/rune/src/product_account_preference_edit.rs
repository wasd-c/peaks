//! Test-only prototype of an owned account favorite edit.
//! Does not add a production command, worker, presenter, or persistence path.
//! Electron's existing command requires an icon. Until a host serializes edits
//! (or Python exposes a real partial patch/CAS), do not activate this adapter.
use super::{
    Acquired, BridgeError, Completion, Model, Observation, ProductGate, SnapshotReceipt, Ticket,
    Vault, lock, project_state,
};
use crate::{
    bridge_client::{BridgeCodec, RemoteError},
    bridge_commands::BridgeCommand,
    bridge_json::JsonBridgeCodec,
};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Favorite {
    Global,
    Ask,
    Valorant,
    League,
    Tft,
}

impl Favorite {
    fn parse(value: &Value) -> Option<Self> {
        match value {
            Value::Null => Some(Self::Global),
            Value::String(s) => Some(match s.as_str() {
                "ask" => Self::Ask,
                "VALORANT" => Self::Valorant,
                "League of Legends" => Self::League,
                "Teamfight Tactics" => Self::Tft,
                _ => return None,
            }),
            _ => None,
        }
    }
    fn wire(self) -> Value {
        match self {
            Self::Global => Value::Null,
            Self::Ask => json!("ask"),
            Self::Valorant => json!("VALORANT"),
            Self::League => json!("League of Legends"),
            Self::Tft => json!("Teamfight Tactics"),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Icon {
    Automatic,
    Valorant(String),
    League(String),
}

impl Icon {
    fn parse(value: &Value) -> Option<Self> {
        if value.is_null() {
            return Some(Self::Automatic);
        }
        let row = value.as_object()?;
        if row.len() != 2 {
            return None;
        }
        let id = row.get("characterId")?.as_str()?;
        let equipped = id == "@equipped";
        match row.get("game")?.as_str()? {
            "VALORANT"
                if equipped
                    || (id.len() == 36
                        && id.bytes().enumerate().all(|(i, b)| {
                            if matches!(i, 8 | 13 | 18 | 23) {
                                b == b'-'
                            } else {
                                b.is_ascii_hexdigit()
                            }
                        })) =>
            {
                Some(Self::Valorant(id.to_ascii_lowercase()))
            }
            "League of Legends"
                if equipped
                    || ((1..=64).contains(&id.len())
                        && id.as_bytes()[0].is_ascii_alphabetic()
                        && id.bytes().all(|b| b.is_ascii_alphanumeric())) =>
            {
                Some(Self::League(id.to_owned()))
            }
            _ => None,
        }
    }
    fn wire(&self) -> Value {
        match self {
            Self::Automatic => Value::Null,
            Self::Valorant(id) => json!({"game":"VALORANT","characterId":id}),
            Self::League(id) => json!({"game":"League of Legends","characterId":id}),
        }
    }
}

#[derive(PartialEq, Eq)]
struct Preferences {
    favorite: Favorite,
    icon: Icon,
}

fn owned_rows(raw: &Value) -> Result<impl Iterator<Item = &Value>, BridgeError> {
    Ok(raw["accounts"]
        .as_array()
        .ok_or(BridgeError::InvalidResponse)?
        .iter()
        .filter(|row| row["owned"] != false))
}

fn preferences(row: &Value) -> Option<Preferences> {
    Some(Preferences {
        favorite: Favorite::parse(&row["favoriteGame"])?,
        icon: Icon::parse(&row["accountIcon"])?,
    })
}

#[derive(Clone)]
struct ReadGrant(Arc<()>);
struct Scope {
    epoch: ReadGrant,
    receipt: SnapshotReceipt,
    state_serial: u64,
    owned: Vec<Option<Preferences>>,
}
struct EditPermit {
    epoch: ReadGrant,
    position: usize,
    desired: Favorite,
}
struct AckTicket(Arc<()>);
struct Pending {
    id: u64,
    token: AckTicket,
    position: usize,
    expected: Preferences,
}

#[derive(Default)]
struct FakeOnlyEditor {
    scope: Option<Scope>,
    pending: Option<Pending>,
    serial: u64,
}

fn denied() -> BridgeError {
    BridgeError::Remote(RemoteError::PermissionDenied)
}

impl FakeOnlyEditor {
    fn revoke(&mut self) {
        self.scope = None;
        self.pending = None;
    }

    /// The fake source snapshot and its receipt must come from the same
    /// accepted observation, not from separately sampled state.
    fn apply_fake_read(
        &mut self,
        host: &ProductGate,
        ticket: Ticket,
        raw: &Value,
    ) -> Result<ReadGrant, BridgeError> {
        self.revoke();
        let state_serial = ticket.serial;
        let completion = Completion {
            ticket,
            result: project_state(raw).map(|model| Acquired::State(model, None)),
        };
        let Some(Ok(Observation::Snapshot(view))) = host.complete(completion) else {
            return Err(denied());
        };
        {
            let gate = lock(&host.0)?;
            if gate.serial != state_serial
                || host.public_snapshot_model(&gate, &view.receipt).is_none()
            {
                return Err(denied());
            }
        }
        let epoch = ReadGrant(Arc::new(()));
        self.scope = Some(Scope {
            epoch: epoch.clone(),
            receipt: view.receipt,
            state_serial,
            owned: owned_rows(raw)?.map(preferences).collect(),
        });
        Ok(epoch)
    }

    fn scope(&self, epoch: &ReadGrant) -> Result<&Scope, BridgeError> {
        self.scope
            .as_ref()
            .filter(|s| Arc::ptr_eq(&s.epoch.0, &epoch.0))
            .ok_or_else(denied)
    }

    fn authorized<'a>(
        host: &ProductGate,
        gate: &'a super::Gate,
        scope: &Scope,
    ) -> Result<&'a Model, BridgeError> {
        // Conservative prototype: any newer admission needs a new read. No
        // new Gate fields or mutation capability in the production process.
        if gate.serial != scope.state_serial {
            return Err(denied());
        }
        host.public_snapshot_model(gate, &scope.receipt)
            .ok_or_else(denied)
    }

    fn permit(
        &self,
        host: &ProductGate,
        epoch: &ReadGrant,
        position: usize,
        desired: Favorite,
    ) -> Result<EditPermit, BridgeError> {
        let scope = self.scope(epoch)?;
        let gate = lock(&host.0)?;
        Self::authorized(host, &gate, scope)?;
        let baseline = scope
            .owned
            .get(position)
            .and_then(Option::as_ref)
            .ok_or(BridgeError::InvalidRequest)?;
        if baseline.favorite == desired {
            return Err(BridgeError::InvalidRequest);
        }
        Ok(EditPermit {
            epoch: epoch.clone(),
            position,
            desired,
        })
    }

    /// The only possible transport is the fake test mailbox callback. It
    /// receives the encoded frame after final receipt validation under lock.
    fn dispatch_fake(
        &mut self,
        host: &ProductGate,
        permit: EditPermit,
        send: impl FnOnce(String) -> Result<(), BridgeError>,
    ) -> Result<AckTicket, BridgeError> {
        if self.pending.is_some() {
            return Err(BridgeError::Overloaded);
        }
        let id = self.serial.checked_add(1).ok_or(BridgeError::IdExhausted)?;
        let expected = {
            let scope = self.scope(&permit.epoch)?;
            let gate = lock(&host.0)?;
            let model = Self::authorized(host, &gate, scope)?;
            let account = model
                .accounts
                .get(permit.position)
                .ok_or(BridgeError::InvalidRequest)?;
            let baseline = scope
                .owned
                .get(permit.position)
                .and_then(Option::as_ref)
                .ok_or(BridgeError::InvalidRequest)?;
            let frame = JsonBridgeCodec.encode_request(id, BridgeCommand::SetAccountIcon,&json!({
                "accountId":account.as_wire(),"icon":baseline.icon.wire(),"favoriteGame":permit.desired.wire()
            }))?;
            if let Err(error) = send(frame) {
                drop(gate);
                self.revoke();
                return Err(error);
            }
            Preferences {
                favorite: permit.desired,
                icon: baseline.icon.clone(),
            }
        };
        let token = AckTicket(Arc::new(()));
        self.serial = id;
        self.pending = Some(Pending {
            id,
            token: AckTicket(token.0.clone()),
            position: permit.position,
            expected,
        });
        Ok(token)
    }

    fn settle_fake(
        &mut self,
        host: &ProductGate,
        token: AckTicket,
        reply: &str,
    ) -> Result<Favorite, BridgeError> {
        if self
            .pending
            .as_ref()
            .is_none_or(|pending| !Arc::ptr_eq(&pending.token.0, &token.0))
        {
            return Err(denied());
        }
        let pending = self.pending.take().unwrap();
        // One shot: even a valid ACK requires fresh state before any new edit.
        let scope = self.scope.take().ok_or_else(denied)?;
        let gate = lock(&host.0)?;
        let before = Self::authorized(host, &gate, &scope)?;
        let response = JsonBridgeCodec
            .decode_reply(reply)?
            .ok_or(BridgeError::InvalidResponse)?;
        if response.id != pending.id {
            return Err(BridgeError::InvalidResponse);
        }
        let value = response.result.map_err(BridgeError::Remote)?;
        let after = project_state(&value)?;
        if after.vault != Vault::Unlocked
            || after.streamer
            || before.accounts != after.accounts
            || before.active != after.active
        {
            return Err(BridgeError::InvalidResponse);
        }
        let actual = owned_rows(&value)?
            .nth(pending.position)
            .and_then(preferences);
        if actual.as_ref() != Some(&pending.expected) {
            return Err(BridgeError::InvalidResponse);
        }
        Ok(pending.expected.favorite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "account-8be8cda0-6a1a-4253-80c2-02e336fa18ab";
    const B: &str = "account-a0758dc0-8d55-4141-9e45-4df4c8cb93b2";
    const OTHER: &str = "account-eac6c1d9-fffb-4436-ae60-f90ae87e2175";

    fn state() -> Value {
        json!({"locked":false,"hasPasscode":true,"pinMode":"unlock","settings":{"streamerMode":false},
        "activeAccountId":A,"currentMatch":{},"followed":[],"searchHistory":[],"accounts":[
           {"id": A,"owned":true,"nickname":"synthetic-not-sent","accountIcon":{"game":"League of Legends","characterId":"Ahri"},"favoriteGame":"ask"},
           {"id": OTHER,"owned":false}, {"id": B,"owned":true}
        ]})
    }
    fn ready(host: &ProductGate, editor: &mut FakeOnlyEditor, raw: &Value) -> ReadGrant {
        editor
            .apply_fake_read(host, host.snapshot().unwrap(), raw)
            .unwrap()
    }
    fn reply(id: &Value, snapshot: &Value) -> String {
        json!({"id":id,"result":snapshot}).to_string()
    }
    fn dispatch(
        host: &ProductGate,
        editor: &mut FakeOnlyEditor,
        permit: EditPermit,
    ) -> (AckTicket, Value) {
        let mut wire = None;
        let token = editor
            .dispatch_fake(host, permit, |frame| {
                wire = Some(serde_json::from_str::<Value>(&frame).unwrap());
                Ok(())
            })
            .unwrap();
        (token, wire.unwrap())
    }

    #[test]
    fn exact_existing_command_preserves_icon_and_nickname_and_waits_for_matching_ack() {
        let host = ProductGate::default();
        let mut editor = FakeOnlyEditor::default();
        let mut raw = state();
        let epoch = ready(&host, &mut editor, &raw);
        let permit = editor.permit(&host, &epoch, 0, Favorite::Tft).unwrap();
        let duplicate = editor.permit(&host, &epoch, 0, Favorite::Valorant).unwrap();
        let (token, wire) = dispatch(&host, &mut editor, permit);
        assert_eq!(wire["command"], "set_account_icon");
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,
            "icon":{"game":"League of Legends","characterId":"Ahri"},
            "favoriteGame":"Teamfight Tactics"})
        );
        assert!(matches!(
            editor.dispatch_fake(&host, duplicate, |_| panic!(
                "only one write may be pending"
            )),
            Err(BridgeError::Overloaded)
        ));
        assert_eq!(raw["accounts"][0]["favoriteGame"], "ask");
        raw["accounts"][0]["favoriteGame"] = json!("Teamfight Tactics");
        assert_eq!(
            editor.settle_fake(&host, token, &reply(&wire["id"], &raw)),
            Ok(Favorite::Tft)
        );
        assert_eq!(raw["accounts"][0]["nickname"], "synthetic-not-sent");
        assert!(matches!(editor.permit(&host,&epoch,0,Favorite::Valorant),Err(e) if e==denied()));
    }

    #[test]
    fn clear_favorite_is_null_and_does_not_change_selected_icon_or_implicitly_add_nickname() {
        let host = ProductGate::default();
        let mut editor = FakeOnlyEditor::default();
        let mut raw = state();
        let epoch = ready(&host, &mut editor, &raw);
        let permit = editor.permit(&host, &epoch, 0, Favorite::Global).unwrap();
        let (token, wire) = dispatch(&host, &mut editor, permit);
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,
            "icon":{"game":"League of Legends","characterId":"Ahri"},"favoriteGame":null})
        );
        raw["accounts"][0]
            .as_object_mut()
            .unwrap()
            .remove("favoriteGame");
        assert_eq!(
            editor.settle_fake(&host, token, &reply(&wire["id"], &raw)),
            Ok(Favorite::Global)
        );
        let epoch = ready(&host, &mut editor, &raw);
        let permit = editor.permit(&host, &epoch, 1, Favorite::League).unwrap();
        let (_, wire) = dispatch(&host, &mut editor, permit);
        assert_eq!(
            wire["payload"],
            json!({"accountId":B,"icon":null,"favoriteGame":"League of Legends"})
        );
    }

    #[test]
    fn stale_foreign_unowned_or_untrusted_icon_never_reach_the_fake_mailbox() {
        let host = ProductGate::default();
        let other = ProductGate::default();
        let mut editor = FakeOnlyEditor::default();
        let mut raw = state();
        raw["accounts"][2]["accountIcon"] =
            json!({"game":"Teamfight Tactics","characterId":"@equipped"});
        let epoch = ready(&host, &mut editor, &raw);
        assert!(matches!(
            editor.permit(&host, &epoch, 1, Favorite::Ask),
            Err(BridgeError::InvalidRequest)
        ));
        assert!(matches!(
            editor.permit(&host, &epoch, 2, Favorite::Ask),
            Err(BridgeError::InvalidRequest)
        ));
        assert!(matches!(editor.permit(&other,&epoch,0,Favorite::Global),Err(e) if e==denied()));
        let stale = editor.permit(&host, &epoch, 0, Favorite::Global).unwrap();
        // Even a newer read admission with the same roster kills the old draft
        // because its icon may have changed without changing the roster.
        let _poll = host.snapshot().unwrap();
        assert!(
            matches!(editor.dispatch_fake(&host,stale,|_| panic!("a stale draft may not write")),Err(e) if e==denied())
        );
        let epoch = ready(&host, &mut editor, &raw);
        let stale = editor.permit(&host, &epoch, 0, Favorite::Global).unwrap();
        host.set_private(true);
        assert!(
            matches!(editor.dispatch_fake(&host,stale,|_| panic!("a private draft may not write")),Err(e) if e==denied())
        );
    }

    #[test]
    fn wrong_target_changed_icon_or_late_reply_is_not_success_and_never_retries() {
        let host = ProductGate::default();
        let mut editor = FakeOnlyEditor::default();
        for wrong in [0, 1, 2, 3] {
            let mut raw = state();
            let epoch = ready(&host, &mut editor, &raw);
            let permit = editor.permit(&host, &epoch, 0, Favorite::Valorant).unwrap();
            let (token, wire) = dispatch(&host, &mut editor, permit);
            raw["accounts"][0]["favoriteGame"] = json!("VALORANT");
            let mut id = wire["id"].clone();
            match wrong {
                0 => raw["accounts"].as_array_mut().unwrap().swap(0, 2),
                1 => raw["accounts"][0]["accountIcon"] = Value::Null,
                2 => id = json!(91),
                _ => host.invalidate(),
            };
            let expected = if wrong == 3 {
                denied()
            } else {
                BridgeError::InvalidResponse
            };
            assert_eq!(
                editor.settle_fake(&host, token, &reply(&id, &raw)),
                Err(expected)
            );
            assert!(matches!(editor.permit(&host,&epoch,0,Favorite::League),Err(e) if e==denied()));
        }
    }
}
