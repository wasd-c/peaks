//! Memory-pipe tests with public fixture digits only. No child or vault.
use super::*;
use serde_json::{Value, json};
use std::io::{self, BufReader, Cursor, Read, Write};

const WAIT: Duration = Duration::from_secs(3);

struct Input {
    frames: mpsc::Receiver<Vec<u8>>,
    chunk: Cursor<Vec<u8>>,
}
impl Read for Input {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.chunk.read(output)?;
            if count != 0 || output.is_empty() {
                return Ok(count);
            }
            let Ok(bytes) = self.frames.recv() else {
                return Ok(0);
            };
            self.chunk = Cursor::new(bytes);
        }
    }
}

struct Output {
    frames: mpsc::Sender<Vec<u8>>,
    frame: Vec<u8>,
    block: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
}
impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some((started, release)) = self.block.take() {
            started.send(()).map_err(|_| io::ErrorKind::BrokenPipe)?;
            release.recv().map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
        self.frame.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.frames
            .send(std::mem::take(&mut self.frame))
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

struct Peer {
    replies: Arc<Mutex<Option<mpsc::Sender<Vec<u8>>>>>,
    written: mpsc::Receiver<Vec<u8>>,
}
impl Peer {
    fn request(&self) -> Value {
        let wire = self.written.recv_timeout(WAIT).expect("fake wire request");
        assert_eq!(wire.last(), Some(&b'\n'));
        serde_json::from_slice(&wire).unwrap()
    }
    fn send(&self, value: Value) {
        self.replies
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .send(format!("{value}\n").into_bytes())
            .unwrap();
    }
}

fn pair(
    block: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
) -> (BridgeClient<JsonBridgeCodec>, Peer) {
    let (to_peer, written) = mpsc::channel();
    let (out, frames) = mpsc::channel();
    let replies = Arc::new(Mutex::new(Some(out)));
    let stop = Arc::clone(&replies);
    let client = BridgeClient::start(
        BufReader::with_capacity(
            11,
            Input {
                frames,
                chunk: Cursor::new(Vec::new()),
            },
        ),
        Output {
            frames: to_peer,
            frame: Vec::new(),
            block,
        },
        move || {
            stop.lock().unwrap().take();
        },
        JsonBridgeCodec,
    )
    .unwrap();
    (client, Peer { replies, written })
}

#[test]
fn raw_pin_cannot_be_encoded_or_enqueued_through_a_generic_path() {
    let (client, peer) = pair(None);
    let fixture = json!({"pin":"0123"});
    assert_eq!(
        JsonBridgeCodec.encode_request(1, BridgeCommand::Pin, &fixture),
        Err(BridgeError::InvalidRequest),
    );
    assert!(matches!(
        client.enqueue(BridgeCommand::Pin, &fixture, WAIT),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(peer.written.try_recv().is_err());
}

#[test]
fn typed_pin_correlates_with_the_existing_wire_and_never_uses_raw_error_text() {
    let (client, peer) = pair(None);
    let fixture = PinDigits::parse("0123").unwrap();
    let call = client.enqueue_pin(&fixture, WAIT).unwrap();
    let sent = peer.request();
    assert_eq!(
        sent,
        json!({"id":1,"command":"pin","payload":{"pin":"0123"}})
    );
    assert!(session(&client.state).pending[&call.id].pin.is_none());
    peer.send(json!({"id":1,"error":"fake-private-digits","errorType":"ValueError"}));
    let error = call.wait().unwrap_err();
    assert_eq!(error, BridgeError::Remote(RemoteError::InvalidInput));
    assert!(!format!("{error} {error:?}").contains("fake-private-digits"));

    let call = client.enqueue_pin(&fixture, WAIT).unwrap();
    assert_eq!(peer.request()["id"], 2);
    peer.send(json!({"id":2,"result":{"locked":false}}));
    assert_eq!(call.wait(), Ok(json!({"locked":false})));
}

#[test]
fn expiry_drop_and_prewrite_replies_cannot_leave_or_dispatch_a_queued_pin() {
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let (client, peer) = pair(Some((entered_tx, release_rx)));
    let ordinary = client
        .enqueue(BridgeCommand::State, &json!({}), WAIT)
        .unwrap();
    entered.recv_timeout(WAIT).unwrap();

    let fixture = PinDigits::parse("0123").unwrap();
    let expiring = client
        .enqueue_pin(&fixture, Duration::from_millis(150))
        .unwrap();
    let dropped = client.enqueue_pin(&fixture, WAIT).unwrap();
    let expiring_id = expiring.id;
    let dropped_id = dropped.id;
    assert!(session(&client.state).pending[&expiring_id].pin.is_some());
    assert!(session(&client.state).pending[&dropped_id].pin.is_some());
    // An unsolicited reply to an id that hasn't hit the pipe cannot become
    // an ACK before this request's actual deadline.
    peer.send(json!({"id":expiring_id,"result":{"locked":false}}));
    assert_eq!(expiring.wait(), Err(BridgeError::TimedOut));
    drop(dropped);
    {
        let state = session(&client.state);
        assert!(!state.pending.contains_key(&expiring_id));
        assert!(!state.pending.contains_key(&dropped_id));
    }

    let later = client
        .enqueue(BridgeCommand::State, &json!({}), WAIT)
        .unwrap();
    release.send(()).unwrap();
    let initial = peer.request();
    assert_eq!(initial["id"], ordinary.id);
    peer.send(json!({"id":ordinary.id,"result":{}}));
    assert_eq!(ordinary.wait(), Ok(json!({})));
    let next = peer.request();
    assert_eq!(next["id"], later.id);
    assert_eq!(next["command"], "state");
    peer.send(json!({"id":later.id,"result":{}}));
    assert_eq!(later.wait(), Ok(json!({})));
    assert!(peer.written.try_recv().is_err());
}

#[test]
fn shutdown_drops_the_secret_while_the_writer_is_still_occupied() {
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let (client, peer) = pair(Some((entered_tx, release_rx)));
    let ordinary = client
        .enqueue(BridgeCommand::State, &json!({}), WAIT)
        .unwrap();
    entered.recv_timeout(WAIT).unwrap();
    let fixture = PinDigits::parse("0123").unwrap();
    let call = client.enqueue_pin(&fixture, WAIT).unwrap();
    assert!(session(&client.state).pending[&call.id].pin.is_some());
    client.shutdown();
    assert!(session(&client.state).pending.is_empty());
    assert_eq!(call.wait(), Err(BridgeError::Closed));
    assert_eq!(ordinary.wait(), Err(BridgeError::Closed));
    release.send(()).unwrap();
    assert_eq!(peer.request()["command"], "state");
    assert!(peer.written.try_recv().is_err());
}

#[test]
fn transport_abort_handle_only_closes_if_called_and_is_idempotent() {
    let (client, peer) = pair(None);
    drop(client.abort_handle());
    let ordinary = client
        .enqueue(BridgeCommand::State, &json!({}), WAIT)
        .unwrap();
    assert_eq!(peer.request()["command"], "state");
    let handle = client.abort_handle();
    let another = client.abort_handle();
    handle();
    another();
    assert_eq!(ordinary.wait(), Err(BridgeError::Closed));
    assert!(matches!(
        client.enqueue(BridgeCommand::State, &json!({}), WAIT),
        Err(BridgeError::Closed)
    ));
}
