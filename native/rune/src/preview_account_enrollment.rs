//! Synthetic Add Account workflow and paired PeaksBridge envelopes. The fake
//! peer owns only known fixture presentation fields. It never authenticates,
//! runs a browser/game, captures a QR, touches OS state, or stores secrets.

use peaks_rune::{bridge_client::BridgeError, bridge_commands::BridgeCommand};
use serde_json::{Value, json};

pub(crate) const NEW_ACCOUNT_ID: &str = "account-new";
pub(crate) const NEW_RIOT_ID: &str = "SignedIn#DEMO";
const LOCAL_NOTICE: &str = "Account recognized from the active Riot Client; a reusable session was not available. Use Save reusable Riot session and complete Riot sign-in.";
const QR_NOTICE: &str = "Riot Client connected to the selected identity";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Source {
    Automatic,
    Browser,
    LocalClient,
}
impl Source {
    pub const fn as_wire(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Browser => "browser",
            Self::LocalClient => "local_client",
        }
    }
    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "automatic" => Some(Self::Automatic),
            "browser" => Some(Self::Browser),
            "local_client" => Some(Self::LocalClient),
            _ => None,
        }
    }
    pub const fn can_connect_qr(self) -> bool {
        matches!(self, Self::Browser)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Ticket {
    pub serial: u64,
    pub epoch: u64,
    pub source: Source,
}
impl Ticket {
    pub fn request(self) -> (BridgeCommand, Value) {
        (
            BridgeCommand::AddAccount,
            json!({"source":self.source.as_wire()}),
        )
    }
    pub fn project(self, result: &Value) -> Result<Outcome, BridgeError> {
        let invalid = BridgeError::InvalidResponse;
        if result["locked"].as_bool() != Some(false) {
            return Err(invalid);
        }
        if self.source == Source::Automatic {
            if result["addAccountSourceRequired"] == true && result.get("openedAccountId").is_none()
            {
                return Ok(Outcome::ChooseSource);
            }
            return Err(invalid);
        }
        if result["openedAccountId"].as_str() != Some(NEW_ACCOUNT_ID)
            || result["addAccountSourceRequired"] == true
        {
            return Err(invalid);
        }
        let accounts = result["accounts"].as_array().ok_or(invalid)?;
        let mut matches = accounts.iter().filter(|row| row["id"] == NEW_ACCOUNT_ID);
        let row = matches.next().ok_or(invalid)?;
        let qr = self.source.can_connect_qr();
        if matches.next().is_some()
            || row["riotId"] != NEW_RIOT_ID
            || row["owned"].as_bool() != Some(true)
            || row["connected"].as_bool() != Some(qr)
            || row["canConnectQr"].as_bool() != Some(qr)
            || row["localOnly"].as_bool() != Some(!qr)
        {
            return Err(invalid);
        }
        Ok(Outcome::Added {
            source: self.source,
            can_connect_qr: qr,
        })
    }
}

pub(crate) fn cancel_request() -> (BridgeCommand, Value) {
    (BridgeCommand::CancelConnection, json!({}))
}

/// Explicit preview request, for the recognized local synthetic account only.
/// It does not open a browser, refresh an existing real session, or activate.
pub(crate) fn import_new_request() -> (BridgeCommand, Value) {
    (
        BridgeCommand::ImportSession,
        json!({"accountId":NEW_ACCOUNT_ID}),
    )
}
pub(crate) fn project_imported_new(result: &Value) -> Result<(), BridgeError> {
    let bad = BridgeError::InvalidResponse;
    if result["locked"].as_bool() != Some(false)
        || result["openedAccountId"].as_str() != Some(NEW_ACCOUNT_ID)
        || result["activeAccountId"] == NEW_ACCOUNT_ID
        || result["gameLaunchPending"] == true
        || !result["gameLaunchUpdate"].is_null()
    {
        return Err(bad);
    }
    let mut accounts = result["accounts"]
        .as_array()
        .ok_or(bad)?
        .iter()
        .filter(|row| row["id"] == NEW_ACCOUNT_ID);
    let known = accounts.next().ok_or(bad)?;
    if accounts.next().is_some()
        || known["riotId"] != NEW_RIOT_ID
        || known["owned"].as_bool() != Some(true)
        || known["connected"].as_bool() != Some(true)
        || known["canConnectQr"].as_bool() != Some(true)
        || known["localOnly"].as_bool() != Some(false)
    {
        return Err(bad);
    }
    Ok(())
}

/// Connect to the synthetic new account only if the preview says it has a
/// saved session. JsonBridgeCodec adds qrCaptureState="automatic"; never
/// accept renderer-provided challenge data or attempt real QR approval.
pub(crate) fn connect_new_request() -> (BridgeCommand, Value) {
    (
        BridgeCommand::ConnectRiotClient,
        json!({"accountId":NEW_ACCOUNT_ID}),
    )
}
pub(crate) fn project_connected_new(result: &Value) -> Result<(), BridgeError> {
    if result["locked"].as_bool() == Some(false)
        && result["activeAccountId"].as_str() == Some(NEW_ACCOUNT_ID)
        && result["openedAccountId"].as_str() == Some(NEW_ACCOUNT_ID)
        && result["gameLaunchPending"].as_bool() == Some(false)
        && result["operationNotice"].as_str() == Some(QR_NOTICE)
    {
        Ok(())
    } else {
        Err(BridgeError::InvalidResponse)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Outcome {
    ChooseSource,
    Added {
        source: Source,
        can_connect_qr: bool,
    },
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Choosing,
    Pending(Ticket),
    Cancelling {
        ticket: Ticket,
        ack: Option<Result<bool, BridgeError>>,
    },
    Added(Outcome),
    Failed {
        source: Source,
        reason: BridgeError,
    },
}

#[derive(Default)]
pub(crate) struct Model {
    serial: u64,
    phase: Phase,
}
impl Model {
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn start(&mut self, source: Source, epoch: u64) -> Option<Ticket> {
        let valid = match self.phase {
            Phase::Idle => source == Source::Automatic,
            Phase::Choosing => source != Source::Automatic,
            Phase::Failed {
                source: previous, ..
            } => source == previous,
            _ => false,
        };
        if !valid {
            return None;
        }
        self.serial = self.serial.checked_add(1)?;
        let ticket = Ticket {
            serial: self.serial,
            epoch,
            source,
        };
        self.phase = Phase::Pending(ticket);
        Some(ticket)
    }
    pub fn back_to_sources(&mut self) {
        if matches!(self.phase, Phase::Failed { .. }) {
            self.phase = Phase::Choosing;
        }
    }
    /// When no operation exists this closes an ordinary chooser/result.
    /// A returned ticket means dispatch cancel_connection, but not a release.
    pub fn cancel(&mut self) -> Option<Ticket> {
        match self.phase {
            Phase::Pending(ticket) => {
                self.phase = Phase::Cancelling { ticket, ack: None };
                Some(ticket)
            }
            Phase::Cancelling { .. } => None,
            _ => {
                self.phase = Phase::Idle;
                None
            }
        }
    }
    pub fn cancel_ack(&mut self, ticket: Ticket, ack: Result<Value, BridgeError>) {
        if let Phase::Cancelling {
            ticket: current,
            ack: None,
        } = self.phase
            && current == ticket
        {
            let ack = ack.and_then(|payload| {
                payload["cancelled"]
                    .as_bool()
                    .ok_or(BridgeError::InvalidResponse)
            });
            self.phase = Phase::Cancelling {
                ticket,
                ack: Some(ack),
            };
        }
    }

    /// The caller emits this only for the original AddAccount request (not
    /// the cancel acknowledgement). Timeout doesn't prove the worker stopped.
    pub fn complete(
        &mut self,
        ticket: Ticket,
        current_epoch: u64,
        result: Result<Value, BridgeError>,
    ) -> Option<Outcome> {
        let cancelled = match self.phase {
            Phase::Pending(current) if current == ticket => false,
            Phase::Cancelling {
                ticket: current, ..
            } if current == ticket => true,
            _ => return None,
        };
        if result == Err(BridgeError::TimedOut) {
            return None;
        }
        if cancelled || ticket.epoch != current_epoch {
            self.phase = Phase::Idle;
            return None;
        }
        match result.and_then(|row| ticket.project(&row)) {
            Ok(outcome) => {
                self.phase = match outcome {
                    Outcome::ChooseSource => Phase::Choosing,
                    _ => Phase::Added(outcome),
                };
                Some(outcome)
            }
            Err(reason) => {
                self.phase = Phase::Failed {
                    source: ticket.source,
                    reason,
                };
                None
            }
        }
    }

    /// Only call after observing peer exit/disposal, never merely UI dismissal.
    #[cfg(test)]
    pub fn peer_stopped(&mut self) {
        self.phase = Phase::Idle;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Operation {
    Add(Source),
    ImportNew,
    ConnectNew,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Work {
    id: u64,
    serial: u64,
    operation: Operation,
}
impl Work {
    pub fn delay_ms(self) -> u64 {
        match self.operation {
            Operation::Add(Source::Browser) => 800,
            Operation::Add(Source::LocalClient) => 480,
            Operation::ConnectNew => 650,
            Operation::ImportNew => 720,
            Operation::Add(Source::Automatic) => 0,
        }
    }
}
pub(crate) enum Dispatch {
    Unhandled,
    Reply(Value),
    Deferred(Work),
}
#[derive(Clone, Copy)]
struct Pending {
    work: Work,
    cancelled: bool,
}

/// Per fake peer, not the UI. Queue a Deferred job and keep reading incoming
/// request lines so cancel_connection can acknowledge it before settle().
#[derive(Default)]
pub(crate) struct Fixture {
    serial: u64,
    pending: Option<Pending>,
    added: Option<Source>,
    imported_local_session: bool,
    new_active: bool,
}
fn error(id: u64, kind: &str, message: &str) -> Value {
    json!({"id":id,"errorType":kind,"error":message})
}
fn bad(id: u64) -> Value {
    error(id, "ValueError", "Choose a supported Riot sign-in method")
}
fn permission(id: u64) -> Value {
    error(id, "PermissionError", "Unlock Peaks to continue")
}
fn busy(id: u64) -> Value {
    error(
        id,
        "OperationInProgress",
        "An account connection is already in progress",
    )
}

impl Fixture {
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn new_account_active(&self) -> bool {
        self.can_connect_new() && self.new_active
    }
    pub fn mark_canonical_active(&mut self) {
        self.new_active = false;
    }
    #[cfg(test)]
    pub fn source(&self) -> Option<Source> {
        self.added
    }
    /// Fixture-lifetime capability only; no credential and no durable storage.
    pub fn can_connect_new(&self) -> bool {
        self.added == Some(Source::Browser)
            || (self.added == Some(Source::LocalClient) && self.imported_local_session)
    }
    /// Closing/locking a preview invalidates work without releasing the
    /// worker slot early. The caller should apply it on each vault epoch bump.
    pub fn invalidate_pending(&mut self) {
        if let Some(slot) = self.pending.as_mut() {
            slot.cancelled = true;
        }
        self.new_active = false;
    }
    pub fn dispatch(&mut self, id: u64, command: &str, payload: &Value, locked: bool) -> Dispatch {
        let command =
            match BridgeCommand::from_wire(command) {
                Some(command @ (BridgeCommand::AddAccount | BridgeCommand::CancelConnection)) => {
                    command
                }
                Some(
                    command @ (BridgeCommand::ConnectRiotClient | BridgeCommand::ImportSession),
                ) if payload["accountId"] == NEW_ACCOUNT_ID => command,
                Some(BridgeCommand::ConnectRiotClient) if self.is_busy() => {
                    return Dispatch::Reply(busy(id));
                }
                _ => return Dispatch::Unhandled,
            };
        if command == BridgeCommand::CancelConnection {
            if !payload.as_object().is_some_and(|fields| fields.is_empty()) {
                return Dispatch::Reply(bad(id));
            }
            let accepted = if let Some(pending) = self.pending.as_mut() {
                pending.cancelled = true;
                true
            } else {
                false
            };
            return Dispatch::Reply(json!({"id":id,"result":{"cancelled":accepted}}));
        }
        if locked {
            return Dispatch::Reply(permission(id));
        }
        if self.is_busy() {
            return Dispatch::Reply(busy(id));
        }
        let operation = if command == BridgeCommand::AddAccount {
            if !payload.as_object().is_some_and(|fields| fields.len() == 1) {
                return Dispatch::Reply(bad(id));
            }
            let Some(source) = payload["source"].as_str().and_then(Source::from_wire) else {
                return Dispatch::Reply(bad(id));
            };
            if self.added.is_some() {
                return Dispatch::Reply(error(
                    id,
                    "ValueError",
                    "The synthetic account is already available",
                ));
            }
            if source == Source::Automatic {
                return Dispatch::Reply(
                    json!({"id":id,"result":{"locked":false,"accounts":[],"addAccountSourceRequired":true}}),
                );
            }
            Operation::Add(source)
        } else if command == BridgeCommand::ImportSession {
            if !payload.as_object().is_some_and(|fields| fields.len() == 1)
                || self.added != Some(Source::LocalClient)
                || self.can_connect_new()
            {
                return Dispatch::Reply(error(
                    id,
                    "ValueError",
                    "Choose the recognized preview account without a saved session",
                ));
            }
            Operation::ImportNew
        } else {
            if !payload.as_object().is_some_and(|fields| fields.len() == 2)
                || payload["qrCaptureState"] != "automatic"
            {
                return Dispatch::Reply(error(
                    id,
                    "ValueError",
                    "The synthetic QR request must be automatic",
                ));
            }
            if !self.can_connect_new() {
                return Dispatch::Reply(error(
                    id,
                    "ValueError",
                    "This identity needs a reusable Riot session before QR Connect.",
                ));
            }
            Operation::ConnectNew
        };
        let Some(serial) = self.serial.checked_add(1) else {
            return Dispatch::Reply(busy(id));
        };
        self.serial = serial;
        let work = Work {
            id,
            serial,
            operation,
        };
        self.pending = Some(Pending {
            work,
            cancelled: false,
        });
        Dispatch::Deferred(work)
    }

    pub fn settle(&mut self, work: Work, locked: bool) -> Option<Value> {
        let pending = self.pending.filter(|slot| slot.work == work)?;
        self.pending = None;
        let id = work.id;
        if pending.cancelled {
            return Some(error(id, "CancelledError", "Connection cancelled"));
        }
        if locked {
            return Some(permission(id));
        }
        let mut result = json!({"locked":false,"openedAccountId":NEW_ACCOUNT_ID,"accounts":[]});
        match work.operation {
            Operation::Add(Source::Automatic) => return Some(bad(id)),
            Operation::Add(source) => {
                self.added = Some(source);
                if source == Source::LocalClient {
                    result["operationNotice"] = json!(LOCAL_NOTICE);
                }
            }
            Operation::ImportNew => {
                if self.added != Some(Source::LocalClient) || self.imported_local_session {
                    return Some(error(
                        id,
                        "ValueError",
                        "Choose the recognized preview account without a saved session",
                    ));
                }
                // Toggle only an in-memory capability, not active identity.
                self.imported_local_session = true;
            }
            Operation::ConnectNew => {
                if !self.can_connect_new() {
                    return Some(permission(id));
                }
                self.new_active = true;
                result["operationNotice"] = json!(QR_NOTICE);
                result["gameLaunchPending"] = json!(false);
                result["gameLaunchUpdate"] = Value::Null;
            }
        }
        self.append_state(&mut result, false);
        Some(json!({"id":id,"result":result}))
    }

    /// Merges the fixture acknowledgement into the worker's existing AppState
    /// projection to preserve canonical accounts, settings and the active
    /// account. Cancel and error replies are not AppState and are unchanged.
    pub fn merge_ack_state(&self, reply: &mut Value, mut base: Value, locked: bool) {
        if locked || base["locked"].as_bool() != Some(false) {
            return;
        }
        let Some(result) = reply.get("result") else {
            return;
        };
        if result["locked"].as_bool() != Some(false)
            || !(result["addAccountSourceRequired"] == true
                || result["openedAccountId"] == NEW_ACCOUNT_ID)
        {
            return;
        }
        let Some(state) = base.as_object_mut() else {
            return;
        };
        for key in [
            "addAccountSourceRequired",
            "openedAccountId",
            "operationNotice",
            "gameLaunchPending",
            "gameLaunchUpdate",
        ] {
            if let Some(value) = result.get(key) {
                state.insert(key.to_owned(), value.clone());
            }
        }
        self.append_state(&mut base, false);
        reply["result"] = base;
    }

    /// Appends presentation metadata to an existing AppState result. Does
    /// not mutate its other fields or expose a new account while locked.
    pub fn append_state(&self, state: &mut Value, locked: bool) {
        if locked || state["locked"].as_bool() != Some(false) {
            return;
        }
        if self.added.is_none() {
            return;
        }
        let Some(accounts) = state.get_mut("accounts").and_then(Value::as_array_mut) else {
            return;
        };
        let qr = self.can_connect_new();
        if let Some(account) = accounts
            .iter_mut()
            .find(|account| account["id"] == NEW_ACCOUNT_ID)
        {
            if account["riotId"] != NEW_RIOT_ID {
                return;
            }
            account["connected"] = json!(qr);
            account["canConnectQr"] = json!(qr);
            account["canSetupMfa"] = json!(qr);
            account["localOnly"] = json!(!qr);
            if self.imported_local_session {
                account["lastUpdated"] = json!("Demo Riot session");
            }
        } else {
            let mut account = json!({"id":NEW_ACCOUNT_ID,"riotId":NEW_RIOT_ID,"region":"EUW","owned":true,
                "connected":qr,"hasTotp":false,"canConnectQr":qr,"canSaveRiotSession":true,"canSetupMfa":qr,
                "localOnly":!qr,"ranks":[],"matches":[]});
            if self.imported_local_session {
                account["lastUpdated"] = json!("Demo Riot session");
            }
            accounts.push(account);
        }
        if self.new_active {
            state["activeAccountId"] = json!(NEW_ACCOUNT_ID);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peaks_rune::{
        bridge_client::{BridgeCodec, RemoteError},
        bridge_json::JsonBridgeCodec,
    };

    fn send(
        worker: &mut Fixture,
        id: u64,
        request: (BridgeCommand, Value),
        locked: bool,
    ) -> Dispatch {
        let wire: Value = serde_json::from_str(
            &JsonBridgeCodec
                .encode_request(id, request.0, &request.1)
                .unwrap(),
        )
        .unwrap();
        worker.dispatch(
            id,
            wire["command"].as_str().unwrap(),
            &wire["payload"],
            locked,
        )
    }
    fn reply(value: Dispatch) -> Value {
        if let Dispatch::Reply(reply) = value {
            reply
        } else {
            panic!("expected immediate reply");
        }
    }
    fn defer(value: Dispatch) -> Work {
        if let Dispatch::Deferred(work) = value {
            work
        } else {
            panic!("expected deferred reply");
        }
    }
    fn decode(id: u64, response: Value) -> Result<Value, BridgeError> {
        let line = serde_json::to_string(&response).unwrap();
        let reply = JsonBridgeCodec.decode_reply(&line).unwrap().unwrap();
        assert_eq!(reply.id, id);
        reply.result.map_err(BridgeError::Remote)
    }
    fn start(worker: &mut Fixture, model: &mut Model, epoch: u64) -> Ticket {
        let probe = model.start(Source::Automatic, epoch).unwrap();
        let ack = decode(1, reply(send(worker, 1, probe.request(), false)));
        assert_eq!(
            model.complete(probe, epoch, ack),
            Some(Outcome::ChooseSource)
        );
        probe
    }

    #[test]
    fn both_sources_wait_and_open_only_the_canonical_fixture_id() {
        for source in [Source::Browser, Source::LocalClient] {
            let (mut worker, mut model) = (Fixture::default(), Model::default());
            start(&mut worker, &mut model, 4);
            let ticket = model.start(source, 4).unwrap();
            let pending = defer(send(&mut worker, 2, ticket.request(), false));
            assert!(pending.delay_ms() > 0 && worker.source().is_none());
            assert!(matches!(model.phase(), Phase::Pending(_)) && worker.is_busy());
            let response = worker.settle(pending, false).unwrap();
            assert_eq!(response["result"]["openedAccountId"], NEW_ACCOUNT_ID);
            assert_eq!(response["result"]["accounts"][0]["riotId"], NEW_RIOT_ID);
            assert_eq!(
                model.complete(ticket, 4, decode(2, response)),
                Some(Outcome::Added {
                    source,
                    can_connect_qr: source == Source::Browser
                })
            );
            assert_eq!(worker.source(), Some(source));
            assert!(worker.settle(pending, false).is_none());
        }
    }

    #[test]
    fn cancellation_ack_does_not_release_either_side_until_worker_replies() {
        let (mut worker, mut model) = (Fixture::default(), Model::default());
        start(&mut worker, &mut model, 7);
        let ticket = model.start(Source::Browser, 7).unwrap();
        let deferred = defer(send(&mut worker, 2, ticket.request(), false));
        assert_eq!(model.cancel(), Some(ticket));
        assert!(model.cancel().is_none());
        model.cancel_ack(
            ticket,
            decode(3, reply(send(&mut worker, 3, cancel_request(), false))),
        );
        assert_eq!(
            model.phase(),
            Phase::Cancelling {
                ticket,
                ack: Some(Ok(true))
            }
        );
        assert!(model.start(Source::Automatic, 7).is_none());
        assert_eq!(
            reply(send(&mut worker, 4, ticket.request(), false))["errorType"],
            "OperationInProgress"
        );
        let done = decode(2, worker.settle(deferred, false).unwrap());
        assert_eq!(done, Err(BridgeError::Remote(RemoteError::Cancelled)));
        assert!(model.complete(ticket, 7, done).is_none());
        assert_eq!(model.phase(), Phase::Idle);
        assert!(model.start(Source::Automatic, 7).is_some());
        assert!(worker.source().is_none());
    }

    #[test]
    fn stale_success_after_lock_or_duplicate_cannot_open_an_account() {
        let (mut worker, mut model) = (Fixture::default(), Model::default());
        let probe = start(&mut worker, &mut model, 11);
        let ticket = model.start(Source::Browser, 11).unwrap();
        let deferred = defer(send(&mut worker, 2, ticket.request(), false));
        let reply = decode(2, worker.settle(deferred, false).unwrap());
        assert!(model.complete(ticket, 12, reply.clone()).is_none());
        let newer = model.start(Source::Automatic, 12).unwrap();
        assert!(model.complete(ticket, 12, reply).is_none());
        assert!(
            model
                .complete(
                    probe,
                    12,
                    Ok(json!({"locked":false,"addAccountSourceRequired":true}))
                )
                .is_none()
        );
        assert_eq!(model.phase(), Phase::Pending(newer));
    }

    #[test]
    fn rejects_racing_success_after_cancel_and_timeout_never_releases() {
        let (mut worker, mut model) = (Fixture::default(), Model::default());
        start(&mut worker, &mut model, 1);
        let ticket = model.start(Source::Browser, 1).unwrap();
        let work = defer(send(&mut worker, 2, ticket.request(), false));
        assert!(
            model
                .complete(ticket, 1, Err(BridgeError::TimedOut))
                .is_none()
        );
        assert_eq!(model.phase(), Phase::Pending(ticket));
        let already_finished = worker.settle(work, false).unwrap();
        assert_eq!(model.cancel(), Some(ticket));
        model.cancel_ack(
            ticket,
            decode(3, reply(send(&mut worker, 3, cancel_request(), false))),
        );
        assert_eq!(
            model.phase(),
            Phase::Cancelling {
                ticket,
                ack: Some(Ok(false))
            }
        );
        assert!(
            model
                .complete(ticket, 1, decode(2, already_finished))
                .is_none()
        );
        assert_eq!(model.phase(), Phase::Idle);
    }

    #[test]
    fn only_the_browser_fixture_has_a_reusable_automatic_qr_connection() {
        for source in [Source::Browser, Source::LocalClient] {
            let (mut worker, mut model) = (Fixture::default(), Model::default());
            start(&mut worker, &mut model, 1);
            let ticket = model.start(source, 1).unwrap();
            let work = defer(send(&mut worker, 2, ticket.request(), false));
            let _ = worker.settle(work, false).unwrap();
            if source == Source::Browser {
                let qr = defer(send(&mut worker, 3, connect_new_request(), false));
                let state = decode(3, worker.settle(qr, false).unwrap()).unwrap();
                assert_eq!(project_connected_new(&state), Ok(()));
                let mut snapshot = json!({"locked":false,"accounts":[{"id":"account-a"}]});
                worker.append_state(&mut snapshot, false);
                assert_eq!(snapshot["accounts"].as_array().unwrap().len(), 2);
                assert_eq!(snapshot["activeAccountId"], NEW_ACCOUNT_ID);
                worker.mark_canonical_active();
                let mut other = json!({"locked":false,"accounts":[],"activeAccountId":"account-c"});
                worker.append_state(&mut other, false);
                assert_eq!(other["activeAccountId"], "account-c");
            } else {
                assert_eq!(
                    reply(send(&mut worker, 3, connect_new_request(), false))["errorType"],
                    "ValueError"
                );
            }
        }
    }

    #[test]
    fn locked_wrong_source_and_forged_payloads_fail_closed() {
        let mut worker = Fixture::default();
        for (command, payload, locked) in [
            ("add_account", json!({"source":"browser"}), true),
            ("add_account", json!({"source":"network"}), false),
            (
                "add_account",
                json!({"source":"browser","credential":"not used"}),
                false,
            ),
            (
                "connect_riot_client",
                json!({"accountId":NEW_ACCOUNT_ID,"qrCaptureState":"ready","qrCaptures":[]}),
                false,
            ),
        ] {
            assert!(reply(worker.dispatch(9, command, &payload, locked))["errorType"].is_string());
        }
        assert!(matches!(
            worker.dispatch(
                9,
                "connect_riot_client",
                &json!({"accountId":"account-c","qrCaptureState":"automatic"}),
                false
            ),
            Dispatch::Unhandled
        ));
        let work = defer(worker.dispatch(8, "add_account", &json!({"source":"browser"}), false));
        assert_eq!(
            worker.settle(work, true).unwrap()["errorType"],
            "PermissionError"
        );
        let mut state = json!({"locked":true,"accounts":[]});
        worker.append_state(&mut state, false);
        assert_eq!(state["accounts"], json!([]));
        assert!(worker.source().is_none());
    }

    #[test]
    fn vault_epoch_invalidation_keeps_slot_until_settle_and_merge_preserves_rows() {
        let mut worker = Fixture::default();
        let base = json!({"locked":false,"accounts":[{"id":"account-a"}],"activeAccountId":"account-a","settings":{"test":true}});
        let mut choose =
            reply(worker.dispatch(1, "add_account", &json!({"source":"automatic"}), false));
        worker.merge_ack_state(&mut choose, base.clone(), false);
        assert_eq!(choose["result"]["accounts"][0]["id"], "account-a");
        assert_eq!(choose["result"]["addAccountSourceRequired"], true);
        let work = defer(worker.dispatch(2, "add_account", &json!({"source":"browser"}), false));
        worker.invalidate_pending();
        assert_eq!(
            reply(worker.dispatch(
                3,
                "connect_riot_client",
                &json!({"accountId":"account-c","qrCaptureState":"automatic"}),
                false
            ))["errorType"],
            "OperationInProgress"
        );
        assert_eq!(
            worker.settle(work, false).unwrap()["errorType"],
            "CancelledError"
        );
        assert!(worker.source().is_none());
        let next = defer(worker.dispatch(4, "add_account", &json!({"source":"browser"}), false));
        let mut add = worker.settle(next, false).unwrap();
        worker.merge_ack_state(&mut add, base, false);
        let state = &add["result"];
        assert_eq!(state["accounts"].as_array().unwrap().len(), 2);
        assert_eq!(state["activeAccountId"], "account-a");
        assert_eq!(state["openedAccountId"], NEW_ACCOUNT_ID);
        assert_eq!(state["settings"]["test"], true);
    }

    #[test]
    fn explicit_fixture_import_enables_qr_but_does_not_activate_the_account() {
        let mut worker = Fixture::default();
        assert_eq!(
            import_new_request(),
            (
                BridgeCommand::ImportSession,
                json!({"accountId":NEW_ACCOUNT_ID})
            )
        );
        assert_eq!(
            reply(send(&mut worker, 1, import_new_request(), false))["errorType"],
            "ValueError"
        );
        let add = defer(send(
            &mut worker,
            2,
            (BridgeCommand::AddAccount, json!({"source":"local_client"})),
            false,
        ));
        let local = decode(2, worker.settle(add, false).unwrap()).unwrap();
        assert_eq!(local["accounts"][0]["localOnly"], true);
        assert!(!worker.can_connect_new());
        assert_eq!(
            reply(send(&mut worker, 3, connect_new_request(), false))["errorType"],
            "ValueError"
        );
        let import = defer(send(&mut worker, 4, import_new_request(), false));
        assert!(import.delay_ms() > 0 && !worker.can_connect_new());
        let mut imported = worker.settle(import, false).unwrap();
        let base = json!({"locked":false,"accounts":[local["accounts"][0].clone()],"activeAccountId":"account-c"});
        worker.merge_ack_state(&mut imported, base, false);
        let imported = decode(4, imported).unwrap();
        assert_eq!(project_imported_new(&imported), Ok(()));
        assert_eq!(imported["activeAccountId"], "account-c");
        assert_eq!(imported["accounts"][0]["lastUpdated"], "Demo Riot session");
        assert_eq!(worker.source(), Some(Source::LocalClient));
        assert!(worker.can_connect_new());
        assert_eq!(
            reply(send(&mut worker, 5, import_new_request(), false))["errorType"],
            "ValueError"
        );
        let qr = defer(send(&mut worker, 6, connect_new_request(), false));
        assert_eq!(
            project_connected_new(&decode(6, worker.settle(qr, false).unwrap()).unwrap()),
            Ok(())
        );
    }

    #[test]
    fn import_cancel_and_lock_keep_the_local_account_without_session() {
        let mut worker = Fixture::default();
        let add = defer(send(
            &mut worker,
            1,
            (BridgeCommand::AddAccount, json!({"source":"local_client"})),
            false,
        ));
        let _ = worker.settle(add, false).unwrap();
        assert_eq!(
            reply(send(&mut worker, 2, import_new_request(), true))["errorType"],
            "PermissionError"
        );
        let pending = defer(send(&mut worker, 3, import_new_request(), false));
        assert_eq!(
            reply(send(&mut worker, 4, cancel_request(), false))["result"]["cancelled"],
            true
        );
        assert_eq!(
            reply(send(&mut worker, 5, import_new_request(), false))["errorType"],
            "OperationInProgress"
        );
        assert_eq!(
            worker.settle(pending, false).unwrap()["errorType"],
            "CancelledError"
        );
        let retry = defer(send(&mut worker, 6, import_new_request(), false));
        worker.invalidate_pending();
        assert_eq!(
            worker.settle(retry, false).unwrap()["errorType"],
            "CancelledError"
        );
        assert!(!worker.can_connect_new());
        assert!(worker.settle(pending, false).is_none());
        assert!(matches!(
            worker.dispatch(
                9,
                "import_session",
                &json!({"accountId":"account-b"}),
                false
            ),
            Dispatch::Unhandled
        ));
    }

    #[test]
    fn import_requires_exact_owned_fixture_and_does_not_forward_a_browser_force_flag() {
        let mut worker = Fixture::default();
        let add = defer(send(
            &mut worker,
            1,
            (BridgeCommand::AddAccount, json!({"source":"local_client"})),
            false,
        ));
        let _ = worker.settle(add, false).unwrap();
        for wrong in [
            json!({"accountId":NEW_ACCOUNT_ID,"forceSignIn":true}),
            json!({"accountId":NEW_ACCOUNT_ID,"url":"not permitted"}),
        ] {
            assert_eq!(
                reply(worker.dispatch(2, "import_session", &wrong, false))["errorType"],
                "ValueError"
            );
        }
        let work = defer(send(&mut worker, 3, import_new_request(), false));
        let saved = decode(3, worker.settle(work, false).unwrap()).unwrap();
        for (field, wrong) in [
            ("locked", json!(true)),
            ("openedAccountId", json!("account-b")),
            ("activeAccountId", json!(NEW_ACCOUNT_ID)),
        ] {
            let mut forged = saved.clone();
            forged[field] = wrong;
            assert_eq!(
                project_imported_new(&forged),
                Err(BridgeError::InvalidResponse)
            );
        }
        let mut forged = saved;
        forged["accounts"][0]["owned"] = json!(false);
        assert_eq!(
            project_imported_new(&forged),
            Err(BridgeError::InvalidResponse)
        );
    }

    #[test]
    fn malformed_identity_or_local_reusable_claim_is_not_projected() {
        let mut worker = Fixture::default();
        let ticket = Ticket {
            serial: 1,
            epoch: 1,
            source: Source::LocalClient,
        };
        let work = defer(send(&mut worker, 7, ticket.request(), false));
        let mut response = worker.settle(work, false).unwrap()["result"].clone();
        assert!(ticket.project(&response).is_ok());
        response["accounts"][0]["canConnectQr"] = json!(true);
        assert_eq!(ticket.project(&response), Err(BridgeError::InvalidResponse));
        response["openedAccountId"] = json!("account-b");
        assert_eq!(ticket.project(&response), Err(BridgeError::InvalidResponse));
    }
}
