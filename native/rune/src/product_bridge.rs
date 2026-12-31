//! Typed, opt-in seam for a future installed host; never selected by the Rune
//! preview. These bridge observations are not all pure in production: state
//! and account_activity may record local observations, and locked_riot_status
//! can ask the local Riot integration for presence. No implicit retries.
use crate::{
    bridge_client::{BridgeClient, BridgeError, RemoteError},
    bridge_commands::BridgeCommand,
    bridge_json::JsonBridgeCodec,
    bridge_pin_frame::PinDigits,
    identity_projection::WireIdentity,
    locked_session::LockedStatus,
    product_match_contract::{MatchId, MatchIds},
    product_reduce_motion::{ReduceMotionPreference, SetReduceMotion},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, MutexGuard, Weak},
    time::Duration,
};

#[cfg(feature = "dev-vault")]
#[path = "dev_actions.rs"]
pub(crate) mod dev;
#[path = "product_bridge_archive.rs"]
mod archive;
#[path = "product_activity_summary.rs"]
mod activity_summary;
#[cfg(feature = "daily")]
pub(crate) use activity_summary::known_label;
#[cfg(all(windows, feature = "product-bridge"))]
#[path = "product_bridge_install.rs"]
mod install;
#[path = "product_bridge_projection.rs"]
mod projection;
#[cfg(all(windows, feature = "qa-product-reader"))]
#[path = "product_reader_pipe_smoke.rs"]
mod reader_pipe_smoke;
#[path = "product_bridge_reports.rs"]
mod reports;
#[path = "product_bridge_search.rs"]
mod search;
#[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
#[path = "dev_reader_pipe.rs"]
mod dev_reader_pipe;
#[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
pub use dev_reader_pipe::{run_dev_reader_pipe, smoke_dev_reader_pipe};
pub use search::SearchHit;
#[cfg(feature = "product-read-ui")]
pub(crate) use search::RecentSearchReceipt;
#[path = "product_bridge_unlock.rs"]
mod unlock;
pub use crate::product_account_readiness::AccountReadiness;
pub use crate::product_game_launch::{GameLaunchProgress, LaunchGame, LaunchPhase};
use crate::product_history_paging::ArchiveReadMode;
pub use crate::product_history_paging::HistoryFilter;
pub use crate::product_match_contract::{
    MatchDetail, MatchField, MatchGame, MatchResult, MatchScore, MatchSlot,
};
pub use crate::product_match_details::{
    AnonymousDetails, AnonymousPlayer, AnonymousTeam, Kda, LeagueStats, PlayerStats, RoundEvent,
    TeamScore, TftBoardSummary, TftGrouping, TftStats, TftTraitSummary, TftUnitSummary,
    ValorantRound, ValorantStats, ValorantPresentation,
};
use archive::ArchiveLease;
pub use archive::{ArchiveReceipt, ArchiveStatus, ArchiveSummary, MAX_ARCHIVE_WINDOW};
use projection::{ActivityData, Model, project_activity, project_state, project_vault_lock};
pub use projection::{ActivitySummary, PinMode, Vault};
#[path = "product_bridge_watchlist.rs"]
mod watchlist;
pub(crate) use watchlist::WatchlistReceipt;
#[cfg(all(windows, feature = "qa-product-reader-headless"))]
pub use reader_pipe_smoke::smoke_locked_headless_rune_pipe;
#[cfg(all(windows, feature = "qa-demo-archive-reader"))]
#[path = "product_demo_archive_pipe_smoke.rs"]
mod demo_archive_pipe;
#[cfg(all(windows, feature = "qa-demo-archive-reader"))]
pub use demo_archive_pipe::smoke_demo_archive_rune_pipe;
#[cfg(all(windows, feature = "qa-product-reader"))]
pub use reader_pipe_smoke::smoke_locked_reader_pipe;
use reports::ReportLease;
pub use reports::{RecordedPage, RecordedPages, ReportReceipt};

#[derive(Clone)]
pub struct SnapshotReceipt {
    owner: Weak<Mutex<Gate>>,
    revision: u64,
}
#[derive(Clone)]
pub struct Snapshot {
    #[cfg(feature="dev-vault")]
    pub(crate) desktop:dev::Desktop,
    #[cfg(feature = "dev-vault")]
    pub(crate) dev_status: &'static str,
    #[cfg(feature = "dev-vault")]
    pub(crate) dev_busy: bool,
    pub vault: Vault,
    pub pin_mode: PinMode,
    pub privacy_active: bool,
    pub reduce_motion: ReduceMotionPreference,
    pub owned_account_count: usize,
    /// Only an index into the roster used for this receipt; never a wire ID.
    pub active_account: Option<usize>,
    pub receipt: SnapshotReceipt,
}

