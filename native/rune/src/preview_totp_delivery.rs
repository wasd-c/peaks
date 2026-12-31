//! Fixture-only implementation of copy_totp. This does not read a vault,
//! generate authenticator codes, or touch the operating-system clipboard.
//! The wire result contains the public delay and state, never delivery bytes.
use crate::preview_account_launch::{parse_account, wire_account};
use peaks_rune::{
    bridge_client::{BridgeError, RemoteError},
    bridge_commands::BridgeCommand,
};
use serde_json::{Value, json};
use std::time::Duration;

const MAX_CLEAR_SECONDS: u64 = 3600;
const DEFAULT_CLEAR_SECONDS: u64 = 15;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Request(usize);

impl Request {
    pub(crate) fn new(account: usize) -> Result<Self, BridgeError> {
        Self::supported(account)
            .then_some(Self(account))
            .ok_or(BridgeError::InvalidRequest)
    }

    pub(crate) fn supported(account: usize) -> bool {
        matches!(account, 0 | 1)
    }

    pub(crate) fn request(self) -> (BridgeCommand, Value) {
        (
            BridgeCommand::CopyTotp,
            json!({"accountId":wire_account(self.0).expect("fixture account")}),
        )
    }
}

/// Like the Python result after crossing Electron's private clipboard
/// boundary: bounded public clearAfter plus the ordinary state.
pub(crate) fn fixture_reply(
    id: u64,
    payload: &Value,
    locked: bool,
    clear_after: u64,
    state: Value,
) -> Value {
    if locked {
        return json!({"id":id,"errorType":"PermissionError","error":"Unlock Peaks to continue"});
    }
    let valid = payload.as_object().is_some_and(|obj| {
        obj.len() == 1
            && obj
                .get("accountId")
                .and_then(Value::as_str)
                .and_then(parse_account)
                .is_some_and(Request::supported)
    });
    if !valid {
        return json!({"id":id,"errorType":"ValueError","error":"No authenticator is available for this fixture"});
    }
    if clear_after > MAX_CLEAR_SECONDS
        || state["locked"] != false
        || state["settings"]["clipboardClearSeconds"].as_u64() != Some(clear_after)
        || includes_delivery_data(&state)
    {
        return json!({"id":id,"errorType":"TypeError","error":"Invalid fixture settings"});
    }
    json!({"id":id,"result":{"clearAfter":clear_after,"state":state}})
}

// Public AppState should be supplied by the known fixture projector. Fail
// closed if a future fixture accidentally copies a private delivery field.
// Check only names, never format or retain a rejected object.
fn includes_delivery_data(value: &Value) -> bool {
    match value {
        Value::Array(children) => children.iter().any(includes_delivery_data),
        Value::Object(entries) => entries.iter().any(|(key, value)| {
            [
                "code",
                "totp",
                "totpCode",
                "totpSecret",
                "totpSeed",
                "secret",
                "seed",
                "otpauth",
                "qrImage",
            ]
            .iter()
            .any(|name| key.eq_ignore_ascii_case(name))
                || includes_delivery_data(value)
        }),
        _ => false,
    }
}

/// Pure wire projection. The trusted callback projects the public state
/// to the same typed Snapshot as State; do not retain the raw reply.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Receipt<T> {
    pub(crate) clear_after: u64,
    pub(crate) state: T,
}

