//! Exercises the real client against in-memory pipes only. FakeCodec's tiny
//! test notation is not JSON and is never part of a production command path.

use peaks_rune::{
    bridge_client::{BridgeClient, BridgeCodec, BridgeError, RemoteError, Reply},
    bridge_commands::BridgeCommand,
};
use std::{
    io::{self, BufReader, Cursor, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

const WAIT: Duration = Duration::from_secs(4);

struct FakeCodec;

impl BridgeCodec for FakeCodec {
    type Payload = str;
    type Output = String;

    fn encode_request(
        &self,
        id: u64,
        command: BridgeCommand,
        payload: &str,
    ) -> Result<String, BridgeError> {
        Ok(format!("{id}:{}:{payload}", command.as_wire()))
    }

    fn decode_reply(&self, frame: &str) -> Result<Option<Reply<String>>, BridgeError> {
        if frame == "ignored" {
            return Ok(None);
        }
        let mut fields = frame.splitn(4, ':');
        let id = fields
            .next()
            .and_then(|id| id.parse().ok())
            .ok_or(BridgeError::InvalidResponse)?;
        let outcome = fields.next().ok_or(BridgeError::InvalidResponse)?;
        let value = fields.next().ok_or(BridgeError::InvalidResponse)?;
        let result = if outcome == "ok" {
            Ok(value.to_string())
        } else if outcome == "error" {
            // Fields after the error type represent private data; never retain them.
            Err(RemoteError::from_wire_type(value))
        } else {
            return Err(BridgeError::InvalidResponse);
        };
        Ok(Some(Reply { id, result }))
    }
}

struct ReadPipe {
    inbox: Receiver<Vec<u8>>,
    chunk: Cursor<Vec<u8>>,
}

impl Read for ReadPipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.chunk.read(buf)?;
            if count > 0 || buf.is_empty() {
                return Ok(count);
            }
            self.chunk = match self.inbox.recv() {
                Ok(data) => Cursor::new(data),
                Err(_) => return Ok(0),
            };
        }
    }
}

struct WritePipe {
    outbox: Sender<String>,
    buffer: Vec<u8>,
}

