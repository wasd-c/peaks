//! Read controller and explicit vault lock for the native host. It cannot start a
//! transport or choose a fixture. The embedding host supplies a runner and
//! delivers completions off the UI thread after taking a sealed job.
use crate::{
    bridge_client::{BridgeError, RemoteError},
    bridge_pin_frame::PinDigits,
    locked_session::LockedStatus,
    product_bridge::{
        ArchiveStatus, ArchiveSummary, HistoryFilter, MatchSlot, Observation, PinMode, ProductGate, Snapshot,
        SearchHit, Ticket, Vault, WatchlistReceipt,
    },
    product_reduce_motion::{ReduceMotionPreference, SetReduceMotion},
};
#[path = "product_reader_dispatch.rs"]
mod dispatch;
#[cfg(any(
    feature = "product-read-ui",
    all(windows, feature = "qa-product-reader")
))]
pub(crate) use dispatch::bind_locked;
#[cfg(all(windows, feature = "product-installed-host"))]
pub(crate) fn locked_transport(worker: crate::product_bridge::ProductWorker) -> impl ReadTransport {
    dispatch::LockedTransport(worker)
}
use dispatch::{Mailbox, Read};
pub use dispatch::{ReadDone, ReadJob, ReadTransport};

#[path = "product_reader_history.rs"]
mod history;
use history::HistoryCursor;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Disconnected,
    Connecting,
    Locking,
    LockUnconfirmed,
    Unlocking,
    UnlockUnconfirmed,
    Locked(PinMode),
    Private,
    Accounts,
    Settings,
    #[cfg(feature = "daily")]
    Optimization,
    Live,
    Watchlist,
    FollowedPlayer,
    Search,
    History,
    Report,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent {
    Refresh,
    LockedStatus,
    LockVault,
    CancelUnlock,
    OpenSettings,
    #[cfg(feature = "daily")]
    OpenOptimization,
    OpenLive,
    OpenWatchlist,
    OpenFollowedPlayer(usize),
    SelectFollowedPlayer { visit: u64, from: usize, target: usize },
    OpenSearch,
    SetReduceMotion(bool),
    OpenAccount(usize),
    FilterHistory(HistoryFilter),
    Previous,
    Next,
    OpenReport(usize),
    Back,
}

pub struct Reader {
    gate: ProductGate,
    locked_only: bool,
    #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
    dev_read_only: bool,
    page: Page,
    jobs: Mailbox,
    snapshot: Option<Snapshot>,
    locked: Option<LockedStatus>,
    #[cfg(feature = "daily")]
    pub(crate) lock_preview: Option<Box<crate::product_bridge::LockPreview>>,
    history: HistoryCursor,
    watchlist: Option<WatchlistReceipt>,
    watchlist_visit: u64,
    followed_player: Option<usize>,
    search: SearchState,
    search_revision: u64,
    reduce_motion: ReduceMotionPreference,
    motion_unconfirmed: bool,
    unlock_rejected: bool,
}

#[derive(Default)]
pub(crate) enum SearchState {
    #[default]
    ReadyToEnter,
    Pending,
    Invalid,
    Error,
    Results {
        revision: u64,
        rows: Vec<SearchHit>,
        selected: Option<usize>,
    },
}

impl Reader {
    pub fn new(gate: ProductGate) -> Self {
        Self::with_policy(gate, false)
    }

    pub fn locked_only(gate: ProductGate) -> Self {
        Self::with_policy(gate, true)
    }

    fn with_policy(gate: ProductGate, locked_only: bool) -> Self {
        Self {
            gate,
            locked_only,
            #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
            dev_read_only: false,
            page: Page::Disconnected,
            jobs: Mailbox::default(),
            snapshot: None,
            locked: None,
            #[cfg(feature = "daily")]
            lock_preview: None,
            history: HistoryCursor::default(),
            watchlist: None,
            watchlist_visit: 0,
            followed_player: None,
            search: SearchState::default(),
            search_revision: 0,
            reduce_motion: ReduceMotionPreference::Missing,
            motion_unconfirmed: false,
            unlock_rejected: false,
        }
    }

    #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
    pub(crate) fn dev_read_only(gate: ProductGate) -> Self {
        let mut reader = Self::new(gate);
        reader.dev_read_only = true;
        reader
    }

    #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
    pub(crate) fn is_dev_read_only(&self) -> bool {
        self.dev_read_only
    }