impl<T> Receipt<T> {
    pub(crate) fn project(
        value: Value,
        project_state: impl FnOnce(Value) -> Result<T, BridgeError>,
    ) -> Result<Self, BridgeError> {
        let invalid = BridgeError::InvalidResponse;
        let Value::Object(mut object) = value else {
            return Err(invalid);
        };
        // The fixture omits code altogether so NDJSON may be traced safely.
        // Consume an optional marker at the private boundary for contract tests.
        // Never feed this parser production TOTP/clipboard data.
        if let Some(marker) = object.remove("code") {
            let Value::String(marker) = marker else {
                return Err(invalid);
            };
            let mut bytes = marker.into_bytes();
            let valid = matches!(bytes.as_slice(), b"000000" | b"111111");
            bytes.fill(0);
            std::hint::black_box(&bytes);
            if !valid {
                return Err(invalid);
            }
        }
        if object.len() != 2 {
            return Err(invalid);
        }
        let clear_after = object
            .remove("clearAfter")
            .and_then(|v| v.as_u64())
            .filter(|&s| s <= MAX_CLEAR_SECONDS)
            .ok_or(invalid)?;
        let state = object.remove("state").ok_or(invalid)?;
        if state["locked"] != false
            || state["settings"]["clipboardClearSeconds"].as_u64() != Some(clear_after)
            || includes_delivery_data(&state)
        {
            return Err(invalid);
        }
        Ok(Self {
            clear_after,
            state: project_state(state)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Ticket {
    serial: u64,
    deadline: Duration,
}

impl Ticket {
    pub(crate) fn deadline(self) -> Duration {
        self.deadline
    }
}

// This is an inert six-digit fixture buffer, neither serializable nor
// Debug/Clone/Copy. No code bytes cross into wire, logs, rendering or UI.
struct Digits([u8; 6]);

impl Digits {
    fn fixture(request: Request) -> Self {
        match request.0 {
            0 => Self([b'0'; 6]),
            1 => Self([b'1'; 6]),
            _ => unreachable!("checked fixture account"),
        }
    }
}

impl Drop for Digits {
    fn drop(&mut self) {
        // This is an inert fixture, not a guarantee of production
        // secret zeroization. No copy of the value is stored elsewhere.
        self.0.fill(0);
    }
}

struct Write {
    owner: u64,
    digits: Digits,
}

#[derive(Default)]
enum Clipboard {
    #[default]
    Empty,
    /// Another writer has replaced our input. We don't own or read it.
    External,
    Fixture(Write),
}

/// Own only in-memory fixture state. Pass a monotonic elapsed time (or a
/// deterministic fake time in tests). A worker must wake at pending().deadline(),
/// and also call purge immediately at lock. No thread or clock is started here.
#[derive(Default)]
pub(crate) struct Delivery {
    clipboard: Clipboard,
    pending: Option<Ticket>,
    serial: u64,
}

impl Delivery {
    pub(crate) fn copy<T>(
        &mut self,
        request: Request,
        receipt: &Receipt<T>,
        now: Duration,
        locked: bool,
    ) -> Result<Ticket, BridgeError> {
        if locked {
            self.purge();
            return Err(BridgeError::Remote(RemoteError::PermissionDenied));
        }
        let seconds = match receipt.clear_after {
            0 => DEFAULT_CLEAR_SECONDS, // Electron's fallback
            secs @ 1..=MAX_CLEAR_SECONDS => secs,
            _ => return Err(BridgeError::InvalidResponse),
        };
        let next = self.serial.checked_add(1).ok_or(BridgeError::IdExhausted)?;
        let deadline = now
            .checked_add(Duration::from_secs(seconds))
            .ok_or(BridgeError::InvalidRequest)?;
        let digits = Digits::fixture(request);
        debug_assert!(digits.0.iter().all(u8::is_ascii_digit));
        let ticket = Ticket {
            serial: next,
            deadline,
        };
        self.clipboard = Clipboard::Fixture(Write {
            owner: next,
            digits,
        });
        self.pending = Some(ticket);
        self.serial = next;
        Ok(ticket)
    }

    pub(crate) fn pending(&self) -> Option<Ticket> {
        self.pending
    }

    /// The caller can exercise replacement without ever passing clipboard
    /// contents. Even a replacement with identical bytes is not our write.
    pub(crate) fn replace_external(&mut self) {
        self.clipboard = Clipboard::External;
    }

    pub(crate) fn expire(&mut self, ticket: Ticket, now: Duration) -> bool {
        if self.pending != Some(ticket) || now < ticket.deadline() {
            return false;
        }
        self.purge()
    }

    pub(crate) fn poll(&mut self, now: Duration) -> bool {
        self.pending()
            .is_some_and(|ticket| self.expire(ticket, now))
    }

    /// Clear only the write that the pending ticket still owns, then forget
    /// the ticket regardless of whether another writer replaced the contents.
    pub(crate) fn purge(&mut self) -> bool {
        let Some(ticket) = self.pending.take() else {
            return false;
        };
        if let Clipboard::Fixture(write) = &mut self.clipboard
            && write.owner == ticket.serial
        {
            write.digits.0.fill(0);
            self.clipboard = Clipboard::Empty;
            true
        } else {
            false
        }
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        self.purge();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }
    fn receipt(clear_after: u64) -> Receipt<()> {
        Receipt {
            clear_after,
            state: (),
        }
    }
    fn state(clear_after: u64) -> Value {
        json!({"locked":false,"settings":{"clipboardClearSeconds":clear_after}})
    }

    #[test]
    fn wire_replies_retain_public_state_and_never_serialize_delivery_bytes() {
        let (cmd, payload) = Request::new(1).unwrap().request();
        assert_eq!(cmd, BridgeCommand::CopyTotp);
        assert_eq!(payload, json!({"accountId":"account-b"}));
        let reply = fixture_reply(7, &payload, false, 30, state(30));
        assert_eq!(
            reply,
            json!({"id":7,"result":{"clearAfter":30,"state":state(30)}})
        );
        let parsed = Receipt::project(reply["result"].clone(), |value| {
            Ok(value["locked"].as_bool().unwrap())
        })
        .unwrap();
        assert_eq!(
            parsed,
            Receipt {
                clear_after: 30,
                state: false
            }
        );
        let compatible = Receipt::project(
            json!({"clearAfter":30,"state":state(30),"code":"111111"}),
            |value| Ok(value["locked"].as_bool().unwrap()),
        )
        .unwrap();
        assert_eq!(parsed, compatible);
        assert_eq!(Request::new(2), Err(BridgeError::InvalidRequest));
        assert_eq!(
            fixture_reply(8, &payload, true, 30, state(30))["errorType"],
            "PermissionError"
        );
        assert_eq!(
            fixture_reply(9, &json!({"accountId":"account-c"}), false, 30, state(30))["errorType"],
            "ValueError"
        );
        assert_eq!(
            fixture_reply(
                9,
                &json!({"accountId":"account-a","extra":0}),
                false,
                30,
                state(30)
            )["errorType"],
            "ValueError"
        );
    }

    #[test]
    fn malformed_or_secret_bearing_replies_are_not_projected() {
        let mut private = state(15);
        private["nested"] = json!([{"ToTpSeCrEt":"non-secret test marker"}]);
        assert_eq!(
            fixture_reply(
                1,
                &json!({"accountId":"account-a"}),
                false,
                15,
                private.clone()
            )["errorType"],
            "TypeError"
        );
        for bad in [
            json!({"clearAfter":15,"state":private}),
            json!({"clearAfter":15,"state":state(15),"code":"non-code test marker"}),
            json!({"clearAfter":15,"state":state(15),"code":"234567"}),
            json!({"clearAfter":15,"state":state(15),"code":0}),
            json!({"clearAfter":15,"state":state(20)}),
            json!({"clearAfter":-1,"state":state(0)}),
            json!({"clearAfter":3601,"state":state(3601)}),
        ] {
            assert_eq!(
                Receipt::<()>::project(bad, |_| panic!("bad reply reached renderer")),
                Err(BridgeError::InvalidResponse)
            );
        }
    }

    #[test]
    fn exact_deadline_and_default_duration() {
        let mut sink = Delivery::default();
        let ticket = sink
            .copy(Request::new(0).unwrap(), &receipt(0), at(10), false)
            .unwrap();
        assert_eq!(ticket.deadline(), at(25));
        assert_eq!(sink.pending(), Some(ticket));
        assert!(!sink.poll(at(24)));
        assert!(sink.poll(at(25)));
        assert_eq!(sink.pending(), None);
        assert!(!sink.poll(at(26)));
        assert!(matches!(sink.clipboard, Clipboard::Empty));
    }

    #[test]
    fn stale_timer_cannot_clear_a_recopied_value_even_for_same_account() {
        let mut sink = Delivery::default();
        let req = Request::new(0).unwrap();
        let first = sink.copy(req, &receipt(15), at(0), false).unwrap();
        let second = sink.copy(req, &receipt(30), at(5), false).unwrap();
        assert!(!sink.expire(first, at(15)));
        assert!(matches!(sink.clipboard, Clipboard::Fixture(_)));
        assert!(!sink.expire(second, at(34)));
        assert!(sink.expire(second, at(35)));
    }

    #[test]
    fn expiry_and_lock_do_not_clear_another_writer() {
        let mut sink = Delivery::default();
        let req = Request::new(0).unwrap();
        let first = sink.copy(req, &receipt(15), at(0), false).unwrap();
        sink.replace_external();
        assert!(!sink.expire(first, at(15)));
        assert!(matches!(sink.clipboard, Clipboard::External));
        sink.copy(req, &receipt(15), at(16), false).unwrap();
        sink.replace_external();
        assert!(!sink.purge());
        assert!(matches!(sink.clipboard, Clipboard::External));
        let last = sink.copy(req, &receipt(15), at(17), false).unwrap();
        assert!(sink.purge()); // locking while our write is still present
        assert!(!sink.expire(last, at(32)));
        assert!(matches!(sink.clipboard, Clipboard::Empty));
        assert_eq!(
            sink.copy(req, &receipt(15), at(33), true),
            Err(BridgeError::Remote(RemoteError::PermissionDenied))
        );
    }

    #[test]
    fn rejected_write_does_not_replace_an_existing_deadline() {
        let mut sink = Delivery::default();
        let req = Request::new(1).unwrap();
        let first = sink.copy(req, &receipt(20), at(8), false).unwrap();
        assert_eq!(
            sink.copy(req, &receipt(20), Duration::MAX, false),
            Err(BridgeError::InvalidRequest)
        );
        assert_eq!(sink.pending(), Some(first));
        assert_eq!(
            sink.copy(req, &receipt(3601), at(10), false),
            Err(BridgeError::InvalidResponse)
        );
        assert!(sink.expire(first, at(28)));
    }
}
