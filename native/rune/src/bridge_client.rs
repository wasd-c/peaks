//! Threaded client for the PeaksBridge pipes. This module owns correlation and
//! deadlines only. Call it from a background worker, never the UI event loop.
//! The caller owns process creation and provides a terminate callback that
//! promptly closes both pipes and does not log the subprocess's stderr.

use crate::{FrameError, MAX_FRAME_BYTES, bridge_commands::BridgeCommand, read_frame, write_frame};
#[cfg(feature = "bridge-json")]
use crate::{
    bridge_json::JsonBridgeCodec,
    bridge_pin_frame::{PinDigits, PinFrame},
};
use std::{
    collections::HashMap,
    fmt,
    io::{BufRead, Write},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        mpsc::{self, RecvTimeoutError, Sender, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_PENDING: usize = 16;
// Keep IDs exact in the existing Electron/JSON transport.
pub(crate) const MAX_ID: u64 = (1 << 53) - 1;

/// Error categories safe to expose. Sidecar messages can contain private data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RemoteError {
    Cancelled,
    Busy,
    PermissionDenied,
    InvalidInput,
    NotSupported,
    Other,
}

impl RemoteError {
    pub fn from_wire_type(kind: &str) -> Self {
        match kind {
            "CancelledError" => Self::Cancelled,
            "OperationInProgress" => Self::Busy,
            "PermissionError" => Self::PermissionDenied,
            "ValueError" | "TypeError" => Self::InvalidInput,
            "NotImplementedError" => Self::NotSupported,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BridgeError {
    Closed,
    Unavailable,
    Overloaded,
    IdExhausted,
    InvalidRequest,
    InvalidResponse,
    TimedOut,
    Remote(RemoteError),
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Closed => "The Peaks service connection is closed.",
            Self::Unavailable => "The Peaks service is not available.",
            Self::Overloaded => "The Peaks service is busy.",
            Self::IdExhausted => "The Peaks service connection must be reopened.",
            Self::InvalidRequest => "The Peaks service request is invalid.",
            Self::InvalidResponse => "The Peaks service sent an invalid response.",
            Self::TimedOut => "No response from the Peaks service; the action may still complete.",
            Self::Remote(RemoteError::Cancelled) => "Connection cancelled.",
            Self::Remote(RemoteError::Busy) => "Finish the current operation first.",
            Self::Remote(RemoteError::PermissionDenied) => {
                "This action is unavailable in the current vault state."
            }
            Self::Remote(RemoteError::InvalidInput) => {
                "The Peaks service could not accept this request."
            }
            Self::Remote(RemoteError::NotSupported) => {
                "The Peaks service does not support this request."
            }
            Self::Remote(RemoteError::Other) => "The Peaks service could not complete the request.",
        })
    }
}

impl std::error::Error for BridgeError {}

/// Parsed and already sanitized reply. Do not retain raw sidecar errors.
pub struct Reply<T> {
    pub id: u64,
    pub result: Result<T, RemoteError>,
}

pub trait BridgeCodec: Send + Sync + 'static {
    type Payload: ?Sized;
    type Output: Send + 'static;

    fn encode_request(
        &self,
        id: u64,
        command: BridgeCommand,
        payload: &Self::Payload,
    ) -> Result<String, BridgeError>;

    /// Ok(None) ignores non-replies (including Python's protocol error with
    /// null id). Never log or retain the raw line in an error.
    fn decode_reply(&self, frame: &str) -> Result<Option<Reply<Self::Output>>, BridgeError>;
}

enum EncodedFrame {
    Plain(String),
    #[cfg(feature = "bridge-json")]
    Pin(PinFrame),
}

enum QueuedFrame {
    Plain(String),
    #[cfg(feature = "bridge-json")]
    Pin,
}

struct WriteJob {
    id: u64,
    frame: QueuedFrame,
}

/// Transport phase and deadline are independent of whether the caller is
/// currently waiting on its response channel. Only a dispatched call can
/// have a correlated reply.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RequestPhase {
    Encoding,
    Queued,
    Writing,
}