#[cfg(feature = "daily")]
#[path = "daily_locked_actions.rs"]
mod locked_actions;
#[cfg(feature = "daily")]
pub use locked_actions::LockPreview;
#[cfg(feature = "daily")]
pub(crate) use locked_actions::{LockedAction, LockedNotice};

pub enum Observation {
    Snapshot(Snapshot),
    LockedSession(LockedStatus),
    #[cfg(feature = "daily")]
    LockPreview(LockedStatus, Box<LockPreview>),
    ReduceMotion(ReduceMotionPreference),
    Search(Vec<SearchHit>),
    AccountActivity {
        summary: ActivitySummary,
        history: HistoryReceipt,
    },
    RecordedMatches(ReportReceipt),
    /// A page settled; read its status using the original ArchiveReceipt.
    ArchiveProgress,
}

/// Opaque selection authorisation for the latest accepted activity reply.
/// No ID or private report data leaves the controller through this handle.
#[derive(Clone)]
pub struct HistoryReceipt {
    owner: Weak<Mutex<Gate>>,
    serial: u64,
}

#[cfg(feature="daily")]
#[derive(Default,Clone,Copy)]
pub(crate) struct HistoryMetrics {
    pub wins:usize,
    pub outcomes:usize,
    pub seconds:u64,
    pub delta:Option<i64>,
}
struct HistoryLease {
    #[cfg(feature="daily")]
    metrics:[HistoryMetrics;4],
    #[cfg(feature="dev-vault")]
    ranks:Vec<(u64,crate::product_watchlist::Rank)>,
    serial: u64,
    account: WireIdentity,
    recorded: Vec<Option<MatchId>>,
    recorded_games: Vec<Option<MatchGame>>,
    activity_summaries: Vec<Option<Box<ArchiveSummary>>>,
    #[cfg(feature = "product-read-ui")]
    activity_summary: ActivitySummary,
    archive_mode: ArchiveReadMode,
}

#[derive(Default)]
struct Gate {
    #[cfg(feature="daily")]
    setup_permit: bool,
    #[cfg(feature = "daily")]
    lock_preview_permit: bool,
    serial: u64,
    revision: u64,
    watchlist_revision: u64,
    #[cfg(feature = "product-read-ui")]
    recent_search_revision: u64,
    pending: [Option<u64>; Slot::COUNT],
    // An uncertain lock is terminal for this transport. Only the exact
    // correlated, validated locked response can clear this fence.
    lock_unconfirmed: bool,
    // Assigned only by the synthetic test factory in this revision.
    unlock_permit: Option<Duration>,
    unlock_unconfirmed: bool,
    // The existing Search API cannot be safely interrupted by a wire Lock.
    // Only the synthetic test factory can mint this separate capability.
    search_permit: Option<Duration>,
    search_work: Option<search::SearchWork>,
    search_unconfirmed: bool,
    model: Option<Model>,
    history: Option<HistoryLease>,
    reports: Option<ReportLease>,
    archive: Option<ArchiveLease>,
    host_private: bool,
    shutdown: bool,
    #[cfg(all(windows, feature = "product-bridge"))]
    transport_claimed: bool,
}
impl Gate {
    fn revoke(&mut self) {
        if self.search_work.take().is_some_and(search::SearchWork::detach) {
            self.search_unconfirmed = true;
        }
        self.pending = [None; Slot::COUNT];
        self.model = None;
        self.history = None;
        self.reports = None;
        self.archive = None;
        self.revision = 0;
        self.watchlist_revision = 0;
        #[cfg(feature = "product-read-ui")]
        { self.recent_search_revision = 0; }
    }

