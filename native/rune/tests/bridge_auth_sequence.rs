#![cfg(feature = "bridge-json")]
//! The shipped bridge wire codec and locked-status projection over memory
//! channels. No child executable, Riot connection, vault, account or profile.
use peaks_rune::{
    bridge_client::{BridgeClient, BridgeError},
    bridge_commands::BridgeCommand,
    bridge_json::JsonBridgeCodec,
    locked_session::{LockedStatus, RiotSession},
};
use serde_json::{Value, json};
use std::{
    io::{self, BufReader, Cursor, Read, Write},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

const WAIT: Duration = Duration::from_secs(3);
const BASELINE: &str = include_str!("bridge-contract.ndjson");

struct In {
    queue: Receiver<Vec<u8>>,
    chunk: Cursor<Vec<u8>>,
}

impl Read for In {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.chunk.read(to)?;
            if count > 0 || to.is_empty() {
                return Ok(count);
            }
            let Ok(chunk) = self.queue.recv() else {
                return Ok(0);
            };
            self.chunk = Cursor::new(chunk);
        }
    }
}

struct Out {
    queue: Sender<Vec<u8>>,
    frame: Vec<u8>,
}

impl Write for Out {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        self.frame.extend_from_slice(from);
        Ok(from.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.queue.send(std::mem::take(&mut self.frame))
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

struct Peer {
    inbox: Receiver<Vec<u8>>,
    outbox: Arc<Mutex<Option<Sender<Vec<u8>>>>>,
}

impl Peer {
    fn request(&self, command: &str) -> u64 {
        let wire = self.inbox.recv_timeout(WAIT).expect("synthetic request expected");
        assert_eq!(wire.last(), Some(&b'\n'));
        let request: Value = serde_json::from_slice(&wire).unwrap();
        assert_eq!(request["command"], command);
        assert_eq!(request["payload"], json!({}));
        request["id"].as_u64().unwrap()
    }

    fn write(&self, bytes: Vec<u8>) -> bool {
        self.outbox.lock().unwrap().as_ref().is_some_and(|tx| tx.send(bytes).is_ok())
    }

    fn reply(&self, id: u64, result: Value) -> bool {
        self.write(format!("{}\r\n", json!({"id": id, "result": result})).into_bytes())
    }
}

fn memory_connection() -> (BridgeClient<JsonBridgeCodec>, Peer) {
    let (to_peer, inbox) = mpsc::channel();
    let (out, from_peer) = mpsc::channel();
    let outbox = Arc::new(Mutex::new(Some(out)));
    let stop = Arc::clone(&outbox);
    let client = BridgeClient::start(
        BufReader::with_capacity(11, In { queue: from_peer, chunk: Cursor::new(Vec::new()) }),
        Out { queue: to_peer, frame: Vec::new() },
        move || { stop.lock().unwrap().take(); },
        JsonBridgeCodec,
    ).unwrap();
    (client, Peer { inbox, outbox })
}

fn fixture_result(id: u64) -> Value {
    BASELINE.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|value| {
            (value["id"] == id).then(|| value.get("result").cloned()).flatten()
        })
        .expect("present synthetic fixture")
}

fn safe_status(result: &Value, session: RiotSession, running_games: usize) {
    let projected = LockedStatus::project(result).unwrap();
    assert_eq!(projected, LockedStatus { session, running_games });
    let text = format!("{projected:?}");
    assert!(!text.contains("not-for-summary"));
    assert!(!text.contains("account-synthetic"));
    assert!(!text.contains("Éclair"));
}

#[test]
fn explicit_restart_uses_a_fresh_stream_and_requires_fresh_state() {
    let (old, old_peer) = memory_connection();
    let pending = old.enqueue(BridgeCommand::State, &json!({}), WAIT).unwrap();
    let old_id = old_peer.request("state");
    old.shutdown();
    assert_eq!(pending.wait(), Err(BridgeError::Closed));
    assert!(!old_peer.reply(old_id, json!({"locked":false,"accounts":[{"id":"not-for-summary"}]})));
    assert!(matches!(old.enqueue(BridgeCommand::State, &json!({}), WAIT), Err(BridgeError::Closed)));

    let (fresh, fresh_peer) = memory_connection();
    let startup = fresh.enqueue(BridgeCommand::State, &json!({}), WAIT).unwrap();
    let fresh_id = fresh_peer.request("state");
    assert_eq!(old_id, fresh_id, "IDs are scoped to a single pipe");
    assert!(fresh_peer.reply(fresh_id, fixture_result(101)));
    let state = startup.wait().unwrap();
    assert_eq!(state["locked"], true);
    assert_eq!(state["hasPasscode"], true);
    assert_eq!(state["pinMode"], "unlock");
    assert_eq!(state["accounts"], json!([]));
    assert!(state["activeAccountId"].is_null());

    let locked = fresh.enqueue(BridgeCommand::LockedRiotStatus, &json!({}), WAIT).unwrap();
    let status_id = fresh_peer.request("locked_riot_status");
    assert_ne!(fresh_id, status_id);
    assert!(fresh_peer.reply(status_id, fixture_result(102)));
    safe_status(&locked.wait().unwrap(), RiotSession::Active, 0);
}

#[test]
fn timed_out_response_does_not_restore_state_or_retry_during_final_observation() {
    let (client, peer) = memory_connection();
    let delayed = client.enqueue(BridgeCommand::State, &json!({}), Duration::from_millis(450)).unwrap();
    let old_id = peer.request("state");
    assert_eq!(delayed.wait(), Err(BridgeError::TimedOut));

    // The test explicitly enqueues a different observation; the worker never
    // receives another state call, even when its late answer reports unlock.
    let locked = client.enqueue(BridgeCommand::LockedRiotStatus, &json!({}), WAIT).unwrap();
    let current_id = peer.request("locked_riot_status");
    assert!(current_id > old_id);
    assert!(peer.reply(old_id, json!({"locked":false,"accounts":[{"id":"not-for-summary"}]})));
    let mut redacted = fixture_result(102);
    redacted["sessionState"] = json!("signed_out");
    redacted["gameLaunchUpdate"] = json!({"note":"not-for-summary"});
    assert!(peer.reply(current_id, redacted));
    safe_status(&locked.wait().unwrap(), RiotSession::SignedOut, 0);
    assert!(peer.inbox.try_recv().is_err());
}

#[test]
fn duplicate_reply_id_and_nondiagnostic_output_do_not_settle_the_next_request() {
    let (client, peer) = memory_connection();
    let startup = client.enqueue(BridgeCommand::State, &json!({}), WAIT).unwrap();
    let startup_id = peer.request("state");
    assert!(peer.reply(startup_id, fixture_result(101)));
    assert_eq!(startup.wait().unwrap()["locked"], true);

    let locked = client.enqueue(BridgeCommand::LockedRiotStatus, &json!({}), WAIT).unwrap();
    let id = peer.request("locked_riot_status");
    assert!(peer.reply(startup_id, fixture_result(102))); // duplicate on the already-settled request
    assert!(peer.write(b"{unparseable synthetic output}\r\n".to_vec()));
    assert!(peer.write(b"{\"id\":null,\"error\":\"not-for-summary\"}\n".to_vec()));
    assert!(peer.reply(id, json!({"sessionState":"unavailable","runningGames":[]})));
    safe_status(&locked.wait().unwrap(), RiotSession::Unavailable, 0);
}

#[test]
fn malformed_correlated_envelope_fails_all_pending_replies_instead_of_projecting_result() {
    let (client, peer) = memory_connection();
    let startup = client.enqueue(BridgeCommand::State, &json!({}), WAIT).unwrap();
    let id = peer.request("state");
    let pending = client.enqueue(BridgeCommand::LockedRiotStatus, &json!({}), WAIT).unwrap();
    let _locked_id = peer.request("locked_riot_status");
    let malformed = json!({"id":id,"result":fixture_result(101),"error":"not-for-summary"});
    assert!(peer.write(format!("{malformed}\n").into_bytes()));
    let err = startup.wait().unwrap_err();
    assert_eq!(err, BridgeError::InvalidResponse);
    assert!(!format!("{err:?} {err}").contains("not-for-summary"));
    assert_eq!(pending.wait(), Err(BridgeError::InvalidResponse));
    assert!(matches!(client.enqueue(BridgeCommand::State, &json!({}), WAIT), Err(BridgeError::InvalidResponse)));
}

#[test]
fn non_utf8_frame_is_fatal_but_semantically_invalid_projection_carries_no_details() {
    let (bad, bad_peer) = memory_connection();
    let startup = bad.enqueue(BridgeCommand::State, &json!({}), WAIT).unwrap();
    let _id = bad_peer.request("state");
    assert!(bad_peer.write(vec![0xff, b'\n']));
    assert_eq!(startup.wait(), Err(BridgeError::InvalidResponse));

    let (fresh, peer) = memory_connection();
    let locked = fresh.enqueue(BridgeCommand::LockedRiotStatus, &json!({}), WAIT).unwrap();
    let id = peer.request("locked_riot_status");
    assert!(peer.reply(id, json!({"sessionState":"active","runningGames":[{"name":"not-for-summary"}]})));
    assert_eq!(LockedStatus::project(&locked.wait().unwrap()), Err(BridgeError::InvalidResponse));
}
