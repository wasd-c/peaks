//! One account-scoped archive cursor. Store receipts and offsets, not wire
//! IDs or raw data. The caller still owns navigation and the privacy boundary.
use crate::{
    bridge_client::BridgeError,
    product_bridge::{
        ArchiveReceipt, ArchiveStatus, ArchiveSummary, HistoryFilter, HistoryReceipt, MatchField,
        MatchGame, MatchSlot, ProductGate, ReportReceipt, Ticket,
    },
};

const WINDOW_ROWS: usize = 8;

#[derive(Default)]
pub(super) struct HistoryCursor {
    account: Option<usize>,
    receipt: Option<HistoryReceipt>,
    positions: Vec<usize>,
    filter: HistoryFilter,
    unclassified: usize,
    page: Option<ArchiveReceipt>,
    offset: usize,
    continuous: bool,
    #[cfg(feature = "dev-vault")]
    pub(super) refreshing: bool,
    accumulated: Vec<ArchiveSummary>,
    report: Option<ReportReceipt>,
    expected_report_game: Option<MatchGame>,
}

impl HistoryCursor {
    pub(super) fn select_account(&mut self, index: usize) {
        *self = Self {
            account: Some(index),
            ..Self::default()
        };
    }

    #[cfg(feature = "dev-vault")]
    pub(super) fn rank_history(
        &self,
        gate: &ProductGate,
        game: MatchGame,
    ) -> Vec<(u64, crate::product_watchlist::Rank)> {
        self.receipt
            .as_ref()
            .map(|receipt| gate.recorded_ranks(receipt, game))
            .unwrap_or_default()
    }

    #[cfg(feature = "daily")]
    pub(super) fn continuous(&mut self) {
        self.continuous = true;
    }

    #[cfg(feature = "daily")]
    pub(super) fn history_metrics(
        &self,
        gate: &ProductGate,
    ) -> Option<crate::product_bridge::HistoryMetrics> {
        gate.history_metrics(self.receipt.as_ref()?, self.filter)
    }

    #[cfg(feature = "daily")]
    pub(super) fn loaded_prefix(&self) -> usize {
        self.accumulated.len()
    }

    fn chunk(&self) -> usize {
        if self.continuous { 100 } else { WINDOW_ROWS }
    }

    pub(super) fn account(&self) -> Option<usize> {
        self.account
    }

    pub(super) fn status(&self, gate: &ProductGate) -> Option<ArchiveStatus> {
        let page = self.page.as_ref()?;
        let status = gate.archive_status(page)?;
        if self.continuous {
            if let ArchiveStatus::Ready { .. } = status
                && self.filter != HistoryFilter::All
                && !gate.archive_matches_filter(page, self.filter)
            {
                return Some(ArchiveStatus::Incomplete);
            }
            let previous = self.accumulated.len();
            return Some(match status {
                ArchiveStatus::Ready { rows } => ArchiveStatus::Ready {
                    rows: previous + rows,
                },
                ArchiveStatus::Loading { completed, total } => ArchiveStatus::Loading {
                    completed: previous + completed,
                    total: previous + total,
                },
                ArchiveStatus::Incomplete => ArchiveStatus::Incomplete,
            });
        }
        if let ArchiveStatus::Ready { rows } = status
            && self.filter != HistoryFilter::All
            && (0..rows).any(|index| self.row(gate, index).is_none())
        {
            // A report's game can disagree with the activity summary. Do not
            // place that report under the wrong game's tab.
            return Some(ArchiveStatus::Incomplete);
        }
        Some(status)
    }

    fn accepts_game(&self, game: MatchField<MatchGame>) -> bool {
        self.filter.matches(match game {
            MatchField::Value(game) => Some(game),
            _ => None,
        })
    }

    pub(super) fn row(&self, gate: &ProductGate, index: usize) -> Option<ArchiveSummary> {
        if index < self.accumulated.len() {
            self.filter(gate)?;
            return self.accumulated.get(index).cloned();
        }
        let row = gate.archive_summary(self.page.as_ref()?, index - self.accumulated.len())?;
        self.accepts_game(row.game).then_some(row)
    }

    #[cfg(feature = "product-read-ui")]
    pub(super) fn activity_summary(
        &self,
        gate: &ProductGate,
    ) -> Option<crate::product_bridge::ActivitySummary> {
        gate.activity_summary(self.receipt.as_ref()?)
    }

    pub(super) fn activity_rows(&self, gate: &ProductGate) -> Option<Vec<ArchiveSummary>> {
        let mut rows = self.accumulated.clone();
        rows.extend(gate.archive_activity_summaries(self.page.as_ref()?)?);
        Some(rows)
    }

    pub(super) fn filter(&self, gate: &ProductGate) -> Option<HistoryFilter> {
        gate.archive_status(self.page.as_ref()?)?;
        Some(self.filter)
    }

    #[cfg(feature = "product-read-ui")]
    pub(super) fn selection_count(&self, gate: &ProductGate) -> Option<usize> {
        // Number of retrievable IDs in the authorized selection, not the
        // current eight-row window or successfully hydrated report count.
        self.filter(gate)?;
        Some(self.positions.len())
    }

    pub(super) fn omitted_unclassified(&self) -> usize {
        if self.filter == HistoryFilter::All {
            0
        } else {
            self.unclassified
        }
    }

    pub(super) fn paging(&self) -> Option<(usize, usize)> {
        if self.continuous {
            return None;
        }
        self.receipt.as_ref().map(|_| {
            (
                self.offset / WINDOW_ROWS,
                self.positions.len().div_ceil(WINDOW_ROWS),
            )
        })
    }

