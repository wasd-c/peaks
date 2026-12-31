//! Sealed work admission/completion for the Reader. No screen state or
//! shell resources. Reject a result after the active job was superseded.
#[cfg(any(
    feature = "product-read-ui",
    all(windows, feature = "qa-product-reader")
))]
use super::Reader;
use crate::product_bridge::{Completion, ProductWorker, Ticket};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) enum Read {
    Snapshot,
    Locked,
    Lock,
    Unlock,
    ReduceMotion,
    Search,
    History,
    Archive,
    Report,
}

pub trait ReadTransport: Send + Sync {
    fn execute(&self, ticket: Ticket) -> Completion;
}

impl ReadTransport for ProductWorker {
    fn execute(&self, ticket: Ticket) -> Completion {
        self.run(ticket)
    }
}

/// No wire input or output is exposed to the UI.
pub struct ReadJob {
    token: Arc<()>,
    read: Read,
    ticket: Ticket,
}

pub struct ReadDone {
    token: Arc<()>,
    read: Read,
    completion: Completion,
}

impl ReadJob {
    /// May block on the backend. Run only on an owned background dispatcher.
    pub fn run(self, port: &dyn ReadTransport) -> ReadDone {
        let Self {
            token,
            read,
            ticket,
        } = self;
        ReadDone {
            token,
            read,
            completion: port.execute(ticket),
        }
    }
}

/// Both construction and wire admission are fixed to two locked reads.
#[cfg(any(
    feature = "product-read-ui",
    all(windows, feature = "qa-product-reader")
))]
pub(crate) struct LockedTransport(pub(super) ProductWorker);

#[cfg(any(
    feature = "product-read-ui",
    all(windows, feature = "qa-product-reader")
))]
impl ReadTransport for LockedTransport {
    fn execute(&self, ticket: Ticket) -> Completion {
        self.0.run_locked_only(ticket)
    }
}

/// Bind to the gate owned by this exact worker (no unrelated port or fake
/// path can be selected by the native application).
#[cfg(any(
    feature = "product-read-ui",
    all(windows, feature = "qa-product-reader")
))]
pub(crate) fn bind_locked(worker: ProductWorker) -> (Reader, LockedTransport) {
    let reader = Reader::locked_only(worker.reader_gate());
    (reader, LockedTransport(worker))
}

/// No token can be active without an actual queued or dispatched job, and
/// taking a job cannot leave both the old outbox and a new in-flight token.
#[derive(Default)]
pub(super) enum Mailbox {
    #[default]
    Idle,
    Queued(ReadJob),
    InFlight(Arc<()>),
}

impl Mailbox {
    pub(super) fn loading(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub(super) fn take(&mut self) -> Option<ReadJob> {
        if !matches!(self, Self::Queued(_)) {
            return None;
        }
        let Self::Queued(job) = std::mem::take(self) else {
            unreachable!("queued phase already established")
        };
        *self = Self::InFlight(job.token.clone());
        Some(job)
    }

    pub(super) fn stage(&mut self, read: Read, ticket: Ticket) {
        *self = Self::Queued(ReadJob { token: Arc::new(()), read, ticket });
    }

    pub(super) fn clear(&mut self) {
        *self = Self::Idle;
    }

    pub(super) fn accept(&mut self, done: ReadDone) -> Option<(Read, Completion)> {
        // A superseded response cannot clear either the replacement queued
        // job or its in-flight receipt. A queued job is never completable.
        if !matches!(self, Self::InFlight(token) if Arc::ptr_eq(token, &done.token)) {
            return None;
        }
        self.clear();
        Some((done.read, done.completion))
    }
}

#[cfg(test)]
mod mailbox_tests {
    use super::*;
    use crate::product_bridge::ProductGate;

    #[test]
    fn mailbox_takes_once_and_replacement_has_its_own_receipt() {
        let gate = ProductGate::default();
        let mut mailbox = Mailbox::default();
        assert!(!mailbox.loading());
        assert!(mailbox.take().is_none());
        mailbox.stage(Read::Snapshot, gate.snapshot().unwrap());
        assert!(mailbox.loading());
        let first = mailbox.take().unwrap();
        assert!(mailbox.loading());
        assert!(mailbox.take().is_none());
        mailbox.stage(Read::Snapshot, gate.snapshot().unwrap());
        assert!(matches!(&mailbox, Mailbox::Queued(_)));
        let second = mailbox.take().unwrap();
        assert!(!Arc::ptr_eq(&first.token, &second.token));
        assert!(mailbox.take().is_none());
        mailbox.clear();
        assert!(!mailbox.loading());
        assert!(mailbox.take().is_none());
    }
}