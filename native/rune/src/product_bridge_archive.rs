//! Open a bounded window of archived summaries under an existing history
//! authorization. Pages are fetched one at a time; missing data discards the
//! staged window, without hiding recent matches held by the caller. The full
//! report is fetched separately when the user opens a row.
use super::{
    ArchiveReadMode, Gate, HistoryLease, HistoryReceipt, MatchDetail, MatchField, MatchGame,
    MatchIds, MatchResult, MatchScore, MatchSlot, ProductGate, Request, Slot, Ticket, lock,
};
use crate::bridge_client::{BridgeError, RemoteError};
use std::sync::{Arc, Weak};

/// Bounds one displayed archive window, not the number of records reachable
/// through the history: callers can open any successive window of positions.
pub const MAX_ARCHIVE_WINDOW: usize = 256;

#[derive(Clone)]
pub struct ArchiveReceipt {
    history: HistoryReceipt,
    mark: Weak<()>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArchiveStatus {
    Loading { completed: usize, total: usize },
    Ready { rows: usize },
    Incomplete,
}

#[derive(Clone, PartialEq)]
pub struct ArchiveSummary {
    #[cfg(feature = "dev-vault")]
    pub(crate) personal: PersonalResult,
    pub game: MatchField<MatchGame>,
    pub result: MatchField<MatchResult>,
    pub mode: MatchField<String>,
    pub map: MatchField<String>,
    pub score: MatchField<MatchScore>,
    pub delta: MatchField<String>,
    pub played_at_ms: MatchField<u64>,
    pub duration_seconds: MatchField<u64>,
}

#[cfg(feature = "dev-vault")]
#[derive(Clone, PartialEq, Default)]
pub(crate) struct PersonalResult {
    pub board: Option<super::TftBoardSummary>,
    pub level: Option<f64>,
    pub minions: Option<f64>,
    pub kda: Option<[f64; 3]>,
    pub placement: Option<u8>,
    pub character: Option<crate::native_portrait_catalog::Id>,
    pub performance:Option<u16>,
    pub eliminations:Option<f64>,
    pub combat: Option<(f64, f64)>,
    pub shots: Option<(f64, f64)>,
    pub vision: Option<f64>,
    pub damage: Option<f64>,
}

#[cfg(feature = "dev-vault")]
fn personal(row: &MatchDetail) -> PersonalResult {
    use super::PlayerStats;
    use MatchField::Value;
    let mut result = PersonalResult::default();
    let Value(teams) = &row.details.teams else {
        return result;
    };
    for team in teams {
        let Value(players) = &team.players else {
            continue;
        };
        let Some(player) = players.iter().find(|p| p.is_self && !p.hidden) else {
            continue;
        };
        result.character = player.character;
        if let Value(board) = &player.tft_board {
            result.board = Some(board.clone());
        }
        let stats = match &player.stats {
            Value(PlayerStats::Valorant(v)) => {
                result.performance=v.performance_score;
                if let (Value(score), Value(rounds)) = (v.combat_score, v.rounds_played)
                    && rounds > 0.
                {
                    result.combat = Some((score, rounds));
                }
                if let (Value(h), Value(b), Value(l)) = (v.headshots, v.bodyshots, v.legshots)
                    && h + b + l > 0.
                {
                    result.shots = Some((h, h + b + l));
                }
                &v.kda
            }
            Value(PlayerStats::League(v)) => {
                if let Value(n)=v.damage{result.damage=Some(n);}
                if let Value(n) = v.minions {
                    result.minions = Some(n);
                }
                if let Value(vision) = v.vision {
                    result.vision = Some(vision);
                }
                &v.kda
            }
            Value(PlayerStats::Tft(v)) => {
                if let Value(n)=v.eliminations{result.eliminations=Some(n);}
                if let Value(n) = v.level {
                    result.level = Some(n);
                }
                if let Value(damage) = v.damage {
                    result.damage = Some(damage);
                }
                if let Value(place) = v.placement {
                    result.placement = Some(place);
                }
                return result;
            }
            _ => return result,
        };
        if let (Value(k), Value(d), Value(a)) = (stats.kills, stats.deaths, stats.assists) {
            result.kda = Some([k, d, a]);
        }
        break;
    }
    result
}

impl From<MatchDetail> for ArchiveSummary {
    fn from(row: MatchDetail) -> Self {
        Self {
            #[cfg(feature = "dev-vault")]
            personal: personal(&row),
            game: row.game,
            result: row.result,
            mode: row.mode,
            map: row.map,
            score: row.score,
            delta: row.delta,
            played_at_ms: row.played_at_ms,
            duration_seconds: row.duration_seconds,
        }
    }
}

// A report header borrows the current receipt's detail. Copy only its summary
// fields, never the projected teams, players, or timeline.
impl From<&MatchDetail> for ArchiveSummary {
    fn from(row: &MatchDetail) -> Self {
        Self {
            #[cfg(feature = "dev-vault")]
            personal: personal(row),
            game: row.game,
            result: row.result,
            mode: row.mode.clone(),
            map: row.map.clone(),
            score: row.score.clone(),
            delta: row.delta.clone(),
            played_at_ms: row.played_at_ms,
            duration_seconds: row.duration_seconds,
        }
    }
}

struct Pending {
    serial: u64,
    count: usize,
}

pub(super) struct ArchiveLease {
    mark: Arc<()>,
    positions: Vec<usize>,
    staged: Vec<ArchiveSummary>,
    pending: Option<Pending>,
    failed: bool,
}

impl ArchiveLease {
    pub(super) fn owns(&self, serial: u64) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|page| page.serial == serial)
    }

    pub(super) fn failed(&mut self, serial: u64) {
        if self.owns(serial) {
            self.pending = None;
            self.staged.clear();
            self.failed = true;
        }
    }

    pub(super) fn accept(&mut self, results: Vec<MatchSlot>) {
        if let Some(page) = self.pending.take() {
            if results.len() == page.count
                && results
                    .iter()
                    .all(|slot| matches!(slot, MatchSlot::Found(_)))
            {
                self.staged
                    .extend(results.into_iter().filter_map(|slot| match slot {
                        MatchSlot::Found(detail) => Some(detail.into()),
                        MatchSlot::Missing => None,
                    }));
                return;
            }
        }
        // Electron falls back to recent history if any required archived
        // report is missing. Do not mix a partial set into cardinalities.
        self.staged.clear();
        self.failed = true;
    }

    fn status(&self) -> ArchiveStatus {
        if self.failed {
            ArchiveStatus::Incomplete
        } else if self.staged.len() == self.positions.len() {
            ArchiveStatus::Ready {
                rows: self.staged.len(),
            }
        } else {
            ArchiveStatus::Loading {
                completed: self.staged.len(),
                total: self.positions.len(),
            }
        }
    }

    fn finished(&self) -> bool {
        matches!(self.status(), ArchiveStatus::Ready { .. })
    }
}