    pub(super) fn neighbouring_offset(&self, previous: bool) -> Option<usize> {
        if self.continuous && previous {
            return None;
        }
        if previous {
            self.offset.checked_sub(WINDOW_ROWS)
        } else {
            self.offset
                .checked_add(self.chunk())
                .filter(|n| *n < self.positions.len())
        }
    }

    pub(super) fn install(
        &mut self,
        gate: &ProductGate,
        receipt: HistoryReceipt,
    ) -> Result<Option<Ticket>, BridgeError> {
        self.receipt = Some(receipt);
        // A newly selected account starts on All. A refresh of that same
        // account keeps the selected game while replacing all row receipts.
        self.select_filter(gate, self.filter)
    }

    pub(super) fn select_filter(
        &mut self,
        gate: &ProductGate,
        filter: HistoryFilter,
    ) -> Result<Option<Ticket>, BridgeError> {
        let receipt = self.receipt.as_ref().ok_or(BridgeError::InvalidRequest)?;
        let (positions, unclassified) = gate
            .filtered_history_positions(receipt, filter)
            .ok_or(BridgeError::InvalidRequest)?;
        // A new scope always starts at page one; never reuse an old row
        // ordinal or report receipt under a different game selection.
        self.accumulated.clear();
        self.positions = positions;
        self.unclassified = unclassified;
        self.filter = filter;
        self.forget_report();
        self.start_window(gate, 0)
    }

    pub(super) fn start_window(
        &mut self,
        gate: &ProductGate,
        offset: usize,
    ) -> Result<Option<Ticket>, BridgeError> {
        let history = self.receipt.as_ref().ok_or(BridgeError::InvalidRequest)?;
        if self.continuous && offset > 0 {
            if matches!(self.status(gate), Some(ArchiveStatus::Incomplete)) {
                self.accumulated = self
                    .activity_rows(gate)
                    .ok_or(BridgeError::InvalidRequest)?;
            } else {
                let page = self.page.as_ref().ok_or(BridgeError::InvalidRequest)?;
                for i in self.accumulated.len()..offset {
                    let row = gate
                        .archive_summary(page, i - self.offset)
                        .filter(|row| self.accepts_game(row.game))
                        .ok_or(BridgeError::InvalidRequest)?;
                    self.accumulated.push(row);
                }
            }
        }
        let end = offset
            .saturating_add(self.chunk())
            .min(self.positions.len());
        let positions = self
            .positions
            .get(offset..end)
            .ok_or(BridgeError::InvalidRequest)?;
        self.page = Some(gate.open_archive(history, positions)?);
        self.offset = offset;
        self.next_page(gate)
    }

    pub(super) fn next_page(&self, gate: &ProductGate) -> Result<Option<Ticket>, BridgeError> {
        gate.next_archive_page(self.page.as_ref().ok_or(BridgeError::InvalidRequest)?)
    }

    pub(super) fn begin_report(
        &mut self,
        gate: &ProductGate,
        index: usize,
    ) -> Option<Result<Ticket, BridgeError>> {
        let page = self.page.as_ref()?;
        if self.continuous {
            let row = self
                .row(gate, index)
                .or_else(|| self.activity_rows(gate)?.get(index).cloned())?;
            if !self.accepts_game(row.game) {
                return None;
            }
            self.expected_report_game = if let MatchField::Value(game) = row.game {
                Some(game)
            } else {
                None
            };
            self.report = None;
            return Some(gate.recorded_match(self.receipt.as_ref()?, *self.positions.get(index)?));
        }
        match gate.archive_status(page)? {
            ArchiveStatus::Ready { .. } => {
                if !matches!(self.status(gate), Some(ArchiveStatus::Ready { .. })) {
                    return None;
                }
                self.row(gate, index)?;
                self.expected_report_game = None;
                self.report = None;
                Some(gate.open_archive_report(page, index))
            }
            ArchiveStatus::Incomplete => {
                // A missing full record does not invalidate summaries from
                // account_activity. The user can explicitly try one exact
                // recorded row via the existing history-scoped read route.
                let summaries = self.activity_rows(gate)?;
                let row = summaries.get(index)?;
                if !self.accepts_game(row.game) {
                    return None;
                }
                let position = *self.positions.get(self.offset.checked_add(index)?)?;
                self.expected_report_game = if let MatchField::Value(game) = row.game {
                    Some(game)
                } else {
                    None
                };
                self.report = None;
                Some(gate.recorded_match(self.receipt.as_ref()?, position))
            }
            ArchiveStatus::Loading { .. } => None,
        }
    }

    pub(super) fn install_report(&mut self, report: ReportReceipt) {
        self.report = Some(report);
    }

    pub(super) fn forget_report(&mut self) {
        self.report = None;
        self.expected_report_game = None;
    }

    fn accepts_report_game(&self, game: MatchField<MatchGame>) -> bool {
        self.accepts_game(game)
            && self
                .expected_report_game
                .is_none_or(|expected| game == MatchField::Value(expected))
    }

    pub(super) fn report(&self, gate: &ProductGate) -> Option<MatchSlot> {
        match gate.recorded_report_slot(self.report.as_ref()?, 0)? {
            MatchSlot::Found(report) if !self.accepts_report_game(report.game) => {
                Some(MatchSlot::Missing)
            }
            slot => Some(slot),
        }
    }

    #[cfg(feature = "product-read-ui")]
    pub(super) fn with_report<R>(
        &self,
        gate: &ProductGate,
        read: impl FnOnce(&MatchSlot) -> R,
    ) -> Option<R> {
        gate.with_recorded_report_slot(self.report.as_ref()?, 0, |row| match row {
            MatchSlot::Found(report) if !self.accepts_report_game(report.game) => {
                read(&MatchSlot::Missing)
            }
            slot => read(slot),
        })
    }
}