struct Pending<T> {
    response: Sender<Result<T, BridgeError>>,
    deadline: Instant,
    phase: RequestPhase,
    #[cfg(feature = "bridge-json")]
    pin: Option<PinFrame>,
}

impl<T> Pending<T> {
    fn settle(self, response: Result<T, BridgeError>) {
        // Wipe a PIN still waiting for the writer before waking the caller.
        #[cfg(feature = "bridge-json")]
        drop(self.pin);
        let _ = self.response.send(response);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CloseMode {
    Abort,
    Orderly,
}

/// One winner owns reaping. A normal host quit must also wait for an
/// abort already running on the reader or writer, rather than exiting the
/// GUI process while that thread still owns the sidecar.
#[derive(Default)]
struct Termination {
    done: Mutex<bool>,
    ready: Condvar,
}

impl Termination {
    fn wait(&self) {
        let done = self.done.lock().unwrap_or_else(|e| e.into_inner());
        let _done = self.ready.wait_while(done, |done| !*done).unwrap_or_else(|e| e.into_inner());
    }
}

struct TerminationGuard(Arc<Termination>);

impl Drop for TerminationGuard {
    fn drop(&mut self) {
        *self.0.done.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.0.ready.notify_all();
    }
}

struct Session<T> {
    next_id: u64,
    pending: HashMap<u64, Pending<T>>,
    jobs: Option<SyncSender<WriteJob>>,
    closed: Option<BridgeError>,
    terminate: Option<Box<dyn FnOnce(CloseMode) + Send>>,
    termination: Arc<Termination>,
    // Dropping/timing out a written request cannot cancel it remotely.
    // Never grant a normal EOF grace period to an uncertain transport.
    abandoned_write: bool,
}

type Shared<T> = Arc<Mutex<Session<T>>>;

fn session<T>(state: &Shared<T>) -> MutexGuard<'_, Session<T>> {
    // All user callbacks and IO are outside this lock.
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn stop<T>(state: &Shared<T>, reason: BridgeError) {
    stop_with_mode(state, reason, CloseMode::Abort);
}

fn stop_with_mode<T>(state: &Shared<T>, reason: BridgeError, requested: CloseMode) {
    let (terminate, mode, done) = {
        let mut state = session(state);
        if state.closed.is_some() {
            return;
        }
        // Healthy idle sessions can close stdin, let the existing protocol
        // unwind, and reap. Faults, pending calls and unknown remote effects
        // keep the previous prompt abort path. Never send a new command.
        let mode = if requested == CloseMode::Orderly
            && state.pending.is_empty()
            && !state.abandoned_write
        {
            CloseMode::Orderly
        } else {
            CloseMode::Abort
        };
        state.closed = Some(reason);
        state.jobs.take();
        for (_, pending) in state.pending.drain() {
            pending.settle(Err(reason));
        }
        (state.terminate.take(), mode, state.termination.clone())
    };
    let _completion = TerminationGuard(done);
    if let Some(terminate) = terminate {
        terminate(mode);
    }
}

fn abandon<T>(state: &Shared<T>, id: u64) -> bool {
    let mut state = session(state);
    if let Some(pending) = state.pending.remove(&id) {
        state.abandoned_write |= pending.phase == RequestPhase::Writing;
        true
    } else {
        false
    }
}

/// Correlate under the session lock, so the accepted reply, timeout and stop
/// remain a single terminal transition. Enforce the deadline even when a
/// caller hasn't started waiting (or has been descheduled after its timeout).
fn accept_reply<T>(state: &mut Session<T>, reply: Reply<T>, now: Instant) {
    if state.pending.get(&reply.id).is_some_and(|p| p.phase == RequestPhase::Writing)
        && let Some(pending) = state.pending.remove(&reply.id)
    {
        if now >= pending.deadline {
            // Preserve the conservative close mode already used by the
            // caller-timeout path. Never expose a late successful result.
            state.abandoned_write = true;
            pending.settle(Err(BridgeError::TimedOut));
        } else {
            pending.settle(reply.result.map_err(BridgeError::Remote));
        }
    }
}

/// A request already in the writer queue. A dispatcher can enqueue the
/// original request before admitting its independent cancellation request,
/// then wait off the UI or dispatcher thread. Dropping is not cancellation:
/// the remote may already have seen the request.
#[must_use]
pub struct PendingCall<T> {
    state: Shared<T>,
    receiver: mpsc::Receiver<Result<T, BridgeError>>,
    id: u64,
    deadline: Instant,
}
impl<T> PendingCall<T> {
    pub fn wait(self) -> Result<T, BridgeError> {
        match self
            .receiver
            .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
        {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Disconnected) => Err(BridgeError::Unavailable),
            Err(RecvTimeoutError::Timeout) => {
                if abandon(&self.state, self.id) {
                    Err(BridgeError::TimedOut)
                } else {
                    self.receiver
                        .try_recv()
                        .unwrap_or(Err(BridgeError::TimedOut))
                }
            }
        }
    }

    /// An isolated caller can revoke local interest while the peer is still
    /// busy. The caller must stop or quarantine the transport on cancellation;
    /// dropping this receipt does not undo a written command.
    #[cfg(feature = "bridge-json")]
    pub(crate) fn wait_interruptible(self, cancelled: impl Fn() -> bool) -> Result<T, BridgeError> {
        while !cancelled() {
            let remaining = self.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return self.wait();
            }
            match self.receiver.recv_timeout(remaining.min(Duration::from_millis(20))) {
                Ok(outcome) => return outcome,
                Err(RecvTimeoutError::Disconnected) => return Err(BridgeError::Unavailable),
                Err(RecvTimeoutError::Timeout) => (),
            }
        }
        Err(BridgeError::Closed)
    }
}
impl<T> Drop for PendingCall<T> {
    fn drop(&mut self) {
        abandon(&self.state, self.id);
    }
}
pub struct BridgeClient<C: BridgeCodec> {
    codec: Arc<C>,
    state: Shared<C::Output>,
}