fn denied() -> BridgeError {
    BridgeError::Remote(RemoteError::PermissionDenied)
}

fn archive<'a>(gate: &'a Gate, receipt: &ArchiveReceipt) -> Result<&'a ArchiveLease, BridgeError> {
    gate.archive
        .as_ref()
        .filter(|view| Weak::ptr_eq(&receipt.mark, &Arc::downgrade(&view.mark)))
        .ok_or_else(denied)
}

fn select(lease: &HistoryLease, positions: &[usize]) -> Result<MatchIds, BridgeError> {
    let ids = positions
        .iter()
        .map(|pos| {
            lease
                .recorded
                .get(*pos)
                .and_then(Option::as_ref)
                .cloned()
                .ok_or(BridgeError::InvalidRequest)
        })
        .collect::<Result<Vec<_>, _>>()?;
    match lease.archive_mode {
        ArchiveReadMode::LegacySingles if ids.len() == 1 => Ok(MatchIds::one(
            ids.into_iter().next().ok_or(BridgeError::InvalidRequest)?,
        )),
        ArchiveReadMode::LegacySingles => Err(BridgeError::InvalidRequest),
        ArchiveReadMode::Batches(_) => {
            MatchIds::batch(ids).map_err(|_| BridgeError::InvalidRequest)
        }
    }
}

impl ProductGate {
    /// Only requested positions under the authorized account are accepted.
    /// No implicit walk of the full account, side effects or retries.
    pub fn open_archive(
        &self,
        history: &HistoryReceipt,
        positions: &[usize],
    ) -> Result<ArchiveReceipt, BridgeError> {
        if positions.len() > MAX_ARCHIVE_WINDOW {
            return Err(BridgeError::InvalidRequest);
        }
        let mut gate = lock(&self.0)?;
        let lease = self.authorised_history(&gate, history)?;
        let available: Vec<_> = lease.recorded.iter().map(Option::is_some).collect();
        lease.archive_mode.pages(&available, positions)?;
        if gate.pending[Slot::Match as usize].is_some() {
            return Err(BridgeError::Overloaded);
        }
        let mark = Arc::new(());
        let receipt = ArchiveReceipt {
            history: history.clone(),
            mark: Arc::downgrade(&mark),
        };
        gate.archive = Some(ArchiveLease {
            mark,
            positions: positions.to_vec(),
            staged: Vec::with_capacity(positions.len()),
            pending: None,
            failed: false,
        });
        Ok(receipt)
    }