    fn stamp(&mut self, slot: Slot) -> Result<u64, BridgeError> {
        if self.shutdown {
            return Err(BridgeError::Closed);
        }
        if self.lock_unconfirmed || self.unlock_unconfirmed || self.search_unconfirmed {
            return Err(BridgeError::Closed);
        }
        if self.search_work.is_some() {
            return Err(BridgeError::Overloaded);
        }
        self.serial = self.serial.checked_add(1).ok_or(BridgeError::IdExhausted)?;
        self.pending[slot as usize] = Some(self.serial);
        Ok(self.serial)
    }
}
type Shared = Arc<Mutex<Gate>>;
fn lock(shared: &Shared) -> Result<MutexGuard<'_, Gate>, BridgeError> {
    shared.lock().map_err(|_| BridgeError::Unavailable)
}
#[derive(Clone, Copy)]
enum Slot {
    State,
    Locked,
    Account,
    Match,
    Lock,
    Unlock,
    Settings,
    Search,
}
impl Slot {
    const COUNT: usize = Self::Search as usize + 1;
}
enum Request {
    State,
    Locked,
    #[cfg(feature = "daily")]
    LockedAction(LockedAction, String),
    Lock,
    Unlock(Option<PinDigits>),
    ReduceMotion(SetReduceMotion),
    Search(search::SearchQuery),
    Account(WireIdentity),
    Match(WireIdentity, MatchIds),
    #[cfg(feature = "dev-vault")]
    Dev(dev::Action, Option<WireIdentity>),
}
impl Request {
    fn slot(&self) -> Slot {
        match self {
            #[cfg(feature = "dev-vault")]
            Self::Dev(..) => Slot::State,
            Self::State => Slot::State,
            Self::Locked => Slot::Locked,
            #[cfg(feature = "daily")]
            Self::LockedAction(..) => Slot::Locked,
            Self::Lock => Slot::Lock,
            Self::Unlock(_) => Slot::Unlock,
            Self::ReduceMotion(_) => Slot::Settings,
            Self::Search(_) => Slot::Search,
            Self::Account(_) => Slot::Account,
            Self::Match(..) => Slot::Match,
        }
    }
    fn wire(&self) -> Option<(BridgeCommand, Value, Duration)> {
        Some(match self {
            #[cfg(feature = "dev-vault")]
            Self::Dev(action, id) => action.wire(id.as_ref()),
            Self::Unlock(_) | Self::Search(_) => return None,
            Self::State => (BridgeCommand::State, json!({}), Duration::from_secs(8)),
            Self::Lock => (BridgeCommand::Lock, json!({}), Duration::from_secs(8)),
            Self::ReduceMotion(setting) => {
                let (command, payload) = setting.wire();
                (command, payload, Duration::from_secs(8))
            }
            Self::Locked => (
                BridgeCommand::LockedRiotStatus,
                json!({}),
                Duration::from_secs(4),
            ),
            #[cfg(feature = "daily")]
            Self::LockedAction(action, token) => action.wire(token),
            Self::Account(id) => (
                BridgeCommand::AccountActivity,
                json!({"accountId": id.as_wire()}),
                Duration::from_secs(8),
            ),
            Self::Match(id, selection) => {
                let mut payload = selection.wire_fields();
                payload.insert("accountId".into(), json!(id.as_wire()));
                (
                    BridgeCommand::AccountMatch,
                    Value::Object(payload),
                    Duration::from_secs(8),
                )
            }
        })
    }
}

/// A sealed operation. The UI cannot choose a raw command, inject a path or
/// hand in an arbitrary account ID. The worker consumes the ticket once.
pub struct Ticket {
    owner: Weak<Mutex<Gate>>,
    serial: u64,
    request: Request,
}
pub struct Completion {
    ticket: Ticket,
    result: Result<Acquired, BridgeError>,
}
enum Acquired {
    State(Model, Option<unlock::UnlockReplyLease>),
    Locked(LockedStatus),
    #[cfg(feature = "daily")]
    LockPreview(LockedStatus, Box<LockPreview>),
    ReduceMotion(Model),
    Search(Vec<SearchHit>),
    Account(ActivityData),
    Match(Vec<MatchSlot>),
}

#[derive(Default)]
pub struct ProductGate(Shared);

impl ProductGate {
    #[cfg(all(windows, feature = "product-installed-host"))]
    pub(crate) fn share_for_dispatch(&self) -> Self {
        Self(self.0.clone())
    }