impl<C: BridgeCodec> BridgeClient<C> {
    pub fn start(
        reader: impl BufRead + Send + 'static,
        writer: impl Write + Send + 'static,
        terminate: impl FnOnce() + Send + 'static,
        codec: C,
    ) -> Result<Self, BridgeError> {
        Self::start_with_shutdown(reader, writer, move |_| terminate(), codec)
    }

    pub(crate) fn start_with_shutdown(
        mut reader: impl BufRead + Send + 'static,
        mut writer: impl Write + Send + 'static,
        terminate: impl FnOnce(CloseMode) + Send + 'static,
        codec: C,
    ) -> Result<Self, BridgeError> {
        let (jobs, queued) = mpsc::sync_channel(MAX_PENDING);
        let state = Arc::new(Mutex::new(Session {
            next_id: 1,
            pending: HashMap::new(),
            jobs: Some(jobs),
            closed: None,
            terminate: Some(Box::new(terminate)),
            termination: Arc::new(Termination::default()),
            abandoned_write: false,
        }));
        let codec = Arc::new(codec);
        let write_state = Arc::clone(&state);
        if thread::Builder::new()
            .name("peaks-bridge-write".into())
            .spawn(move || {
                while let Ok(WriteJob { id, frame }) = queued.recv() {
                    let encoded = {
                        let mut state = session(&write_state);
                        let Some(pending) = state.pending.get_mut(&id) else {
                            continue; // Expired or stopped before reaching the pipe.
                        };
                        if pending.phase != RequestPhase::Queued {
                            continue; // Only a committed queue entry may be written.
                        }
                        if Instant::now() >= pending.deadline {
                            if let Some(expired) = state.pending.remove(&id) {
                                expired.settle(Err(BridgeError::TimedOut));
                            }
                            continue;
                        }
                        pending.phase = RequestPhase::Writing;
                        match frame {
                            QueuedFrame::Plain(text) => EncodedFrame::Plain(text),
                            #[cfg(feature = "bridge-json")]
                            QueuedFrame::Pin => {
                                // The queue itself never stores PIN bytes.
                                let Some(secret) = pending.pin.take() else {
                                    continue;
                                };
                                EncodedFrame::Pin(secret)
                            }
                        }
                    };
                    let result = match encoded {
                        EncodedFrame::Plain(frame) => write_frame(&mut writer, &frame),
                        #[cfg(feature = "bridge-json")]
                        EncodedFrame::Pin(frame) => {
                            frame.write(&mut writer).map_err(FrameError::Io)
                        }
                    };
                    if result.is_err() {
                        stop(&write_state, BridgeError::Unavailable);
                        break;
                    }
                }
            })
            .is_err()
        {
            stop(&state, BridgeError::Unavailable);
            return Err(BridgeError::Unavailable);
        }
        let read_state = Arc::clone(&state);
        let read_codec = Arc::clone(&codec);
        if thread::Builder::new()
            .name("peaks-bridge-read".into())
            .spawn(move || {
                loop {
                    let frame = match read_frame(&mut reader) {
                        Ok(Some(frame)) => frame,
                        Ok(None) | Err(FrameError::Io(_)) => {
                            stop(&read_state, BridgeError::Unavailable);
                            return;
                        }
                        Err(_) => {
                            stop(&read_state, BridgeError::InvalidResponse);
                            return;
                        }
                    };
                    match read_codec.decode_reply(&frame) {
                        Ok(Some(reply)) => {
                            let mut state = session(&read_state);
                            accept_reply(&mut state, reply, Instant::now());
                        }
                        Ok(None) => {}
                        Err(_) => {
                            stop(&read_state, BridgeError::InvalidResponse);
                            return;
                        }
                    }
                }
            })
            .is_err()
        {
            stop(&state, BridgeError::Unavailable);
            return Err(BridgeError::Unavailable);
        }
        Ok(Self { codec, state })
    }