    /// Issue the next page only after completing the previous one. Ready or
    /// incomplete windows do not send another request.
    pub fn next_archive_page(
        &self,
        receipt: &ArchiveReceipt,
    ) -> Result<Option<Ticket>, BridgeError> {
        let mut gate = lock(&self.0)?;
        let lease = self.authorised_history(&gate, &receipt.history)?;
        let view = archive(&gate, receipt)?;
        if view.finished() || view.failed {
            return Ok(None);
        }
        if gate.pending[Slot::Match as usize].is_some() {
            return Err(BridgeError::Overloaded);
        }
        let start = view.staged.len();
        let limit = lease.archive_mode.batch_limit().unwrap_or(1);
        let stop = (start + limit).min(view.positions.len());
        let selection = select(lease, &view.positions[start..stop])?;
        let owner = lease.account.clone();
        let ticket = self.ticket(&mut gate, Request::Match(owner, selection))?;
        gate.archive
            .as_mut()
            .expect("authorized archive under the same gate lock")
            .pending = Some(Pending {
            serial: ticket.serial,
            count: stop - start,
        });
        Ok(Some(ticket))
    }

    pub(crate) fn archive_matches_filter(&self, receipt:&ArchiveReceipt,filter:super::HistoryFilter)->bool{
        let Ok(gate)=lock(&self.0) else{return false;};
        if self.authorised_history(&gate,&receipt.history).is_err(){return false;}
        let Ok(view)=archive(&gate,receipt) else{return false;};
        view.staged.iter().all(|row|filter.matches(match row.game{MatchField::Value(game)=>Some(game),_=>None}))
    }

    pub fn archive_status(&self, receipt: &ArchiveReceipt) -> Option<ArchiveStatus> {
        let gate = lock(&self.0).ok()?;
        self.authorised_history(&gate, &receipt.history).ok()?;
        Some(archive(&gate, receipt).ok()?.status())
    }

    /// Optional lightweight rows for just this window. A partially projected
    /// activity set is never combined with a different archived receipt.
    /// Full report summaries always take precedence when available.
    pub(crate) fn archive_activity_summaries(
        &self,
        receipt: &ArchiveReceipt,
    ) -> Option<Vec<ArchiveSummary>> {
        let gate = lock(&self.0).ok()?;
        let lease = self.authorised_history(&gate, &receipt.history).ok()?;
        let view = archive(&gate, receipt).ok()?;
        if view.finished() || view.positions.is_empty() {
            return None;
        }
        view.positions
            .iter()
            .map(|pos| lease.activity_summaries.get(*pos)?.as_deref().cloned())
            .collect()
    }

    /// Application caches must still clear their copies on the same privacy
    /// or history transition as the gate. There is no bulk raw data accessor.
    pub fn archive_summary(&self, receipt: &ArchiveReceipt, row: usize) -> Option<ArchiveSummary> {
        let gate = lock(&self.0).ok()?;
        self.authorised_history(&gate, &receipt.history).ok()?;
        let view = archive(&gate, receipt).ok()?;
        if !view.finished() {
            return None;
        }
        view.staged.get(row).cloned()
    }

    pub fn open_archive_report(
        &self,
        receipt: &ArchiveReceipt,
        row: usize,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        let lease = self.authorised_history(&gate, &receipt.history)?;
        let view = archive(&gate, receipt)?;
        if !view.finished() {
            return Err(BridgeError::InvalidRequest);
        }
        let position = view.positions.get(row).ok_or(BridgeError::InvalidRequest)?;
        let id = lease
            .recorded
            .get(*position)
            .and_then(Option::as_ref)
            .cloned()
            .ok_or(BridgeError::InvalidRequest)?;
        let account = lease.account.clone();
        self.ticket(&mut gate, Request::Match(account, MatchIds::one(id)))
    }

    /// Drop only this window. A late reply cannot publish its contents; a
    /// write already dispatched to the read-side service may still finish.
    pub fn close_archive(&self, receipt: &ArchiveReceipt) {
        let Ok(mut gate) = lock(&self.0) else { return };
        if self.authorised_history(&gate, &receipt.history).is_ok()
            && let Ok(view) = archive(&gate, receipt)
        {
            if gate.pending[Slot::Match as usize].is_some_and(|serial| view.owns(serial)) {
                gate.pending[Slot::Match as usize] = None;
            }
            gate.archive = None;
        }
    }
}