    #[cfg(feature = "dev-vault")]
    pub(crate) fn dev_status(&self) -> &'static str {
        self.snapshot.as_ref().map_or("", |s| s.dev_status)
    }

    #[cfg(feature = "dev-vault")]
    pub(crate) fn dev_account(&self,index:Option<usize>) -> Option<(usize,crate::product_account_card::AccountCard,bool)> {
        let snapshot=self.snapshot.as_ref()?;
        self.gate.with_account_cards(&snapshot.receipt,|cards,_,active|{
            let i=index.or(active)?;
            Some((i,cards.get(i)?.clone()?,active==Some(i)))
        })?
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn dev_game(&self) -> Option<crate::product_game_launch::LaunchGame> {
        self.gate.game_preferences(&self.snapshot.as_ref()?.receipt)?.favorite
    }

    #[cfg(feature = "daily")]
    pub(crate) fn command_accounts(&self, alias: impl Fn(usize) -> String) -> Vec<(usize, String)> {
        if !self.dev_read_only || !self.workspace_nav_available(Intent::Back) {
            return Vec::new();
        }
        let Some(snapshot) = &self.snapshot else { return Vec::new(); };
        let private = self.aliases();
        self.gate.with_account_cards(&snapshot.receipt, |cards, _, _| {
            cards.iter().enumerate().filter_map(|(i, card)| {
                let c = card.as_ref()?;
                let label = if private {
                    alias(i)
                } else {
                    match (&c.riot, &c.alias) {
                        (Some(id), Some(alias)) if id != alias => format!("{alias}  ({id})"),
                        (Some(id), _) | (_, Some(id)) => id.clone(),
                        _ => return None,
                    }
                };
                Some((i, label))
            }).collect()
        }).unwrap_or_default()
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn toolbar_mode(&self) -> Option<crate::product_game_preferences::LaunchMode> {
        self.gate.game_preferences(&self.snapshot.as_ref()?.receipt)?.mode
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn dev_ask(&self) -> bool {
        self.snapshot.as_ref().and_then(|s| self.gate.game_preferences(&s.receipt))
            .is_some_and(|p| p.mode==Some(crate::product_game_preferences::LaunchMode::Ask))
    }

    #[cfg(feature = "dev-vault")]
    pub(crate) fn desktop(&self)->Option<&crate::product_bridge::dev::Desktop>{
        Some(&self.snapshot.as_ref()?.desktop)
    }

    #[cfg(feature="daily")]
    pub(crate) fn has_live_board(&self)->bool{
        !self.live_expired() && self.snapshot.as_ref().and_then(|snap|self.gate.with_live(&snap.receipt,|board|
            matches!(board,crate::product_live_snapshot::LiveState::Ready(data) if !data.stale))).unwrap_or(false)
    }

    #[cfg(feature = "daily")]
    pub(crate) fn live_expired(&self) -> bool {
        self.is_dev_read_only() && self.desktop().and_then(|d| d.live_deadline)
            .is_some_and(|until| std::time::Instant::now() >= until)
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn aliases(&self)->bool{self.desktop().is_some_and(|d|d.aliases)}

    #[cfg(feature="dev-vault")]
    pub(crate) fn dev_busy(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| s.dev_busy)
    }

    #[cfg(feature = "dev-vault")]
    pub(crate) fn dev_action(&mut self, action: crate::product_bridge::dev::Action) -> bool {
        use crate::product_bridge::dev::Action;
        if self.dev_busy() && !matches!(action,Action::Cancel|Action::Poll) {return false;}
        let refresh = matches!(action, Action::RefreshAccount(_));
        if let Action::RefreshAccount(index) = &action
            && (self.page != Page::History || self.history.account() != Some(*index)) {
            return false;
        }
        let toolbar = matches!(action, Action::DefaultGame(_) | Action::Mode(_) | Action::LaunchActive(..))
            || refresh
            || (self.dev_busy() && matches!(action, Action::Cancel | Action::Poll));
        if self.loading() || !self.dev_read_only || !(self.on_optimization() || matches!(self.page, Page::Accounts | Page::Live | Page::Settings)
            || (toolbar && matches!(self.page, Page::Search | Page::Watchlist | Page::FollowedPlayer | Page::History | Page::Report))) {
            return false;
        }
        let Some(snapshot) = &self.snapshot else { return false };
        let Ok(ticket) = self.gate.dev_ticket(&snapshot.receipt, action) else { return false };
        if refresh { self.history.refreshing = true; }
        self.set_job(Read::Snapshot, ticket);
        true
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub(crate) fn on_optimization(&self) -> bool {
        #[cfg(feature = "daily")]
        { self.page == Page::Optimization }
        #[cfg(not(feature = "daily"))]
        { false }
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_account_cards<R>(
        &self,
        read: impl FnOnce(
            &[Option<crate::product_account_card::AccountCard>],
            &[crate::product_bridge::AccountReadiness],
            Option<usize>,
        ) -> R,
    ) -> Option<R> {
        if self.page != Page::Accounts {
            return None;
        }
        self.gate.with_account_cards(&self.snapshot.as_ref()?.receipt, read)
    }

    /// One already-accepted account card on its own History page. The
    /// read-only UI cannot use this to enumerate the roster from another
    /// route, resolve a wire identity, fetch a credential, or grant an action.
    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_focused_account_card<R>(
        &self,
        read: impl FnOnce(usize, Option<&crate::product_account_card::AccountCard>,
            Option<crate::product_bridge::AccountReadiness>, bool) -> R,
    ) -> Option<R> {
        if self.page != Page::History { return None; }
        let index = self.history.account()?;
        let receipt = &self.snapshot.as_ref()?.receipt;
        self.gate.with_account_cards(receipt, |cards, readiness, active| {
            let card = cards.get(index)?.as_ref();
            // Legacy rows without an explicit owned projection remain
            // anonymous; never attach readiness or active claims to them.
            let verified_state = card.and_then(|_| readiness.get(index).copied());
            Some(read(index, card, verified_state, card.is_some() && active == Some(index)))
        }).flatten()
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_live<R>(
        &self, read: impl FnOnce(&crate::product_live_snapshot::LiveState) -> R,
    ) -> Option<R> {
        if self.page != Page::Live { return None; }
        #[cfg(feature = "daily")]
        if self.live_expired() {
            return self.gate.with_live(&self.snapshot.as_ref()?.receipt, |_| {
                read(&crate::product_live_snapshot::LiveState::Empty)
            });
        }
        self.gate.with_live(&self.snapshot.as_ref()?.receipt, read)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn game_launch_progress(
        &self,
    ) -> Option<crate::product_game_launch::GameLaunchProgress> {
        if self.page != Page::Accounts && !cfg!(feature="dev-vault") {
            return None;
        }
        self.gate
            .game_launch_progress(&self.snapshot.as_ref()?.receipt)
    }

    pub(crate) fn can_unlock(&self) -> bool {
        !self.locked_only
            && matches!(self.page, Page::Locked(_))
            && !self.loading()
            && self
                .snapshot
                .as_ref()
                .is_some_and(|s| self.gate.permits_unlock(&s.receipt))
    }

    pub(crate) fn unlock_rejected(&self) -> bool {
        self.unlock_rejected
    }

    pub(crate) fn begin_unlock(&mut self, pin: PinDigits) -> bool {
        if !self.can_unlock() {
            return false;
        }
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let Ok(ticket) = self.gate.unlock_vault(&snapshot.receipt, pin) else {
            return false;
        };
        self.conceal(Page::Unlocking);
        self.set_job(Read::Unlock, ticket);
        true
    }

    pub fn can_lock(&self) -> bool {
        !self.locked_only
            && (self.on_optimization() || matches!(
                self.page,
                Page::Accounts | Page::Settings | Page::Watchlist | Page::FollowedPlayer | Page::Search
                    | Page::History | Page::Report | Page::Live
            ))
            && self
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.vault == Vault::Unlocked)
    }

    pub fn reduce_motion(&self) -> ReduceMotionPreference {
        self.reduce_motion
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn game_preferences(&self) -> Option<crate::product_game_preferences::GamePreferences> {
        if self.page != Page::Settings { return None; }
        self.gate.game_preferences(&self.snapshot.as_ref()?.receipt)
    }

    #[cfg(feature="daily")]
    pub(crate) fn vault_policy(&self) -> crate::product_settings_snapshot::SettingsSnapshot {
        self.snapshot.as_ref().and_then(|s| self.gate.settings_preferences(&s.receipt)).unwrap_or_default()
    }

    #[cfg(feature="product-read-ui")]
    pub(crate) fn settings_preferences(&self) -> Option<crate::product_settings_snapshot::SettingsSnapshot> {
        if self.page != Page::Settings {
            return None;
        }
        self.gate.settings_preferences(&self.snapshot.as_ref()?.receipt)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn settings_search_available(&self) -> bool {
        self.workspace_nav_available(Intent::OpenSearch)
    }

    /// Presentation-only eligibility for the shared authenticated navigation.
    /// The view still dispatches the existing Back and Open intents; this
    /// check does not mint a request or confer authority.
    #[cfg(feature = "product-read-ui")]
    pub(crate) fn workspace_nav_available(&self, intent: Intent) -> bool {
        if self.locked_only || !(self.on_optimization() || matches!(self.page,
            Page::Accounts | Page::History | Page::Report | Page::Settings |
            Page::Search | Page::Watchlist | Page::FollowedPlayer | Page::Live))
            || self.loading() {
            return false;
        }
        let Some(snapshot) = self.snapshot.as_ref() else { return false; };
        #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
        if self.dev_read_only && intent == Intent::OpenSearch && !cfg!(feature="dev-vault") { return false; }
        match intent {
            Intent::Back | Intent::OpenSettings => true,
            #[cfg(feature = "daily")]
            Intent::OpenOptimization => self.dev_read_only && !self.dev_busy(),
            Intent::OpenSearch => self.gate.permits_search(&snapshot.receipt),
            Intent::OpenWatchlist => self.gate.watchlist(&snapshot.receipt).is_some(),
            Intent::OpenLive => self.gate.with_live(&snapshot.receipt, |_| ()).is_some(),
            _ => false,
        }
    }

    pub fn motion_unconfirmed(&self) -> bool {
        self.motion_unconfirmed
    }

    pub fn loading(&self) -> bool {
        self.jobs.loading()
    }

    pub fn reader_roster(&self) -> Option<(usize, Option<usize>)> {
        (self.page == Page::Accounts)
            .then(|| {
                self.snapshot
                    .as_ref()
                    .map(|snap| (snap.owned_account_count, snap.active_account))
            })
            .flatten()
    }

    pub fn locked_status(&self) -> Option<LockedStatus> {
        self.locked.filter(|_| matches!(self.page, Page::Locked(_)))
    }

    #[cfg(feature = "daily")]
    pub(crate) fn locked_action(&mut self, action: crate::product_bridge::LockedAction) -> bool {
        if !self.dev_read_only || self.page != Page::Locked(PinMode::Unlock)
            || !self.can_unlock() || self.dev_status() == "current_pin" {
            return false;
        }
        let Some(preview) = self.lock_preview.as_ref() else { return false; };
        let Ok(ticket) = self.gate.locked_action(preview, action) else { return false; };
        self.set_job(Read::Locked, ticket);
        true
    }

    pub fn archive_status(&self) -> Option<ArchiveStatus> {
        self.history.status(&self.gate)
    }

    /// The selected data remains in the gate. Rendering copies only a visible
    /// row; clicks are translated back using the same authorized window.
    pub fn archive_row(&self, display_position: usize) -> Option<ArchiveSummary> {
        (self.page == Page::History)
            .then(|| self.history.row(&self.gate, display_position))
            .flatten()
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn history_activity_summary(&self) -> Option<crate::product_bridge::ActivitySummary> {
        if self.page != Page::History { return None; }
        self.history.activity_summary(&self.gate)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn history_activity_rows(&self) -> Option<Vec<ArchiveSummary>> {
        if self.page != Page::History { return None; }
        self.history.activity_rows(&self.gate)
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn rank_history(&self,game:crate::product_bridge::MatchGame)->Vec<(u64,crate::product_watchlist::Rank)>{
        if self.page!=Page::History{return vec![]}
        self.history.rank_history(&self.gate,game)
    }

    #[cfg(feature="daily")]
    pub(crate) fn loaded_history_prefix(&self)->usize{
        if self.page!=Page::History{return 0;}
        self.history.loaded_prefix()
    }

    #[cfg(feature="daily")]
    pub(crate) fn history_metrics(&self)->Option<crate::product_bridge::HistoryMetrics>{
        if self.page!=Page::History{return None;}
        self.history.history_metrics(&self.gate)
    }

    pub fn history_filter(&self) -> Option<HistoryFilter> {
        if self.page != Page::History {
            return None;
        }
        self.history.filter(&self.gate)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn history_selection_count(&self) -> Option<usize> {
        if self.page != Page::History { return None; }
        self.history.selection_count(&self.gate)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn history_omitted_unclassified(&self) -> usize {
        self.history_filter().map_or(0, |_| self.history.omitted_unclassified())
    }

    pub fn focused_account(&self) -> Option<usize> {
        self.history
            .account()
            .filter(|_| matches!(self.page, Page::History | Page::Report))
    }

    pub fn paging(&self) -> Option<(usize, usize)> {
        self.history.paging()
    }

    pub(crate) fn can_search(&self) -> bool {
        !self.locked_only && self.page == Page::Accounts
            && self.snapshot.as_ref().is_some_and(|s| self.gate.permits_search(&s.receipt))
    }

    pub(crate) fn search_unconfirmed(&self) -> bool {
        self.gate.search_unconfirmed()
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_recent_searches<R>(
        &self,
        read: impl FnOnce(crate::product_bridge::RecentSearchReceipt, Option<&[String]>) -> R,
    ) -> Option<R> {
        if self.page != Page::Search || self.locked_only { return None; }
        self.gate.with_recent_searches(&self.snapshot.as_ref()?.receipt, read)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn begin_recent_search(
        &mut self, receipt: &crate::product_bridge::RecentSearchReceipt, index: usize,
    ) -> Option<String> {
        if self.page != Page::Search || self.loading() || self.locked_only { return None; }
        let result = self.gate.search_recent(&self.snapshot.as_ref()?.receipt, receipt, index);
        // A stale row or unavailable history must not send anything or
        // replace the user's draft. A fresh input submission remains explicit.
        let (ticket, text) = result.ok()?;
        self.search = SearchState::Pending;
        self.set_job(Read::Search, ticket);
        Some(text)
    }

    pub(crate) fn search_state(&self) -> &SearchState {
        &self.search
    }

    // Keep local profile navigation inside the same search receipt. An old
    // click cannot be retargeted to a newer result list.
    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_search_results<R>(
        &self,
        render: impl FnOnce(u64, &[SearchHit], Option<usize>) -> R,
    ) -> Option<R> {
        if self.page != Page::Search || self.locked_only || self.loading()
            || !self.snapshot.as_ref().is_some_and(|s| self.gate.permits_search(&s.receipt))
        {
            return None;
        }
        let SearchState::Results { revision, rows, selected } = &self.search else {
            return None;
        };
        Some(render(*revision, rows, *selected))
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn open_search_result(&mut self, revision: u64, index: usize) -> bool {
        if !self.with_search_results(|current, rows, selected| {
            current == revision && selected.is_none() && index < rows.len()
        }).unwrap_or(false) {
            return false;
        }
        let SearchState::Results { selected, .. } = &mut self.search else { return false; };
        *selected = Some(index);
        true
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn close_search_result(&mut self, revision: u64, index: usize) -> bool {
        if !self.with_search_results(|current, rows, selected| {
            current == revision && index < rows.len() && selected == Some(index)
        }).unwrap_or(false) {
            return false;
        }
        let SearchState::Results { selected, .. } = &mut self.search else { return false; };
        *selected = None;
        true
    }

    pub(crate) fn begin_search(&mut self, text: &str) -> bool {
        if self.page != Page::Search || self.loading() {
            return false;
        }
        let Some(snapshot) = &self.snapshot else { return false; };
        match self.gate.search(&snapshot.receipt, text) {
            Ok(ticket) => {
                self.search = SearchState::Pending;
                self.set_job(Read::Search, ticket);
            }
            Err(BridgeError::InvalidRequest) => self.search = SearchState::Invalid,
            Err(_) => self.disconnected(),
        }
        true
    }

    pub(crate) fn edit_search(&mut self) {
        if self.page == Page::Search && !self.loading() {
            self.search = SearchState::ReadyToEnter;
        }
    }

    /// Visit-local index guard for callbacks from a previous list or detail.
    #[cfg(feature = "product-read-ui")]
    pub(crate) fn followed_visit(&self) -> u64 { self.watchlist_visit }

    pub(crate) fn followed_index(&self) -> Option<usize> {
        self.followed_player.filter(|_| self.page == Page::FollowedPlayer)
    }

    pub(crate) fn with_watchlist<R>(
        &self,
        read: impl FnOnce(Option<&[crate::product_watchlist::FollowedPlayer]>) -> R,
    ) -> Option<R> {
        if !matches!(self.page, Page::Watchlist | Page::FollowedPlayer) {
            return None;
        }
        self.gate.with_watchlist(&self.snapshot.as_ref()?.receipt, self.watchlist.as_ref()?, read)
    }

    #[cfg(feature="dev-vault")]
    pub(crate) fn open_profile_report(&mut self,revision:u64,player:usize,index:usize)->bool{
        if !self.dev_read_only || self.aliases(){return false;}
        let Some(detail)=self.with_search_results(|current,rows,selected|{
            if current!=revision || selected!=Some(player){return None;}
            rows.get(player)?.0.recent.get(index).cloned()
        }).flatten() else{return false;};
        let Some(snapshot)=&mut self.snapshot else{return false;};
        snapshot.desktop.review=Some(MatchSlot::Found(detail));
        snapshot.desktop.report_origin=Some(Page::Search);
        self.page=Page::Report;
        true
    }

    // An unsolicited end-of-game recap is an overlay on the current page.
    // Only the explicit Full report action changes the navigation stack.
    pub(crate) fn automatic_recap(&self) -> bool {
        #[cfg(feature = "daily")]
        {
            self.dev_read_only
                && matches!(self.page, Page::Accounts | Page::Live | Page::Settings | Page::History)
                && self.desktop().is_some_and(|d| d.review.is_some() && d.report_origin.is_none())
        }
        #[cfg(not(feature = "daily"))]
        { false }
    }

    #[cfg(feature = "daily")]
    pub(crate) fn finish_automatic_recap(&mut self, open_report: bool) {
        if !self.automatic_recap() { return; }
        if let Some(snapshot) = &mut self.snapshot {
            if open_report {
                snapshot.desktop.report_origin = Some(self.page);
                self.page = Page::Report;
            } else {
                snapshot.desktop.review = None;
            }
        }
    }

    pub fn report_slot(&self) -> Option<MatchSlot> {
        #[cfg(feature="dev-vault")]
        if self.page==Page::Report && self.desktop().is_some_and(|d|d.review.is_some()){return self.with_report_slot(Clone::clone);}
        (self.page == Page::Report)
            .then(|| self.history.report(&self.gate))
            .flatten()
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_report_slot<R>(&self, read: impl FnOnce(&MatchSlot) -> R) -> Option<R> {
        if self.page != Page::Report && !self.automatic_recap() {
            return None;
        }
        #[cfg(feature="dev-vault")]
        if let Some(slot)=self.desktop()?.review.as_ref(){
            self.gate.settings_preferences(&self.snapshot.as_ref()?.receipt)?;
            return Some(read(slot));
        }
        self.history.with_report(&self.gate, read)
    }

    pub fn take_job(&mut self) -> Option<ReadJob> {
        self.jobs.take()
    }

    fn set_job(&mut self, read: Read, ticket: Ticket) {
        self.jobs.stage(read, ticket);
    }

    fn clear_request(&mut self) {
        self.jobs.clear();
    }

    fn clear_account(&mut self) {
        self.history = HistoryCursor::default();
    }

    fn conceal(&mut self, page: Page) {
        self.clear_request();
        self.clear_account();
        self.watchlist = None;
        self.followed_player = None;
        self.search = SearchState::ReadyToEnter;
        self.snapshot = None;
        self.locked = None;
        #[cfg(feature = "daily")]
        { self.lock_preview = None; }
        self.unlock_rejected = false;
        self.page = page;
    }

    fn disconnected(&mut self) {
        self.gate.invalidate();
        let page = if self.gate.lock_unconfirmed() {
            Page::LockUnconfirmed
        } else if self.gate.unlock_unconfirmed() {
            Page::UnlockUnconfirmed
        } else {
            Page::Disconnected
        };
        self.conceal(page);
    }

    pub fn set_private(&mut self, private: bool) {
        self.gate.set_private(private);
        self.gate.invalidate();
        self.conceal(if private {
            Page::Private
        } else if self.gate.lock_unconfirmed() {
            Page::LockUnconfirmed
        } else if self.gate.unlock_unconfirmed() {
            Page::UnlockUnconfirmed
        } else {
            Page::Disconnected
        });
    }

    /// Called by the host before replacing/locking the active session.
    pub fn revoke(&mut self) {
        self.disconnected();
    }

    pub fn act(&mut self, intent: Intent) -> bool {
        #[cfg(feature = "dev-vault")]
        if self.aliases() && matches!(intent,Intent::OpenSearch|Intent::OpenWatchlist){return false;}
        #[cfg(feature = "dev-vault")]
        if self.dev_busy() && matches!(intent,Intent::SetReduceMotion(_)|Intent::OpenSearch) {return false;}
        #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
        if self.dev_read_only && (matches!(intent, Intent::SetReduceMotion(_)) || (matches!(intent, Intent::OpenSearch | Intent::LockedStatus) && !cfg!(feature="dev-vault"))) {
            return false;
        }
        if self.locked_only && !matches!(intent, Intent::Refresh | Intent::LockedStatus) {
            return false;
        }
        if intent == Intent::CancelUnlock && self.page == Page::Unlocking {
            self.disconnected();
            return true;
        }
        if intent == Intent::Back {
            return self.back();
        }
        if intent == Intent::LockVault && self.can_lock() {
            let Some(snapshot) = &self.snapshot else {
                return false;
            };
            match self.gate.lock_vault(&snapshot.receipt) {
                Ok(ticket) => {
                    // Conceal before any reply, even for an active report read.
                    self.conceal(Page::Locking);
                    self.set_job(Read::Lock, ticket);
                }
                Err(_) => self.disconnected(),
            }
            return true;
        }
        if self.loading() {
            return false;
        }
        match intent {
            Intent::Refresh
                if !self.gate.search_unconfirmed() && !matches!(
                    self.page,
                    Page::Private
                        | Page::Locking
                        | Page::LockUnconfirmed
                        | Page::Unlocking
                        | Page::UnlockUnconfirmed
                ) =>
            {
                self.motion_unconfirmed = false;
                self.disconnected();
                match self.gate.snapshot() {
                    Ok(ticket) => {
                        self.page = Page::Connecting;
                        self.set_job(Read::Snapshot, ticket);
                    }
                    Err(_) => self.disconnected(),
                }
                true
            }
            Intent::LockedStatus if self.page == Page::Locked(PinMode::Unlock) => {
                match self.gate.locked_session() {
                    Ok(ticket) => self.set_job(Read::Locked, ticket),
                    Err(_) => self.disconnected(),
                }
                true
            }
            #[cfg(feature = "daily")]
            Intent::OpenOptimization if self.page == Page::Accounts => {
                if !self.dev_action(crate::product_bridge::dev::Action::ReadOptimization) {
                    return false;
                }
                self.page = Page::Optimization;
                true
            }
            Intent::OpenSettings if self.page == Page::Accounts => {
                self.page = Page::Settings;
                true
            }
            #[cfg(feature = "product-read-ui")]
            Intent::OpenLive if self.page == Page::Accounts => {
                let snapshot = self.snapshot.as_ref().and_then(|s| self.gate.with_live(&s.receipt, |_| ()));
                if snapshot.is_none() { return false; }
                self.page = Page::Live;
                true
            }
            Intent::OpenWatchlist if self.page == Page::Accounts => {
                let Some(receipt) = self.snapshot.as_ref()
                    .and_then(|snapshot| self.gate.watchlist(&snapshot.receipt)) else {
                    return false;
                };
                self.watchlist_visit = self.watchlist_visit.wrapping_add(1);
                self.watchlist = Some(receipt);
                self.page = Page::Watchlist;
                true
            }
            Intent::OpenSearch if self.can_search() => {
                self.search = SearchState::ReadyToEnter;
                self.page = Page::Search;
                true
            }
            Intent::OpenFollowedPlayer(index) if self.page == Page::Watchlist => {
                if self.with_watchlist(|rows| rows.is_some_and(|rows| index < rows.len())) != Some(true) {
                    return false;
                }
                self.followed_player = Some(index);
                self.page = Page::FollowedPlayer;
                true
            }
            // Entirely local selection. The original opened list receipt and
            // source index must still be valid. This intent creates no job.
            Intent::SelectFollowedPlayer { visit, from, target }
                if self.page == Page::FollowedPlayer
                    && self.watchlist_visit == visit
                    && self.followed_player == Some(from)
                    && from != target =>
            {
                if self.with_watchlist(|rows| rows.is_some_and(|rows| from < rows.len() && target < rows.len()))
                    != Some(true)
                {
                    return false;
                }
                self.followed_player = Some(target);
                true
            }
            Intent::SetReduceMotion(on) if self.page == Page::Settings => {
                let Some(snapshot) = &self.snapshot else {
                    return false;
                };
                match self
                    .gate
                    .set_reduce_motion(&snapshot.receipt, SetReduceMotion::new(on))
                {
                    Ok(ticket) => {
                        self.set_job(Read::ReduceMotion, ticket);
                        true
                    }
                    Err(_) => false,
                }
            }
            Intent::OpenAccount(index) if self.page == Page::Accounts => {
                let Some(snapshot) = &self.snapshot else {
                    return false;
                };
                if index >= snapshot.owned_account_count {
                    return false;
                }
                match self.gate.account_activity(&snapshot.receipt, index) {
                    Ok(ticket) => {
                        self.history.select_account(index);
                        #[cfg(feature="daily")]
                        if self.dev_read_only{self.history.continuous();}
                        self.page = Page::History;
                        self.set_job(Read::History, ticket);
                    }
                    Err(_) => self.disconnected(),
                }
                true
            }
            Intent::FilterHistory(filter) if self.page == Page::History => {
                let Some(current) = self.history_filter() else { return false; };
                if current == filter { return false; }
                let step = self.history.select_filter(&self.gate, filter);
                if self.continue_archive(step).is_err() {
                    self.disconnected();
                }
                true
            }
            Intent::Previous | Intent::Next if self.page == Page::History => {
                let offset = self.history.neighbouring_offset(intent == Intent::Previous);
                let Some(offset) = offset else { return false };
                let step = self.history.start_window(&self.gate, offset);
                if self.continue_archive(step).is_err() {
                    self.disconnected();
                }
                true
            }
            Intent::OpenReport(row) if self.page == Page::History => {
                match self.history.begin_report(&self.gate, row) {
                    None => return false,
                    Some(Ok(ticket)) => {
                        self.page = Page::Report;
                        self.set_job(Read::Report, ticket);
                    }
                    Some(Err(_)) => self.disconnected(),
                }
                true
            }
            _ => false,
        }
    }

    fn back(&mut self) -> bool {
        match self.page {
            page if (self.on_optimization() || matches!(page, Page::Settings | Page::Live)) && !self.loading() => {
                self.page = Page::Accounts;
                true
            }
            Page::Watchlist => {
                self.watchlist = None;
                self.page = Page::Accounts;
                true
            }
            Page::FollowedPlayer => {
                self.followed_player = None;
                self.page = Page::Watchlist;
                true
            }
            Page::Search => {
                self.clear_request();
                self.search = SearchState::ReadyToEnter;
                if self.gate.leave_search() {
                    self.page = Page::Accounts;
                } else {
                    self.disconnected();
                }
                true
            }
            Page::Report => {
                #[cfg(feature="dev-vault")]
                if let Some(s)=self.snapshot.as_mut() && s.desktop.review.take().is_some(){
                    self.page=s.desktop.report_origin.take().unwrap_or(Page::Accounts);
                    return true;
                }
                self.gate.close_report_view();
                self.clear_request();
                self.history.forget_report();
                self.page = Page::History;
                true
            }
            Page::History => {
                self.gate.close_account_view();
                self.clear_request();
                self.clear_account();
                self.page = Page::Accounts;
                true
            }
            _ => false,
        }
    }

    fn continue_archive(
        &mut self,
        step: Result<Option<Ticket>, BridgeError>,
    ) -> Result<(), BridgeError> {
        if let Some(ticket) = step? {
            self.set_job(Read::Archive, ticket);
        }
        Ok(())
    }

    pub fn complete(&mut self, done: ReadDone) -> bool {
        let Some((read, completion)) = self.jobs.accept(done) else {
            return false;
        };
        let reply = self.gate.complete(completion);
        let setting_write = matches!(read, Read::ReduceMotion);
        let outcome = match (read, reply) {
            (Read::Snapshot | Read::Lock | Read::Unlock, Some(Ok(Observation::Snapshot(snap)))) => {
                #[cfg(feature="dev-vault")]
                let keep_route = self.dev_read_only && matches!(read, Read::Snapshot)
                    && self.snapshot.as_ref().is_some_and(|old| self.gate.game_preferences(&old.receipt).is_some())
                    && match self.page {
                        Page::History | Page::Search | Page::Report => true,
                        Page::Watchlist | Page::FollowedPlayer => self.with_watchlist(|_| true).is_some(),
                        _ => false,
                    };
                if self.locked_only
                    && (snap.vault != Vault::Locked || snap.pin_mode != PinMode::Unlock)
                {
                    self.disconnected();
                    return true;
                }
                self.unlock_rejected = matches!(read, Read::Unlock) && snap.vault == Vault::Locked
                    && snap.pin_mode != PinMode::Confirm;
                #[cfg(feature="daily")]
                if snap.dev_status == "current_pin" { self.unlock_rejected = false; }
                self.reduce_motion = snap.reduce_motion;
                self.page = match (snap.privacy_active, snap.vault) {
                    (true, _) => Page::Private,
                    (false, Vault::Locked) => Page::Locked(snap.pin_mode),
                    #[cfg(feature = "dev-vault")]
                    (false, Vault::Unlocked) if self.dev_read_only && snap.desktop.review.is_some() =>
                        match self.page {
                            Page::Live | Page::Settings => self.page,
                            Page::History if keep_route => Page::History,
                            _ => Page::Accounts,
                        },
                    #[cfg(feature="dev-vault")]
                    (false, Vault::Unlocked) if keep_route || self.on_optimization() || matches!(self.page,Page::Live|Page::Settings) => self.page,
                    (false, Vault::Unlocked) => Page::Accounts,
                };
                if self.page != Page::Private {
                    #[cfg(feature = "dev-vault")]
                    let snap = {
                        let mut next = snap;
                        if keep_route && self.page == Page::Report
                            && let Some(previous) = self.snapshot.as_mut()
                            && previous.desktop.report_origin.is_some() {
                            next.desktop.review = previous.desktop.review.take();
                            next.desktop.report_origin = previous.desktop.report_origin.take();
                        }
                        next
                    };
                    self.snapshot = Some(snap);
                }
                #[cfg(feature = "dev-vault")]
                if self.history.refreshing && !self.dev_busy() {
                    self.history.refreshing = false;
                    if keep_route && self.page == Page::History && self.dev_status() == "updated"
                        && let Some(index) = self.history.account()
                        && let Some(snapshot) = self.snapshot.as_ref()
                        && let Ok(ticket) = self.gate.account_activity(&snapshot.receipt, index) {
                        self.set_job(Read::History, ticket);
                    }
                }
                Ok(())
            }
            (Read::ReduceMotion, Some(Ok(Observation::ReduceMotion(pref)))) => {
                self.reduce_motion = pref;
                Ok(())
            }
            (Read::Locked, Some(Ok(Observation::LockedSession(status)))) => {
                self.locked = Some(status);
                #[cfg(feature = "daily")]
                { self.lock_preview = None; }
                Ok(())
            }
            #[cfg(feature = "daily")]
            (Read::Locked, Some(Ok(Observation::LockPreview(status, preview))))
                if self.dev_read_only && self.page == Page::Locked(PinMode::Unlock) => {
                self.locked = Some(status);
                self.lock_preview = Some(preview);
                Ok(())
            }
            (Read::Search, Some(Ok(Observation::Search(rows)))) if self.page == Page::Search => {
                self.search = match self.search_revision.checked_add(1) {
                    Some(revision) => {
                        self.search_revision = revision;
                        SearchState::Results { revision, rows, selected: None }
                    }
                    None => SearchState::Error,
                };
                Ok(())
            }
            (Read::Search, Some(Err(BridgeError::Remote(
                RemoteError::Cancelled | RemoteError::Busy | RemoteError::InvalidInput
                    | RemoteError::NotSupported | RemoteError::Other,
            )))) if self.page == Page::Search => {
                self.search = SearchState::Error;
                Ok(())
            }
            (Read::History, Some(Ok(Observation::AccountActivity { history, .. }))) => {
                let step = self.history.install(&self.gate, history);
                self.continue_archive(step)
            }
            (Read::Archive, Some(Ok(Observation::ArchiveProgress))) => {
                let step = self.history.next_page(&self.gate);
                self.continue_archive(step)
            }
            (Read::Report, Some(Ok(Observation::RecordedMatches(report)))) => {
                self.history.install_report(report);
                Ok(())
            }
            _ => Err(BridgeError::Unavailable),
        };
        if outcome.is_err() {
            self.motion_unconfirmed = setting_write;
            self.disconnected();
        }
        true
    }
}