    /// The deadline covers encoding, queued writes and the reply. A timeout is
    /// not a cancellation: a request already written may have side effects.
    /// Callers must never blindly replay a timed-out mutation.
    pub fn request(
        &self,
        command: BridgeCommand,
        payload: &C::Payload,
        timeout: Duration,
    ) -> Result<C::Output, BridgeError> {
        self.enqueue(command, payload, timeout)?.wait()
    }

    /// Admit a call before waiting for its reply. The timeout starts at admission;
    /// the same bounds and ID space apply as for a synchronous request.
    pub fn enqueue(
        &self,
        command: BridgeCommand,
        payload: &C::Payload,
        timeout: Duration,
    ) -> Result<PendingCall<C::Output>, BridgeError> {
        if command == BridgeCommand::Pin {
            return Err(BridgeError::InvalidRequest);
        }
        self.enqueue_frame(timeout, |id| {
            let frame = self
                .codec
                .encode_request(id, command, payload)
                .map_err(|_| BridgeError::InvalidRequest)?;
            if frame.is_empty() || frame.len() > MAX_FRAME_BYTES || frame.contains(['\n', '\r']) {
                return Err(BridgeError::InvalidRequest);
            }
            Ok(EncodedFrame::Plain(frame))
        })
    }

    fn enqueue_frame(
        &self,
        timeout: Duration,
        encode: impl FnOnce(u64) -> Result<EncodedFrame, BridgeError>,
    ) -> Result<PendingCall<C::Output>, BridgeError> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(BridgeError::InvalidRequest)?;
        if timeout.is_zero() {
            return Err(BridgeError::TimedOut);
        }
        let (tx, rx) = mpsc::channel();
        let id = {
            let mut state = session(&self.state);
            if let Some(reason) = state.closed {
                return Err(reason);
            }
            if state.pending.len() >= MAX_PENDING {
                return Err(BridgeError::Overloaded);
            }
            let id = state.next_id;
            if id > MAX_ID {
                return Err(BridgeError::IdExhausted);
            }
            state.next_id += 1;
            state.pending.insert(
                id,
                Pending {
                    response: tx,
                    deadline,
                    phase: RequestPhase::Encoding,
                    #[cfg(feature = "bridge-json")]
                    pin: None,
                },
            );
            id
        };
        let queue = encode(id).and_then(|encoded| {
            let mut state = session(&self.state);
            if let Some(reason) = state.closed {
                return Err(reason);
            }
            if Instant::now() >= deadline {
                return Err(BridgeError::TimedOut);
            }
            let Some(pending) = state.pending.get_mut(&id) else {
                return Err(BridgeError::InvalidResponse);
            };
            let frame = match encoded {
                EncodedFrame::Plain(text) => QueuedFrame::Plain(text),
                #[cfg(feature = "bridge-json")]
                EncodedFrame::Pin(secret) => {
                    pending.pin = Some(secret);
                    QueuedFrame::Pin
                }
            };
            if pending.phase != RequestPhase::Encoding {
                return Err(BridgeError::InvalidRequest);
            }
            // Commit the phase while holding the same lock as the writer.
            // A failed send removes the reservation before any writer runs.
            pending.phase = RequestPhase::Queued;
            state
                .jobs
                .as_ref()
                .ok_or(BridgeError::Unavailable)?
                .try_send(WriteJob { id, frame })
                .map_err(|err| match err {
                    TrySendError::Full(_) => BridgeError::Overloaded,
                    TrySendError::Disconnected(_) => BridgeError::Unavailable,
                })
        });
        if let Err(error) = queue {
            session(&self.state).pending.remove(&id);
            return Err(error);
        }