impl Write for WritePipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for &byte in buf {
            if byte == b'\n' {
                let frame = String::from_utf8(std::mem::take(&mut self.buffer)).unwrap();
                self.outbox
                    .send(frame)
                    .map_err(|_| io::ErrorKind::BrokenPipe)?;
            } else {
                self.buffer.push(byte);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Worker {
    received: Receiver<String>,
    replies: Arc<Mutex<Option<Sender<Vec<u8>>>>>,
    stopped: Arc<AtomicUsize>,
}

impl Worker {
    fn receive(&self) -> (u64, String, String) {
        let wire = self
            .received
            .recv_timeout(WAIT)
            .expect("one request on fake pipe");
        let mut parts = wire.splitn(3, ':');
        (
            parts.next().unwrap().parse().unwrap(),
            parts.next().unwrap().into(),
            parts.next().unwrap().into(),
        )
    }

    fn reply(&self, text: &str) {
        self.replies
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .send(format!("{text}\r\n").into_bytes())
            .unwrap();
    }

    fn disconnect(&self) {
        self.replies.lock().unwrap().take();
    }
}

fn setup() -> (BridgeClient<FakeCodec>, Worker) {
    let (writer, received) = mpsc::channel();
    let (reply, inbox) = mpsc::channel();
    let replies = Arc::new(Mutex::new(Some(reply)));
    let stopped = Arc::new(AtomicUsize::new(0));
    let close_pipe = Arc::clone(&replies);
    let stopped_in_thread = Arc::clone(&stopped);
    let codec = BridgeClient::start(
        BufReader::with_capacity(
            3,
            ReadPipe {
                inbox,
                chunk: Cursor::new(Vec::new()),
            },
        ),
        WritePipe {
            outbox: writer,
            buffer: Vec::new(),
        },
        move || {
            stopped_in_thread.fetch_add(1, Ordering::SeqCst);
            close_pipe.lock().unwrap().take();
        },
        FakeCodec,
    )
    .unwrap();
    (
        codec,
        Worker {
            received,
            replies,
            stopped,
        },
    )
}

fn command(value: &str) -> BridgeCommand {
    BridgeCommand::from_wire(value).expect("existing bridge command")
}

#[test]
fn routes_out_of_order_replies_without_using_fifo() {
    let (client, worker) = setup();
    thread::scope(|scope| {
        let a = scope.spawn(|| client.request(command("search"), "雪Éclair#KR", WAIT));
        let (first, name, payload) = worker.receive();
        assert_eq!((name.as_str(), payload.as_str()), ("search", "雪Éclair#KR"));
        let b = scope.spawn(|| client.request(command("state"), "", WAIT));
        let (second, _, _) = worker.receive();
        assert_ne!(first, second);
        worker.reply("0:ok:unknown");
        worker.reply("ignored");
        worker.reply(&format!("{second}:ok:second"));
        worker.reply(&format!("{second}:ok:duplicate"));
        worker.reply(&format!("{first}:ok:first"));
        assert_eq!(a.join().unwrap().as_deref(), Ok("first"));
        assert_eq!(b.join().unwrap().as_deref(), Ok("second"));
    });
}

#[test]
fn times_out_without_replaying_and_drops_the_late_result() {
    let (client, worker) = setup();
    thread::scope(|scope| {
        let a = scope.spawn(|| client.request(command("state"), "", Duration::from_millis(650)));
        let (first, _, _) = worker.receive();
        assert_eq!(a.join().unwrap(), Err(BridgeError::TimedOut));
        assert!(worker.received.try_recv().is_err());
        let b = scope.spawn(|| client.request(command("state"), "", WAIT));
        let (second, _, _) = worker.receive();
        assert!(second > first);
        worker.reply(&format!("{first}:ok:stale"));
        worker.reply(&format!("{second}:ok:fresh"));
        assert_eq!(b.join().unwrap().as_deref(), Ok("fresh"));
    });
}

#[test]
fn discards_private_error_text_and_unknown_error_types() {
    let (client, worker) = setup();
    thread::scope(|scope| {
        let a = scope.spawn(|| client.request(command("lock"), "", WAIT));
        let (first, _, _) = worker.receive();
        worker.reply(&format!("{first}:error:PermissionError:private-user-data"));
        assert_eq!(
            a.join().unwrap(),
            Err(BridgeError::Remote(RemoteError::PermissionDenied))
        );
        let b = scope.spawn(|| client.request(command("lock"), "", WAIT));
        let (second, _, _) = worker.receive();
        worker.reply(&format!(
            "{second}:error:private-unknown-type:private-user-data"
        ));
        let error = b.join().unwrap().unwrap_err();
        assert_eq!(error, BridgeError::Remote(RemoteError::Other));
        assert!(!format!("{error} {error:?}").contains("private"));
    });
}

#[test]
fn shutdown_fails_pending_and_future_calls_and_stops_once() {
    let (client, worker) = setup();
    thread::scope(|scope| {
        let a = scope.spawn(|| client.request(command("state"), "", WAIT));
        worker.receive();
        let b = scope.spawn(|| client.request(command("search"), "", WAIT));
        worker.receive();
        client.shutdown();
        client.shutdown();
        assert_eq!(a.join().unwrap(), Err(BridgeError::Closed));
        assert_eq!(b.join().unwrap(), Err(BridgeError::Closed));
    });
    assert_eq!(
        client.request(command("state"), "", WAIT),
        Err(BridgeError::Closed)
    );
    drop(client);
    assert_eq!(worker.stopped.load(Ordering::SeqCst), 1);
}

#[test]
fn eof_settles_pending_calls_and_rejects_all_later_calls() {
    let (client, worker) = setup();
    thread::scope(|scope| {
        let request = scope.spawn(|| client.request(command("state"), "", WAIT));
        worker.receive();
        worker.disconnect();
        assert_eq!(request.join().unwrap(), Err(BridgeError::Unavailable));
    });
    assert_eq!(
        client.request(command("state"), "", WAIT),
        Err(BridgeError::Unavailable)
    );
}

#[test]
fn write_failure_settles_pending_and_closes_the_peer() {
    let (client, worker) = setup();
    drop(worker.received);
    assert_eq!(
        client.request(command("state"), "", WAIT),
        Err(BridgeError::Unavailable)
    );
    assert_eq!(
        client.request(command("state"), "", WAIT),
        Err(BridgeError::Unavailable)
    );
}

#[test]
fn rejects_injected_line_breaks_without_submitting_or_poisoning_transport() {
    let (client, worker) = setup();
    assert_eq!(
        client.request(command("search"), "line\nbreak", WAIT),
        Err(BridgeError::InvalidRequest)
    );
    assert_eq!(
        client.request(command("search"), "ignored", Duration::ZERO),
        Err(BridgeError::TimedOut)
    );
    assert!(worker.received.try_recv().is_err());
    thread::scope(|scope| {
        let a = scope.spawn(|| client.request(command("state"), "", WAIT));
        let (id, _, _) = worker.receive();
        worker.reply(&format!("{id}:ok:healthy"));
        assert_eq!(a.join().unwrap().as_deref(), Ok("healthy"));
    });
}

#[test]
fn enqueue_keeps_mutation_before_concurrent_cancel_and_does_not_confuse_replies() {
    let (client,worker)=setup();
    let request=client.enqueue(BridgeCommand::AddAccount,"fixture",WAIT).unwrap();
    let control=client.enqueue(BridgeCommand::CancelConnection,"",WAIT).unwrap();
    let (id,command,_)=worker.receive();
    let (cancel_id,cancel,_)=worker.receive();
    assert_eq!(command,"add_account");
    assert_eq!(cancel,"cancel_connection");
    worker.reply(&format!("{cancel_id}:ok:ack"));
    worker.reply(&format!("{id}:error:CancelledError"));
    assert_eq!(control.wait(),Ok("ack".into()));
    assert_eq!(request.wait(),Err(BridgeError::Remote(RemoteError::Cancelled)));
}

#[test]
fn a_late_reply_is_expired_even_when_the_receipt_has_not_started_waiting() {
    let (client, worker) = setup();
    let timeout = Duration::from_millis(150);
    let receipt = client.enqueue(BridgeCommand::State, "", timeout).unwrap();
    let (id, _, _) = worker.receive();
    // The receipt is deliberately retained without calling wait(). Make the
    // peer send a result after the absolute deadline, then fence the reader
    // with an unrelated second round trip before awaiting the first receipt.
    thread::sleep(timeout);
    worker.reply(&format!("{id}:ok:late"));
    let next = client.enqueue(BridgeCommand::State, "", WAIT).unwrap();
    let (next_id, _, _) = worker.receive();
    worker.reply(&format!("{next_id}:ok:current"));
    assert_eq!(next.wait(), Ok("current".into()));
    assert_eq!(receipt.wait(), Err(BridgeError::TimedOut));
}