    pub fn snapshot(&self) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        self.ticket(&mut gate, Request::State)
    }

    /// Admit only the newest public, verified, unlocked snapshot. Staging
    /// the operation first revokes the roster, reports and all other tickets.
    /// No arguments, editing permission, or secret is conveyed by a lock.
    pub fn lock_vault(&self, receipt: &SnapshotReceipt) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        if self.public_snapshot_model(&gate, receipt).is_none() {
            return Err(BridgeError::Remote(RemoteError::PermissionDenied));
        }
        gate.revoke();
        if gate.search_unconfirmed {
            gate.lock_unconfirmed = true;
            return Err(BridgeError::Closed);
        }
        let ticket = self.ticket(&mut gate, Request::Lock)?;
        gate.lock_unconfirmed = true;
        Ok(ticket)
    }

    pub(crate) fn lock_unconfirmed(&self) -> bool {
        lock(&self.0)
            .map(|gate| gate.lock_unconfirmed)
            .unwrap_or(true)
    }

    /// Only a supported field in the current public, unlocked snapshot may
    /// be changed; the UI has no way to send arbitrary settings payloads.
    pub fn set_reduce_motion(
        &self,
        receipt: &SnapshotReceipt,
        setting: SetReduceMotion,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        let model = self
            .public_snapshot_model(&gate, receipt)
            .ok_or(BridgeError::Remote(RemoteError::PermissionDenied))?;
        let ReduceMotionPreference::Value(previous) = model.reduce_motion else {
            return Err(BridgeError::InvalidRequest);
        };
        if gate.pending[Slot::Settings as usize].is_some() {
            return Err(BridgeError::Overloaded);
        }
        if previous == setting.value() {
            return Err(BridgeError::InvalidRequest);
        }
        self.ticket(&mut gate, Request::ReduceMotion(setting))
    }

    /// Read the latest launch hint for this exact public snapshot scope.
    /// No earlier receipt may reveal play activity after an account or
    /// privacy boundary. An absent status neither retries nor launches.
    pub fn game_launch_progress(&self, receipt: &SnapshotReceipt) -> Option<GameLaunchProgress> {
        let gate = lock(&self.0).ok()?;
        self.public_snapshot_model(&gate, receipt)?.game_launch
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn game_preferences(&self, receipt: &SnapshotReceipt) -> Option<crate::product_game_preferences::GamePreferences> {
        let gate = lock(&self.0).ok()?;
        Some(self.public_snapshot_model(&gate, receipt)?.game_preferences)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn settings_preferences(&self, receipt: &SnapshotReceipt) -> Option<crate::product_settings_snapshot::SettingsSnapshot> {
        let gate = lock(&self.0).ok()?;
        Some(self.public_snapshot_model(&gate, receipt)?.settings_preferences)
    }

    /// Readiness is an optional presentation badge, never command authority
    /// and never a way to retrieve a connection or authentication record.
    pub fn account_readiness(
        &self,
        receipt: &SnapshotReceipt,
        position: usize,
    ) -> Option<AccountReadiness> {
        let gate = lock(&self.0).ok()?;
        self.public_snapshot_model(&gate, receipt)?
            .readiness
            .get(position)
            .copied()
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_account_cards<R>(
        &self,
        receipt: &SnapshotReceipt,
        read: impl FnOnce(&[Option<crate::product_account_card::AccountCard>], &[AccountReadiness], Option<usize>) -> R,
    ) -> Option<R> {
        let gate = lock(&self.0).ok()?;
        let model = self.public_snapshot_model(&gate, receipt)?;
        Some(read(&model.account_cards, &model.readiness, model.active))
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_live<R>(&self, receipt: &SnapshotReceipt,
        read: impl FnOnce(&crate::product_live_snapshot::LiveState) -> R,
    ) -> Option<R> {
        let gate = lock(&self.0).ok()?;
        let model = self.public_snapshot_model(&gate, receipt)?;
        Some(read(&model.live))
    }

    fn public_snapshot_model<'a>(
        &self,
        gate: &'a Gate,
        receipt: &SnapshotReceipt,
    ) -> Option<&'a Model> {
        if gate.shutdown
            || gate.lock_unconfirmed
            || gate.unlock_unconfirmed
            || gate.search_unconfirmed
            || gate.host_private
            || gate.revision != receipt.revision
            || !Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
        {
            return None;
        }
        let model = gate.model.as_ref()?;
        (!model.streamer && model.vault == Vault::Unlocked).then_some(model)
    }

    pub fn locked_session(&self) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        if gate.shutdown {
            return Err(BridgeError::Closed);
        }
        if !matches!(
            gate.model,
            Some(Model {
                vault: Vault::Locked,
                pin_mode: PinMode::Unlock,
                ..
            })
        ) {
            return Err(BridgeError::Remote(RemoteError::PermissionDenied));
        }
        self.ticket(&mut gate, Request::Locked)
    }

    /// Request an owned account from the latest accepted roster, not an
    /// arbitrary string or a stale index from a removed/reordered account.
    pub fn account_activity(
        &self,
        receipt: &SnapshotReceipt,
        index: usize,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        if gate.shutdown {
            return Err(BridgeError::Closed);
        }
        if !Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
            || receipt.revision != gate.revision
            || gate.host_private
        {
            return Err(BridgeError::Remote(RemoteError::PermissionDenied));
        }
        let id = gate
            .model
            .as_ref()
            .filter(|model| model.vault == Vault::Unlocked && !model.streamer)
            .and_then(|model| model.accounts.get(index))
            .cloned()
            .ok_or(BridgeError::Remote(RemoteError::PermissionDenied))?;
        gate.history = None;
        gate.reports = None;
        gate.archive = None;
        gate.pending[Slot::Match as usize] = None;
        self.ticket(&mut gate, Request::Account(id))
    }

    /// Expose the shape of the authorized list without its wire identifiers.
    /// Slots remain stable if a legacy record is not directly retrievable.
    pub fn recorded_match_slots(&self, receipt: &HistoryReceipt) -> Option<Vec<bool>> {
        let gate = lock(&self.0).ok()?;
        let lease = self.authorised_history(&gate, receipt).ok()?;
        Some(lease.recorded.iter().map(Option::is_some).collect())
    }

    /// Return the owned receipt's visible positions in the original activity
    /// order, and the number of unclassified retrievable records. No IDs or
    /// raw labels leave the gate, and filtering grants no new authority.
    pub(crate) fn filtered_history_positions(
        &self,
        receipt: &HistoryReceipt,
        filter: HistoryFilter,
    ) -> Option<(Vec<usize>, usize)> {
        let gate = lock(&self.0).ok()?;
        let lease = self.authorised_history(&gate, receipt).ok()?;
        let mut positions = Vec::new();
        let mut unclassified = 0;
        for (index, (id, game)) in lease.recorded.iter().zip(&lease.recorded_games).enumerate() {
            if id.is_none() {
                continue;
            }
            if game.is_none() {
                unclassified += 1;
            }
            if filter.matches(*game) {
                positions.push(index);
            }
        }
        Some((positions, unclassified))
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn activity_summary(&self, receipt: &HistoryReceipt) -> Option<ActivitySummary> {
        let gate = lock(&self.0).ok()?;
        Some(self.authorised_history(&gate, receipt).ok()?.activity_summary)
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn recorded_ranks(&self,receipt:&HistoryReceipt,game:MatchGame)->Vec<(u64,crate::product_watchlist::Rank)>{
        let Ok(gate)=lock(&self.0) else{return vec![];};
        let Ok(lease)=self.authorised_history(&gate,receipt) else{return vec![];};
        let mut points=lease.ranks.iter().copied().filter(|(_,r)|r.game==game).collect::<Vec<_>>();
        points.sort_by_key(|(t,_)|*t);
        points.drain(..points.len().saturating_sub(50));
        points
    }

    #[cfg(feature="daily")]
    pub(crate) fn history_metrics(&self,receipt:&HistoryReceipt,filter:HistoryFilter)->Option<HistoryMetrics>{
        let gate=lock(&self.0).ok()?;
        let lease=self.authorised_history(&gate,receipt).ok()?;
        Some(lease.metrics[match filter{
            HistoryFilter::All=>0,HistoryFilter::Valorant=>1,HistoryFilter::League=>2,HistoryFilter::Tft=>3
        }])
    }

    pub fn recorded_batch_limit(&self, receipt: &HistoryReceipt) -> Option<usize> {
        let gate = lock(&self.0).ok()?;
        self.authorised_history(&gate, receipt)
            .ok()
            .and_then(|lease| lease.archive_mode.batch_limit())
    }

    pub fn recorded_match(
        &self,
        receipt: &HistoryReceipt,
        index: usize,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        let lease = self.authorised_history(&gate, receipt)?;
        let id = lease
            .recorded
            .get(index)
            .and_then(Option::as_ref)
            .cloned()
            .ok_or(BridgeError::InvalidRequest)?;
        let account = lease.account.clone();
        self.ticket(&mut gate, Request::Match(account, MatchIds::one(id)))
    }

    pub fn recorded_match_batch(
        &self,
        receipt: &HistoryReceipt,
        indices: &[usize],
    ) -> Result<Ticket, BridgeError> {
        // Bound before allocation; Python uses 40, not the byte framing limit.
        if !(1..=40).contains(&indices.len()) {
            return Err(BridgeError::InvalidRequest);
        }
        let mut gate = lock(&self.0)?;
        let lease = self.authorised_history(&gate, receipt)?;
        if lease
            .archive_mode
            .batch_limit()
            .is_none_or(|limit| indices.len() > limit)
        {
            return Err(BridgeError::InvalidRequest);
        }
        let ids = indices
            .iter()
            .map(|index| {
                lease
                    .recorded
                    .get(*index)
                    .and_then(Option::as_ref)
                    .cloned()
                    .ok_or(BridgeError::InvalidRequest)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let selection = MatchIds::batch(ids).map_err(|_| BridgeError::InvalidRequest)?;
        let account = lease.account.clone();
        self.ticket(&mut gate, Request::Match(account, selection))
    }

    fn authorised_history<'a>(
        &self,
        gate: &'a Gate,
        receipt: &HistoryReceipt,
    ) -> Result<&'a HistoryLease, BridgeError> {
        let denied = BridgeError::Remote(RemoteError::PermissionDenied);
        if gate.shutdown {
            return Err(BridgeError::Closed);
        }
        let lease = gate.history.as_ref().ok_or(denied)?;
        if lease.serial != receipt.serial || !Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
        {
            return Err(denied);
        }
        let model = gate.model.as_ref().ok_or(denied)?;
        if gate.host_private
            || model.streamer
            || model.vault != Vault::Unlocked
            || !model.accounts.contains(&lease.account)
        {
            return Err(denied);
        }
        Ok(lease)
    }

    fn ticket(&self, gate: &mut Gate, request: Request) -> Result<Ticket, BridgeError> {
        if matches!(request, Request::Match(..))
            && let Some(pending) = gate.pending[Slot::Match as usize]
            && gate.archive.as_ref().is_some_and(|view| view.owns(pending))
        {
            return Err(BridgeError::Overloaded);
        }
        let serial = gate.stamp(request.slot())?;
        if matches!(request, Request::Match(..)) {
            gate.reports = None;
        }
        Ok(Ticket {
            owner: Arc::downgrade(&self.0),
            serial,
            request,
        })
    }

    /// Call when leaving a player's view. Pending account data no longer
    /// belongs to the screen, but the verified root roster may remain eligible
    /// for the next view. This cannot cancel a dispatch already written.
    pub fn close_account_view(&self) {
        if let Ok(mut gate) = lock(&self.0) {
            gate.pending[Slot::Account as usize] = None;
            gate.pending[Slot::Match as usize] = None;
            gate.history = None;
            gate.reports = None;
            gate.archive = None;
        }
    }

    /// Leaving a single report drops its details and the detail in flight,
    /// without invalidating the already verified archive under the same account.
    pub fn close_report_view(&self) {
        if let Ok(mut gate) = lock(&self.0) {
            let index = Slot::Match as usize;
            if !gate.pending[index].is_some_and(|serial| {
                gate.archive
                    .as_ref()
                    .is_some_and(|archive| archive.owns(serial))
            }) {
                gate.pending[index] = None;
            }
            gate.reports = None;
        }
    }

    /// Call before a lock/unlock, reconnect, shutdown or data authority
    /// change. Non-private mode must never implicitly restore old tickets.
    pub fn invalidate(&self) {
        if let Ok(mut gate) = lock(&self.0) {
            gate.revoke();
        }
    }

    pub fn set_private(&self, private: bool) {
        if let Ok(mut gate) = lock(&self.0) {
            if gate.host_private != private {
                gate.revoke();
                gate.host_private = private;
            }
        }
    }

    /// Only accepted completions leave the gate, so no UI ever accesses an
    /// unprojected response. None means stale, superseded or a foreign gate.
    pub fn complete(&self, completion: Completion) -> Option<Result<Observation, BridgeError>> {
        let mut gate = lock(&self.0).ok()?;
        let slot = completion.ticket.request.slot();
        if !self.matches(&gate, &completion.ticket) {
            return None;
        }
        gate.pending[slot as usize] = None;
        if matches!(slot, Slot::Search) {
            gate.search_work = None;
        }
        let value = match completion.result {
            Ok(value) => value,
            Err(error) => {
                if let Some(view) = &mut gate.archive {
                    view.failed(completion.ticket.serial);
                }
                if matches!(slot, Slot::State | Slot::Lock | Slot::Unlock)
                    || matches!(
                        error,
                        BridgeError::Unavailable
                            | BridgeError::TimedOut
                            | BridgeError::Closed
                            | BridgeError::InvalidResponse
                            | BridgeError::Remote(RemoteError::PermissionDenied)
                    )
                {
                    gate.revoke();
                }
                return Some(Err(error));
            }
        };
        let observation = match value {
            Acquired::State(mut model, unlock_lease) => {
                if let Some(lease) = unlock_lease {
                    if !matches!(slot, Slot::Unlock) {
                        gate.revoke();
                        return Some(Err(BridgeError::InvalidResponse));
                    }
                    lease.accept();
                }
                if matches!(slot, Slot::Lock) {
                    if model.vault != Vault::Locked || model.pin_mode != PinMode::Unlock {
                        // This remains unconfirmed and can't be retried through
                        // this worker even if the invalid reply looked unlocked.
                        gate.revoke();
                        return Some(Err(BridgeError::InvalidResponse));
                    }
                    gate.lock_unconfirmed = false;
                }
                if matches!(slot, Slot::Unlock) {
                    gate.unlock_unconfirmed = false;
                }
                if gate.host_private || model.streamer {
                    model.accounts.clear();
                    #[cfg(feature="dev-vault")]
                    {model.desktop=Default::default();}
                    #[cfg(feature = "product-read-ui")]
                    model.account_cards.clear();
                    model.readiness.clear();
                    model.active = None;
                    model.game_launch = None;
                    #[cfg(feature = "product-read-ui")]
                    {
                        model.game_preferences = Default::default();
                        model.settings_preferences = Default::default();
                    }
                    model.watchlist = None;
                }
                // No recent player labels are retained by a host that cannot
                // search, or across a private boundary. Each accepted snapshot
                // has its own click scope, even when the roster is unchanged.
                #[cfg(feature = "product-read-ui")]
                if gate.host_private || model.streamer || gate.search_permit.is_none() {
                    model.recent_searches = None;
                }
                let boundary_changed = gate.model.as_ref().is_none_or(|old| {
                    #[cfg(feature="dev-vault")]
                    if old.desktop.aliases!=model.desktop.aliases{return true;}
                    old.vault != model.vault
                        || old.pin_mode != model.pin_mode
                        || old.streamer != model.streamer
                });
                let roster_changed = gate
                    .model
                    .as_ref()
                    .is_none_or(|old| old.accounts != model.accounts || old.active != model.active);
                let watchlist_changed = gate
                    .model
                    .as_ref()
                    .is_none_or(|old| old.watchlist != model.watchlist);
                if boundary_changed {
                    gate.revoke();
                }
                if boundary_changed || roster_changed || watchlist_changed {
                    gate.watchlist_revision = completion.ticket.serial;
                }
                if boundary_changed || roster_changed {
                    gate.pending[Slot::Account as usize] = None;
                    gate.pending[Slot::Settings as usize] = None;
                    gate.pending[Slot::Match as usize] = None;
                    gate.history = None;
                    gate.reports = None;
                    gate.archive = None;
                    gate.revision = completion.ticket.serial;
                }
                #[cfg(feature = "product-read-ui")]
                { gate.recent_search_revision = completion.ticket.serial; }
                let view = Snapshot {
                    #[cfg(feature = "dev-vault")]
                    dev_status: model.dev_status,
                    #[cfg(feature = "dev-vault")]
                    dev_busy: model.dev_busy,
                    #[cfg(feature="dev-vault")]
                    desktop: model.desktop.clone(),
                    vault: model.vault,
                    pin_mode: model.pin_mode,
                    privacy_active: gate.host_private || model.streamer,
                    reduce_motion: model.reduce_motion,
                    owned_account_count: model.accounts.len(),
                    active_account: model.active,
                    receipt: SnapshotReceipt {
                        owner: Arc::downgrade(&self.0),
                        revision: gate.revision,
                    },
                };
                gate.model = Some(model);
                Observation::Snapshot(view)
            }
            Acquired::Locked(status) => Observation::LockedSession(status),
            #[cfg(feature = "daily")]
            Acquired::LockPreview(status, preview) => {
                if gate.lock_preview_permit && !gate.host_private
                    && gate.model.as_ref().is_some_and(|m| !m.streamer && m.vault == Vault::Locked)
                {
                    Observation::LockPreview(status, preview)
                } else {
                    Observation::LockedSession(status)
                }
            }
            Acquired::Search(rows) => Observation::Search(rows),
            Acquired::ReduceMotion(replied) => {
                let valid = !gate.host_private
                    && gate.model.as_ref().is_some_and(|current| {
                        current.vault == Vault::Unlocked
                            && !current.streamer
                            && current.accounts == replied.accounts
                            && current.active == replied.active
                    });
                if !valid {
                    gate.revoke();
                    return Some(Err(BridgeError::InvalidResponse));
                }
                // Accept the one matching preference, never sibling fields.
                gate.model.as_mut()?.reduce_motion = replied.reduce_motion;
                Observation::ReduceMotion(replied.reduce_motion)
            }
            Acquired::Account(result) => {
                let Request::Account(account) = completion.ticket.request else {
                    return Some(Err(BridgeError::InvalidResponse));
                };
                let serial = completion.ticket.serial;
                gate.history = Some(HistoryLease {
                    #[cfg(feature="dev-vault")]
                    ranks:result.ranks,
                    #[cfg(feature="daily")]
                    metrics:result.metrics,
                    serial,
                    account,
                    recorded: result.recorded,
                    recorded_games: result.recorded_games,
                    activity_summaries: result.activity_summaries,
                    #[cfg(feature = "product-read-ui")]
                    activity_summary: result.summary,
                    archive_mode: result.archive_mode,
                });
                Observation::AccountActivity {
                    summary: result.summary,
                    history: HistoryReceipt {
                        owner: Arc::downgrade(&self.0),
                        serial,
                    },
                }
            }
            Acquired::Match(results) => {
                let history_serial = gate.history.as_ref()?.serial;
                let serial = completion.ticket.serial;
                if let Some(view) = &mut gate.archive
                    && view.owns(serial)
                {
                    view.accept(results);
                    Observation::ArchiveProgress
                } else {
                    gate.reports = Some(ReportLease::new(serial, history_serial, results));
                    Observation::RecordedMatches(ReportReceipt::new(&self.0, serial))
                }
            }
        };
        Some(Ok(observation))
    }

    fn matches(&self, gate: &Gate, ticket: &Ticket) -> bool {
        !gate.shutdown
            && Weak::ptr_eq(&ticket.owner, &Arc::downgrade(&self.0))
            && gate.pending[ticket.request.slot() as usize] == Some(ticket.serial)
    }
}

/// Must run off the UI thread. Scope is typed above; no raw request method.
pub struct ProductWorker {
    client: BridgeClient<JsonBridgeCodec>,
    gate: ProductGate,
}
impl ProductWorker {
    #[cfg(any(
        test,
        all(
            windows,
            any(feature = "product-bridge", feature = "qa-product-reader", any(feature = "qa-dev-reader", feature = "dev-vault"))
        )
    ))]
    fn new(client: BridgeClient<JsonBridgeCodec>, host: &ProductGate) -> Self {
        Self {
            client,
            gate: ProductGate(host.0.clone()),
        }
    }

    #[cfg(any(
        feature = "product-read-ui",
        all(windows, feature = "qa-product-reader")
    ))]
    pub(crate) fn reader_gate(&self) -> ProductGate {
        ProductGate(self.gate.0.clone())
    }

    #[cfg(any(
        feature = "product-read-ui",
        all(windows, feature = "qa-product-reader")
    ))]
    pub(crate) fn run_locked_only(&self, ticket: Ticket) -> Completion {
        if !matches!(&ticket.request, Request::State | Request::Locked) {
            return Completion {
                ticket,
                result: Err(BridgeError::Remote(RemoteError::PermissionDenied)),
            };
        }
        let mut completion = self.run(ticket);
        if matches!(&completion.result, Ok(Acquired::State(model, _))
            if model.vault != Vault::Locked || model.pin_mode != PinMode::Unlock)
        {
            // Never install even a structurally valid unlocked roster when
            // operating under the narrower boot capability.
            completion.result = Err(BridgeError::InvalidResponse);
        }
        completion
    }

    #[cfg(all(windows, feature = "qa-demo-archive-reader"))]
    pub(crate) fn run_demo_archive_only(&self, ticket: Ticket) -> Completion {
        let allowed = match &ticket.request {
            #[cfg(feature = "daily")]
            Request::LockedAction(..) => false,
            #[cfg(feature = "dev-vault")]
            Request::Dev(..) => false,
            Request::State | Request::Account(_) => true,
            Request::Match(_, selection) => selection.is_single(),
            Request::Locked | Request::Lock | Request::Unlock(_) | Request::ReduceMotion(_) | Request::Search(_) => {
                false
            }
        };
        if !allowed {
            return Completion {
                ticket,
                result: Err(BridgeError::Remote(RemoteError::PermissionDenied)),
            };
        }
        self.run(ticket)
    }

    pub fn run(&self, ticket: Ticket) -> Completion {
        if matches!(ticket.request, Request::Unlock(_)) {
            return self.run_unlock(ticket);
        }
        if matches!(ticket.request, Request::Search(_)) {
            return self.run_search(ticket);
        }
        let Some((command, payload, timeout)) = ticket.request.wire() else {
            return Completion {
                ticket,
                result: Err(BridgeError::InvalidRequest),
            };
        };
        // Only small typed payloads are encoded here. Admission is atomic
        // against revoke; the gate mutex is never held while waiting on I/O.
        let admitted = lock(&self.gate.0).and_then(|gate| {
            if !self.gate.matches(&gate, &ticket) {
                return Err(BridgeError::Closed);
            }
            self.client.enqueue(command, &payload, timeout)
        });
        let result =
            admitted
                .and_then(|call| call.wait())
                .and_then(|value| match &ticket.request {
                    #[cfg(feature = "dev-vault")]
                    Request::Dev(..) => project_state(&value).map(|model| Acquired::State(model, None)),
                    Request::State => {
                        project_state(&value).map(|model| Acquired::State(model, None))
                    }
                    Request::Unlock(_) | Request::Search(_) => Err(BridgeError::InvalidRequest),
                    Request::Lock => {
                        project_vault_lock(&value).map(|model| Acquired::State(model, None))
                    }
                    Request::ReduceMotion(setting) => {
                        setting.project_ack(&value)?;
                        project_state(&value).map(Acquired::ReduceMotion)
                    }
                    #[cfg(feature = "daily")]
                    Request::Locked | Request::LockedAction(..) => locked_actions::project(&value),
                    #[cfg(not(feature = "daily"))]
                    Request::Locked => LockedStatus::project(&value).map(Acquired::Locked),
                    Request::Account(_) => project_activity(&value).map(Acquired::Account),
                    Request::Match(_, selection) => selection
                        .project(&value)
                        .map(Acquired::Match)
                        .map_err(|_| BridgeError::InvalidResponse),
                });
        Completion { ticket, result }
    }

    fn revoke_on_close(&self) {
        if let Ok(mut gate) = lock(&self.gate.0) {
            gate.shutdown = true;
            gate.revoke();
        }
    }

    pub fn shutdown(&self) {
        self.revoke_on_close();
        self.client.shutdown();
    }
}
impl Drop for ProductWorker {
    fn drop(&mut self) {
        self.revoke_on_close();
        self.client.shutdown_orderly();
    }
}

#[cfg(test)]
#[path = "product_account_preference_edit.rs"]
mod account_preference_edit;
#[cfg(test)]
#[path = "product_bridge_tests.rs"]
mod tests;
