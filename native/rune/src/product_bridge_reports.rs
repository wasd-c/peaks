//! Report results are leased to the current account view and selection. GUI
//! code can look at one requested position, but cannot fetch a remote ID or
//! inspect a stale or foreign receipt. No new transport command lives here.
use super::{HistoryReceipt, MatchSlot, ProductGate, Shared, Ticket, lock};
use crate::{
    bridge_client::BridgeError,
    product_history_paging::{ArchivePage, ArchivePages},
};
use std::sync::{Arc, Weak};

/// Opaque render handle. It does not own the result and becomes unusable
/// after a new match request, account change, lock, private mode or shutdown.
#[derive(Clone)]
pub struct ReportReceipt {
    owner: Weak<std::sync::Mutex<super::Gate>>,
    serial: u64,
}

impl ReportReceipt {
    pub(super) fn new(owner: &Shared, serial: u64) -> Self {
        Self {
            owner: Arc::downgrade(owner),
            serial,
        }
    }
}

pub(super) struct ReportLease {
    serial: u64,
    history_serial: u64,
    slots: Vec<MatchSlot>,
}

impl ReportLease {
    pub(super) fn new(serial: u64, history_serial: u64, slots: Vec<MatchSlot>) -> Self {
        Self {
            serial,
            history_serial,
            slots,
        }
    }
}

/// A planned page borrows the same history receipt from planning through
/// dispatch; it cannot be paired with another account's receipt by mistake.
pub struct RecordedPage<'a> {
    receipt: &'a HistoryReceipt,
    page: ArchivePage<'a>,
}

impl RecordedPage<'_> {
    /// Display positions in the currently requested page. Never remote IDs.
    pub fn positions(&self) -> &[usize] {
        match &self.page {
            ArchivePage::Single(index) => std::slice::from_ref(index),
            ArchivePage::Batch(indices) => indices,
        }
    }
}

pub struct RecordedPages<'a> {
    receipt: &'a HistoryReceipt,
    pages: ArchivePages<'a>,
}

impl<'a> Iterator for RecordedPages<'a> {
    type Item = RecordedPage<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.pages.next().map(|page| RecordedPage {
            receipt: self.receipt,
            page,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.pages.size_hint()
    }
}
impl ExactSizeIterator for RecordedPages<'_> {}

impl ProductGate {
    /// Plan authorized positions and bind their originating history. Consume
    /// the first page's report before starting the next; each is reauthorized.
    pub fn recorded_pages<'a>(
        &self,
        receipt: &'a HistoryReceipt,
        requested: &'a [usize],
    ) -> Result<RecordedPages<'a>, BridgeError> {
        let gate = lock(&self.0)?;
        let lease = self.authorised_history(&gate, receipt)?;
        let available: Vec<_> = lease.recorded.iter().map(Option::is_some).collect();
        let pages = lease.archive_mode.pages(&available, requested)?;
        Ok(RecordedPages { receipt, pages })
    }

    pub fn recorded_page(&self, page: RecordedPage<'_>) -> Result<Ticket, BridgeError> {
        match page.page {
            ArchivePage::Single(index) => self.recorded_match(page.receipt, index),
            ArchivePage::Batch(indices) => self.recorded_match_batch(page.receipt, indices),
        }
    }

    /// Index is the zero-based position in this request, not the history row
    /// position or a match identity. None denotes a stale/foreign receipt or
    /// an invalid position. Some(Missing) is a valid, unavailable match.
    ///
    /// The caller must promptly drop previously rendered data and clear its
    /// view cache on the same privacy or navigation transition as the gate.
    pub fn recorded_report_slot(&self, receipt: &ReportReceipt, index: usize) -> Option<MatchSlot> {
        self.with_recorded_report_slot(receipt, index, Clone::clone)
    }

    /// Scoped rendering avoids cloning the entire projected roster and timeline.
    /// The callback is crate-only and must not invoke the gate recursively.
    pub(crate) fn with_recorded_report_slot<R>(
        &self,
        receipt: &ReportReceipt,
        index: usize,
        read: impl FnOnce(&MatchSlot) -> R,
    ) -> Option<R> {
        let gate = lock(&self.0).ok()?;
        let report = gate.reports.as_ref()?;
        if report.serial != receipt.serial
            || !Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
        {
            return None;
        }
        let history = HistoryReceipt {
            owner: receipt.owner.clone(),
            serial: report.history_serial,
        };
        self.authorised_history(&gate, &history).ok()?;
        report.slots.get(index).map(read)
    }
}