        Ok(PendingCall {
            state: Arc::clone(&self.state),
            receiver: rx,
            id,
            deadline,
        })
    }

    /// One-shot close for a sensitive success that loses its host admission
    /// after a pipe ACK. Dropping this closure does not close the transport.
    #[cfg(feature = "bridge-json")]
    pub(crate) fn abort_handle(&self) -> Box<dyn FnOnce() + Send> {
        let state = Arc::clone(&self.state);
        Box::new(move || stop(&state, BridgeError::Closed))
    }

    /// Explicit shutdown and Drop are idempotent and settle all pending calls.
    pub fn shutdown(&self) {
        stop(&self.state, BridgeError::Closed);
    }

    /// Use from an owning background worker after its ordinary work is done,
    /// never for an uncertain operation or directly on the event loop.
    /// If a pipe thread already initiated termination, wait for that owner
    /// rather than declaring the sidecar disposed while it is still reaping.
    #[cfg(feature = "bridge-json")]
    pub(crate) fn shutdown_orderly(&self) {
        let termination = session(&self.state).termination.clone();
        stop_with_mode(&self.state, BridgeError::Closed, CloseMode::Orderly);
        termination.wait();
    }
}

#[cfg(feature = "bridge-json")]
impl BridgeClient<JsonBridgeCodec> {
    /// Queue the sole typed PIN command. Drop/wait/shutdown wipe a queued
    /// frame even if the writer is occupied. Once the write starts, this is
    /// not cancellation, and no retry is safe without fresh locked state.
    pub fn enqueue_pin(
        &self,
        pin: &PinDigits,
        timeout: Duration,
    ) -> Result<PendingCall<serde_json::Value>, BridgeError> {
        self.enqueue_frame(timeout, |id| PinFrame::new(id, pin).map(EncodedFrame::Pin))
    }
}

impl<C: BridgeCodec> Drop for BridgeClient<C> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(all(test, feature = "bridge-json"))]
#[path = "bridge_pin_client_tests.rs"]
mod pin_tests;

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn reply_admission_enforces_phase_and_deadline_without_a_waiting_caller() {
        let origin = Instant::now();
        let deadline = origin + Duration::from_secs(2);
        let (reply_tx, reply_rx) = mpsc::channel::<Result<&str, BridgeError>>();
        let mut state = Session {
            next_id: 2,
            pending: HashMap::from([(1, Pending {
                response: reply_tx,
                deadline,
                phase: RequestPhase::Encoding,
                #[cfg(feature = "bridge-json")]
                pin: None,
            })]),
            jobs: None,
            closed: None,
            terminate: None,
            termination: Arc::new(Termination::default()),
            abandoned_write: false,
        };
        let reply = || Reply { id: 1, result: Ok("data") };
        accept_reply(&mut state, reply(), origin);
        assert_eq!(reply_rx.try_recv(), Err(mpsc::TryRecvError::Empty));
        state.pending.get_mut(&1).unwrap().phase = RequestPhase::Queued;
        accept_reply(&mut state, reply(), origin);
        assert_eq!(reply_rx.try_recv(), Err(mpsc::TryRecvError::Empty));
        state.pending.get_mut(&1).unwrap().phase = RequestPhase::Writing;
        accept_reply(&mut state, reply(), deadline);
        assert_eq!(reply_rx.try_recv(), Ok(Err(BridgeError::TimedOut)));
        assert!(state.abandoned_write);
        assert!(state.pending.is_empty());
        accept_reply(&mut state, reply(), deadline + Duration::from_millis(1));
        assert_eq!(reply_rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));

        let (tx, rx) = mpsc::channel();
        state.pending.insert(2, Pending {
            response: tx,
            deadline,
            phase: RequestPhase::Writing,
            #[cfg(feature = "bridge-json")]
            pin: None,
        });
        accept_reply(&mut state, Reply { id: 2, result: Ok("before deadline") }, deadline - Duration::from_millis(1));
        assert_eq!(rx.try_recv(), Ok(Ok("before deadline")));
    }

    #[test]
    fn orderly_close_cannot_gracefully_reuse_an_abandoned_write() {
        let (mode_tx, mode_rx) = mpsc::channel();
        let (reply_tx, _reply_rx) = mpsc::channel::<Result<(), BridgeError>>();
        let state = Arc::new(Mutex::new(Session {
            next_id: 2,
            pending: HashMap::from([(1, Pending {
                response: reply_tx,
                deadline: Instant::now() + Duration::from_secs(3),
                phase: RequestPhase::Writing,
                #[cfg(feature = "bridge-json")]
                pin: None,
            })]),
            jobs: None,
            closed: None,
            terminate: Some(Box::new(move |mode| { mode_tx.send(mode).unwrap(); })),
            termination: Arc::new(Termination::default()),
            abandoned_write: false,
        }));
        assert!(abandon(&state, 1));
        stop_with_mode(&state, BridgeError::Closed, CloseMode::Orderly);
        assert_eq!(mode_rx.recv().unwrap(), CloseMode::Abort);
    }

    #[test]
    fn shutdown_waits_for_the_already_terminating_thread_without_repeating_callback() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (finished_tx, finished_rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(Session::<()> {
            next_id: 1,
            pending: HashMap::new(),
            jobs: None,
            closed: None,
            terminate: Some(Box::new(move |mode| {
                assert_eq!(mode, CloseMode::Abort);
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            })),
            termination: Arc::new(Termination::default()),
            abandoned_write: false,
        }));
        thread::scope(|scope| {
            let stop_thread = scope.spawn(|| stop(&state, BridgeError::Unavailable));
            started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            let waiter = scope.spawn(|| {
                let termination = session(&state).termination.clone();
                stop_with_mode(&state, BridgeError::Closed, CloseMode::Orderly);
                termination.wait();
                finished_tx.send(()).unwrap();
            });
            // Give the waiting thread a chance to schedule; it cannot finish
            // until the prior abort owner has completed its callback.
            assert_eq!(finished_rx.recv_timeout(Duration::from_millis(100)), Err(RecvTimeoutError::Timeout));
            release_tx.send(()).unwrap();
            assert_eq!(finished_rx.recv_timeout(Duration::from_secs(2)), Ok(()));
            stop_thread.join().unwrap();
            waiter.join().unwrap();
        });
    }
}