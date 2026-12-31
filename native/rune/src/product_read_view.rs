//! Native read surface with one explicit vault lock action. The product and preview share presentation
//! primitives, not boot paths or data providers. A locked host can bind its
//! own dispatcher; without one, an embedding test/host must take each job.
use crate::{
    locked_product_host::LockedDispatcher,
    native_ui::{
        action, body, panel, subdued,
    },
    product_bridge::{HistoryFilter, MatchField, MatchScore, MatchSlot},
    product_game_launch_toast::{
        AUTO_HIDE, KEY as TOAST_KEY, LaunchToast, LaunchToastModel, LaunchToastScope, ToastChange,
        ToastLocale,
    },
    product_reader::{Intent, Page, ReadDone, ReadJob, Reader},
};
use rune::{Cx, El, Tx, col, row};

#[cfg(feature = "dev-vault")]
#[path = "dev_panel.rs"]
mod dev_panel;
#[cfg(feature = "daily")]
#[path = "daily_locked_view.rs"]
mod locked_controls;
#[cfg(feature = "dev-vault")]
#[path = "product_collections_view.rs"]
mod collections;
#[cfg(feature = "daily")]
#[path = "optimization.rs"]
mod optimization;
#[cfg(feature = "daily")]
#[path = "optimization_preview.rs"]
mod optimization_preview;
#[path = "product_account_cards_view.rs"]
mod account_cards_view;
#[path = "product_game_preferences_view.rs"]
mod games_settings_view;
#[path = "product_settings_view.rs"]
mod settings_view;
#[path = "product_workspace_view.rs"]
mod workspace_view;
#[path = "product_language_view.rs"]
mod language_view;
#[path = "product_live_view.rs"]
mod live_view;
#[path = "product_report_view.rs"]
mod report_view;
#[path = "product_recap_view.rs"]
mod recap_view;
#[path = "product_recap_landscape.rs"]
mod recap_landscape;
#[path = "product_share_view.rs"]
mod share_view;
#[cfg(all(windows,feature="product-poster-export"))]
#[path = "product_share_export.rs"]
mod share_export;
#[path = "product_history_view.rs"]
mod history_view;
#[path = "product_owned_profile_view.rs"]
mod owned_profile_view;
#[path = "product_appearance_view.rs"]
mod appearance_view;
#[path = "product_report_art.rs"]
mod report_art;
#[path = "product_search_view.rs"]
mod search_view;
#[path = "product_unlock_view.rs"]
mod unlock_view;
#[path = "product_locked_view.rs"]
mod locked_view;
#[path = "product_watchlist_view.rs"]
mod watchlist_view;

const ROOT: &str = "product-reader-root";
const BACK: &str = "product-back";
const HEADING: &str = "product-heading";
const SETTINGS: &str = "product-settings";
const SETTINGS_HEADING: &str = "product-settings-heading";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Locale {
    En,
    Fr,
    Ko,
}

impl Locale {
    pub(crate) fn text(self, labels: [&'static str; 3]) -> &'static str {
        labels[match self {
            Self::En => 0,
            Self::Fr => 1,
            Self::Ko => 2,
        }]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AccountLayout {
    #[default]
    Portraits,
    Cards,
    Carousel,
}

pub struct ReadSurface {
    #[cfg(feature="dev-vault")]
    tft_tip: Option<crate::daily_art::Tip>,
    reader: Reader,
    locale: Locale,
    settings_section: settings_view::Section,
    workspace_collapsed: bool,
    /// A view mode is non-sensitive; selection is always a separate receipt-local slot.
    account_layout: AccountLayout,
    release_notes_open: bool,
    account_appearance_open: bool,
    palette: workspace_view::Palette,
    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    layout_preference: Option<crate::product_ui_preferences::LayoutPreference>,
    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    language_preference: Option<crate::product_ui_preferences::LanguagePreference>,
    report_row: Option<usize>,
    report_fonts_loaded: bool,
    recap_open: bool,
    share_open: bool,
    share_preview: Option<rune::Pixels>,
    share_wait: Option<Option<f64>>,
    #[cfg(all(windows,feature="product-poster-export"))]
    share_export: share_export::Export,
    timeline_expanded: bool,
    launch_toast: LaunchToastModel,
    toast_scope: Option<LaunchToastScope>,
    toast_deadline: Option<(f64, LaunchToast)>,
    dispatcher: Option<LockedDispatcher>,
    transport_available: bool,
    startup_failed: bool,
    #[cfg(feature="daily")]
    idle_since: std::time::Instant,
    unlock_editor: unlock_view::Editor,
    search_editor: rune::TextEdit,
    watch_filter: rune::TextEdit,
    #[cfg(feature = "dev-vault")]
    dev: dev_panel::Panel,
    #[cfg(feature = "dev-vault")]
    collections: collections::State,
    #[cfg(feature = "daily")]
    optimization: optimization::Editor,
    #[cfg(feature = "daily")]
    optimization_preview: optimization_preview::Preview,
    account_filter: rune::TextEdit,
    account_carousel: Option<usize>,
    live_interaction: live_view::Interaction,
    portraits: account_cards_view::Portraits,
    report_art: report_art::ReportArt,
    watchlist_art: watchlist_view::WatchlistArt,
}

impl ReadSurface {
    #[cfg(feature="dev-vault")]
    pub(crate) fn show_unit(&mut self,tip:&crate::daily_art::Tip,show:bool){
        if show {self.tft_tip=Some(tip.clone());}
        else if self.tft_tip.as_ref().is_some_and(|t|t.key==tip.key){self.tft_tip=None;}
    }

    #[cfg(test)]
    pub(crate) fn account_art_counts(&self) -> (usize, usize, usize) {
        self.portraits.counts()
    }

    #[cfg(test)]
    pub(crate) fn report_art_ready_count(&self) -> usize {
        self.report_art.ready_count()
    }
    #[cfg(test)]
    pub(crate) fn watchlist_art_counts(&self) -> (usize, usize) {
        self.watchlist_art.counts()
    }
    pub fn new(reader: Reader, locale: Locale) -> Self {
        #[cfg(all(feature = "dev-vault", not(feature = "daily")))]
        let account_layout = if reader.is_dev_read_only() { AccountLayout::Cards } else { AccountLayout::Portraits };
        #[cfg(any(not(feature = "dev-vault"), feature = "daily"))]
        let account_layout = AccountLayout::default();
        Self {
            reader,
            locale,
            #[cfg(feature="dev-vault")]
            tft_tip: None,
            settings_section: settings_view::Section::default(),
            workspace_collapsed: false,
            account_layout,
            release_notes_open: false,
            account_appearance_open: false,
            palette: workspace_view::Palette::default(),
            #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
            layout_preference: None,
            #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
            language_preference: None,
            report_row: None,
            report_fonts_loaded: false,
            recap_open: false,
            share_open: false,
            share_preview: None,
            share_wait: None,
            #[cfg(all(windows,feature="product-poster-export"))]
            share_export: share_export::Export::default(),
            timeline_expanded: false,
            launch_toast: LaunchToastModel::default(),
            toast_scope: None,
            toast_deadline: None,
            dispatcher: None,
            transport_available: true,
            startup_failed: false,
            #[cfg(feature="daily")]
            idle_since: std::time::Instant::now(),
            unlock_editor: unlock_view::Editor::default(),
            search_editor: rune::TextEdit::new(""),
            watch_filter: rune::TextEdit::new(""),
            #[cfg(feature = "dev-vault")]
            dev: dev_panel::Panel::default(),
            #[cfg(feature = "dev-vault")]
            collections: Default::default(),
            #[cfg(feature = "daily")]
            optimization: Default::default(),
            #[cfg(feature = "daily")]
            optimization_preview: Default::default(),
            account_filter: rune::TextEdit::new(""),
            account_carousel: None,
            live_interaction: live_view::Interaction::default(),
            portraits: account_cards_view::Portraits::default(),
            report_art: report_art::ReportArt::default(),
            watchlist_art: watchlist_view::WatchlistArt::default(),
        }
    }

    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    pub(crate) fn attach_language_preference(
        &mut self,
        preference: crate::product_ui_preferences::LanguagePreference,
    ) {
        self.locale = preference.locale();
        self.language_preference = Some(preference);
    }

    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    pub(crate) fn attach_layout_preference(&mut self, preference:crate::product_ui_preferences::LayoutPreference) {
        let layout=preference.layout();
        self.workspace_collapsed=layout.sidebar_collapsed;
        self.account_layout=layout.accounts;
        #[cfg(not(feature = "dev-vault"))]
        if self.account_layout == AccountLayout::Cards {
            self.account_layout = AccountLayout::Portraits;
        }
        self.account_carousel=None;
        self.layout_preference=Some(preference);
    }

    fn save_layout(&mut self) {
        #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
        if let Some(preference)=self.layout_preference.as_mut() {
            preference.select(crate::product_ui_preferences::Layout {
                sidebar_collapsed:self.workspace_collapsed,
                accounts:self.account_layout,
            });
        }
    }

    fn toggle_sidebar(&mut self, tx:&mut Tx)->bool {
        if !self.transport_available || !workspace_view::mounted(self.reader.page()) || self.release_notes_open || self.recap_open {
            return false;
        }
        #[cfg(feature="dev-vault")]
        self.collections.cancel_inline();
        self.workspace_collapsed=!self.workspace_collapsed;
        self.save_layout();
        tx.instant();
        true
    }

    /// Only choose account display style; never save an account index or
    /// request a bridge command. The new receipt decides the first visible card.
    fn set_account_view(&mut self, layout: AccountLayout) {
        if self.reader.page()!=Page::Accounts || !self.transport_available || self.reader.loading() || self.account_layout==layout {return;}
        #[cfg(feature="dev-vault")]
        { self.dev.clear_grid_hover(); self.collections.cancel_inline(); }
        self.account_layout=layout;
        self.account_carousel=None;
        self.save_layout();
    }

    fn carousel(&self) -> bool {
        self.account_layout == AccountLayout::Carousel
    }

    #[cfg(all(windows, feature = "qa-product-reader-headless"))]
    pub(crate) fn locked_projection(&self) -> Option<crate::locked_session::LockedStatus> {
        self.reader.locked_status()
    }

    pub(crate) fn set_locked_dispatcher(&mut self, dispatcher: LockedDispatcher) {
        self.dispatcher = Some(dispatcher);
        #[cfg(all(windows, feature = "dev-vault"))]
        if self.reader.is_dev_read_only() && self.reader.act(Intent::Refresh) {
            self.dispatch_if_bound();
        }
    }

    /// The accepted quit hook first revokes this surface and then hands the
    /// dispatcher to Rune's bounded, off-thread cleanup. No new view action
    /// may enqueue work during cleanup.
    pub(crate) fn take_dispatcher_for_shutdown(&mut self) -> Option<LockedDispatcher> {
        let dispatcher = self.dispatcher.take();
        self.disable_reads();
        dispatcher
    }

    pub(crate) fn disable_reads(&mut self) {
        #[cfg(feature = "dev-vault")]
        {
            self.collections = Default::default();
            self.dev = Default::default();
        }
        #[cfg(feature = "daily")]
        { self.optimization = Default::default(); }
        self.palette.clear();
        self.account_appearance_open = false;
        self.recap_open = false;
        self.share_open = false;
        self.share_preview = None;
        self.share_wait = None;
        #[cfg(all(windows,feature="product-poster-export"))]
        self.share_export.clear();
        self.live_interaction.clear();
        self.release_notes_open = false;
        self.unlock_editor.clear();
        self.search_editor = rune::TextEdit::new("");
        self.watch_filter = rune::TextEdit::new("");
        self.account_filter = rune::TextEdit::new("");
        self.account_carousel = None;
        self.portraits.clear();
        self.report_art.clear();
        self.watchlist_art.clear();
        self.transport_available = false;
        self.reader.revoke();
        self.dispatcher = None;
        self.revoke_toast();
    }

    pub(crate) fn startup_failed(&mut self, tx: &mut Tx) -> bool {
        self.disable_reads();
        self.startup_failed = true;
        tx.focus_when_shown_in(ROOT, HEADING, tx.focus_visible());
        true
    }

    pub fn take_job(&mut self) -> Option<ReadJob> {
        if self.dispatcher.is_some() || !self.transport_available {
            return None;
        }
        self.reader.take_job()
    }

    fn dispatch_if_bound(&mut self) {
        if let Some(dispatcher) = &self.dispatcher
            && let Some(job) = self.reader.take_job()
            && !dispatcher.try_submit(job)
        {
            // No fallback or automatic retry when the real dispatcher is not
            // available. The tracked transport is permanently unavailable.
            self.disable_reads();
        }
    }

    fn clear_announcement(&mut self) {
        if let Some((_, toast)) = self.toast_deadline.take() {
            self.launch_toast.expire(&toast);
        }
    }

    fn revoke_toast(&mut self) {
        self.toast_scope = None;
        self.toast_deadline = None;
        self.launch_toast.revoke();
    }

    fn accept_toast(&mut self, tx: &mut Tx) {
        let scope = self
            .toast_scope
            .get_or_insert_with(|| self.launch_toast.start().0);
        if let ToastChange::Show(toast) = self
            .launch_toast
            .observe(scope, self.reader.game_launch_progress())
        {
            let at = tx.clock() + AUTO_HIDE.as_secs_f64();
            self.toast_deadline = Some((at, toast));
            tx.wake_at(at);
        }
    }

    pub(crate) fn poll(s: &mut Self, now: f64, tx: &mut Tx) -> bool {
        #[cfg(feature = "daily")]
        optimization::poll(s,now,tx);
        let load_fonts = !s.report_fonts_loaded && (s.recap_open
            || matches!(s.reader.page(), Page::Live | Page::Report));
        if load_fonts {
            tx.add_static_font(include_bytes!("../../../src/renderer/assets/fonts/BarlowCondensed-ExtraBold.ttf"));
            tx.add_static_font(include_bytes!("../../../src/renderer/assets/fonts/IBMPlexMono-SemiBold.ttf"));
            s.report_fonts_loaded = true;
        }
        let portraits_changed = account_cards_view::update_portraits(s, now, tx);
        let report_art_changed = report_art::update(s, now, tx);
        let share_changed=share_view::update(s,now,tx);
        let watchlist_art_changed = watchlist_view::update_art(s, now, tx);
        if s.toast_deadline.as_ref().is_some_and(|(at, _)| now >= *at) {
            s.clear_announcement();
            true
        } else {
            load_fonts || portraits_changed || report_art_changed || share_changed || watchlist_art_changed
        }
    }

    fn editing_pin(&self) -> bool {
        #[cfg(feature = "daily")]
        if self.dev.lock_poll && matches!(self.reader.page(), Page::Locked(_)) {
            return true;
        }
        self.reader.can_unlock()
    }

    fn submit_unlock(&mut self, tx: &mut Tx) {
        // A locked status read temporarily owns the bridge slot. Keep input
        // in SecretInput and submit only after the gate admits the PIN again.
        #[cfg(feature = "daily")]
        if self.dev.lock_poll || self.reader.lock_preview.as_ref().is_some_and(|p| p.busy) { return; }
        if !self.transport_available || !self.reader.can_unlock() {
            self.unlock_editor.clear();
            return;
        }
        let Some(pin) = self.unlock_editor.take() else {
            tx.focus_when_shown_in(ROOT, unlock_view::KEY, tx.focus_visible());
            return;
        };
        if self.reader.begin_unlock(pin) {
            self.revoke_toast();
            self.dispatch_if_bound();
            tx.focus_when_shown_in(ROOT, HEADING, tx.focus_visible());
        }
    }

    fn submit_search(&mut self, tx: &mut Tx) {
        if self.transport_available && self.reader.begin_search(&self.search_editor.text) {
            self.dispatch_if_bound();
            let target = if self.reader.page() == Page::Search {
                search_view::INPUT
            } else {
                HEADING
            };
            tx.focus_when_shown_in(ROOT, target, tx.focus_visible());
        }
    }

    fn submit_recent_search(
        &mut self,
        tx: &mut Tx,
        receipt: &crate::product_bridge::RecentSearchReceipt,
        index: usize,
    ) {
        if !self.transport_available { return; }
        if let Some(text) = self.reader.begin_recent_search(receipt, index) {
            self.search_editor.replace_text(&text);
            self.dispatch_if_bound();
            tx.focus_when_shown_in(ROOT, search_view::INPUT, tx.focus_visible());
        }
    }

    #[cfg(feature="daily")]
    pub(crate) fn focus_daily(&mut self, focused: bool, _tx: &mut Tx) -> bool {
        !focused && self.unlock_editor.clear()
    }

    #[cfg(feature="daily")]
    pub(crate) fn auto_lock_daily(&mut self, tx: &mut Tx) -> bool {
        if !self.reader.is_dev_read_only() || !self.reader.can_lock() { return false; }
        if self.reader.dev_busy() {
            self.idle_since = std::time::Instant::now();
            return false;
        }
        let minutes = self.reader.vault_policy().auto_lock_minutes.unwrap_or(0);
        let idle = rune::last_input().map_or(self.idle_since.elapsed(), |at|
            at.elapsed().min(self.idle_since.elapsed()));
        if minutes != 0 && idle.as_secs() >= u64::from(minutes) * 60 {
            self.perform(tx, Intent::LockVault);
            return true;
        }
        false
    }

    #[cfg(any(test, not(feature = "daily")))]
    pub(crate) fn clear_unlock_for_blur(&mut self, tx: &mut Tx) -> bool {
        let edited = self.unlock_editor.clear();
        if self.reader.page() == Page::Unlocking {
            self.perform(tx, Intent::CancelUnlock);
            true
        } else {
            edited
        }
    }

    pub fn complete(&mut self, done: ReadDone, tx: &mut Tx) -> bool {
        let before = self.reader.page();
        #[cfg(feature = "dev-vault")]
        let previous_roster = self.reader.desktop().and_then(|d| d.live_generation);
        let changed = self.reader.complete(done);
        #[cfg(feature = "daily")]
        if changed && std::mem::take(&mut self.dev.lock_poll) && self.reader.can_unlock() {
            if self.reader.lock_preview.as_ref().is_some_and(|p| p.notice == Some(crate::product_bridge::LockedNotice::ConfirmClose) && p.has_controls() && p.recognized)
                && self.dev.lock_confirm_pending {
                self.dev.lock_dialog = Some(locked_controls::Dialog::SignOut);
                self.dev.lock_confirm_pending = false;
                tx.focus_when_shown_in(ROOT, "locked-cancel", false);
                return true;
            }
            if self.reader.lock_preview.as_ref().is_none_or(|p|
                !p.busy && p.notice != Some(crate::product_bridge::LockedNotice::ConfirmClose)) {
                self.dev.lock_confirm_pending = false;
            }
            if self.unlock_editor.complete() {
                self.submit_unlock(tx);
            }
            return true;
        }
        #[cfg(feature = "dev-vault")]
        if changed {
            collections::complete(self, tx);
            dev_panel::profile_completed(self);
            if self.reader.is_dev_read_only() && self.reader.page() == Page::Accounts
                && self.reader.desktop().is_some_and(|d| d.confirm_logout)
                && let Some((index, _, _)) = self.reader.dev_account(None) {
                dev_panel::logout(self, index);
                tx.focus_when_shown_in(ROOT, "dev-abort", false);
            }
        }
        #[cfg(feature = "daily")]
        if changed && before == Page::Optimization {
            optimization::complete(self);
        }
        #[cfg(feature="dev-vault")]
        if changed && std::mem::take(&mut self.dev.return_watchlist) && self.reader.page()==Page::Accounts {
            self.perform(tx,Intent::OpenWatchlist);
        }
        #[cfg(feature="daily")]
        if changed && self.reader.is_dev_read_only() {
            crate::daily_shell::recent(self.reader.desktop().map_or(&[],|d|d.recent.as_slice()));
            if self.reader.page()==Page::Accounts && self.reader.desktop().is_some_and(|d|d.open_live)
                && !self.reader.dev_busy() && self.reader.has_live_board(){
                self.perform(tx,Intent::OpenLive);
            }
            if let Some(hide)=self.reader.desktop().and_then(|d|d.tray){crate::daily_shell::minimize(hide);}
            if self.reader.aliases(){
                self.account_filter=rune::TextEdit::new("");
                self.search_editor=rune::TextEdit::new("");
                self.watch_filter=rune::TextEdit::new("");
                self.watchlist_art.clear();
            }
            if self.reader.automatic_recap() {
                self.dev.dismiss();
                self.recap_open = true;
                tx.focus_when_shown_in(ROOT, recap_view::CLOSE, tx.focus_visible());
            }
        }
        #[cfg(feature="daily")]
        if changed && before == Page::Unlocking {
            self.idle_since = std::time::Instant::now();
        }
        #[cfg(feature="dev-vault")]
        if changed && self.reader.is_dev_read_only() && self.reader.page()==Page::History
            && !self.reader.loading() {
            tx.animated();
        }
        #[cfg(feature="dev-vault")]
        if changed && self.reader.is_dev_read_only() && self.reader.can_unlock() {
            tx.focus_when_shown_in(ROOT,unlock_view::KEY,false);
        }
        #[cfg(feature = "dev-vault")]
        if changed && before == Page::Unlocking && self.reader.page() == Page::Accounts && self.dispatcher.is_some() {
            self.reader.dev_action(crate::product_bridge::dev::Action::Poll);
        }
        #[cfg(feature = "dev-vault")]
        if changed && before == Page::Live && self.reader.page() == Page::Live {
            #[cfg(feature = "daily")]
            if !self.reader.live_expired() { self.dev.live_expired = false; }
            let current_roster = self.reader.desktop().and_then(|d| d.live_generation);
            if previous_roster != current_roster {
                self.live_interaction.clear();
                tx.scroll_to_instant("product-live", 0., 0.);
            }
            #[cfg(feature = "daily")]
            live_view::drop_expired_profile(self);
            self.accept_toast(tx);
            return true;
        }
        #[cfg(feature = "dev-vault")]
        if changed && !self.reader.can_lock() { self.dev = Default::default(); }
        if changed { self.palette.clear(); self.account_appearance_open = false; }
        if changed { self.live_interaction.clear(); }
        if self.reader.page() != Page::Settings {
            #[cfg(feature="dev-vault")]
            {self.dev.api_key=None;}
            self.release_notes_open = false;
        }
        if matches!(before, Page::Watchlist | Page::FollowedPlayer)
            && !matches!(self.reader.page(), Page::Watchlist | Page::FollowedPlayer)
        {
            self.watchlist_art.clear();
            self.watch_filter = rune::TextEdit::new("");
        }
        if !recap_view::available(self) {
            self.recap_open = false;
            self.share_open = false;
            self.share_preview = None;
            self.share_wait = None;
            #[cfg(all(windows,feature="product-poster-export"))]
            self.share_export.clear();
        }
        if before == Page::Report && self.reader.page() != Page::Report {
            self.report_art.clear();
        }
        if changed {
            self.dispatch_if_bound();
            if before == Page::Search && self.reader.page() != Page::Search {
                self.search_editor = rune::TextEdit::new("");
            }
            if before == Page::Unlocking || !self.reader.can_unlock() {
                self.unlock_editor.clear();
            }
            match self.reader.page() {
                Page::Accounts if matches!(before, Page::Connecting | Page::Unlocking) => {
                    self.accept_toast(tx)
                }
                Page::Disconnected
                | Page::Locked(_)
                | Page::Private
                | Page::LockUnconfirmed
                | Page::UnlockUnconfirmed => self.revoke_toast(),
                _ => {}
            }
        }
        if changed
            && ((before != Page::Disconnected && self.reader.page() == Page::Disconnected)
                || matches!(before, Page::Locking | Page::Unlocking))
        {
            self.report_row = None;
            self.timeline_expanded = false;
            let target = if self.reader.can_unlock() {
                unlock_view::KEY
            } else {
                HEADING
            };
            tx.focus_when_shown_in(ROOT, target, tx.focus_visible());
        } else if changed && before == Page::Connecting && self.reader.can_unlock() {
            tx.focus_when_shown_in(ROOT, unlock_view::KEY, tx.focus_visible());
        }
        changed
    }

    pub fn set_private(&mut self, private: bool) {
        #[cfg(feature = "dev-vault")]
        {
            self.dev = Default::default();
            self.collections = Default::default();
        }
        #[cfg(feature = "daily")]
        { self.optimization = Default::default(); }
        self.palette.clear();
        self.account_appearance_open = false;
        self.recap_open = false;
        self.share_open = false;
        self.share_preview = None;
        self.share_wait = None;
        #[cfg(all(windows,feature="product-poster-export"))]
        self.share_export.clear();
        self.live_interaction.clear();
        self.release_notes_open = false;
        self.unlock_editor.clear();
        self.search_editor = rune::TextEdit::new("");
        self.watch_filter = rune::TextEdit::new("");
        self.account_filter = rune::TextEdit::new("");
        self.account_carousel = None;
        self.portraits.clear();
        self.report_art.clear();
        self.watchlist_art.clear();
        self.report_row = None;
        self.timeline_expanded = false;
        self.revoke_toast();
        self.reader.set_private(private);
    }

    pub fn revoked(&mut self) {
        #[cfg(feature = "dev-vault")]
        {
            self.dev = Default::default();
            self.collections = Default::default();
        }
        #[cfg(feature = "daily")]
        { self.optimization = Default::default(); }
        self.palette.clear();
        self.account_appearance_open = false;
        self.recap_open = false;
        self.share_open = false;
        self.share_preview = None;
        self.share_wait = None;
        #[cfg(all(windows,feature="product-poster-export"))]
        self.share_export.clear();
        self.live_interaction.clear();
        self.release_notes_open = false;
        self.unlock_editor.clear();
        self.search_editor = rune::TextEdit::new("");
        self.watch_filter = rune::TextEdit::new("");
        self.account_filter = rune::TextEdit::new("");
        self.account_carousel = None;
        self.portraits.clear();
        self.report_art.clear();
        self.watchlist_art.clear();
        self.report_row = None;
        self.timeline_expanded = false;
        self.revoke_toast();
        self.reader.revoke();
    }

    fn perform(&mut self, tx: &mut Tx, intent: Intent) {
        let had_page = self.reader.page();
        let account = self.reader.focused_account();
        let followed = self.reader.followed_index();
        let ring = tx.focus_visible();
        if !self.transport_available || !self.reader.act(intent) {
            return;
        }
        #[cfg(feature = "daily")]
        if had_page == Page::Optimization || intent == Intent::OpenOptimization {
            self.optimization = Default::default();
            self.optimization_preview = Default::default();
        }
        self.palette.clear();
        self.account_appearance_open = false;
        self.recap_open = false;
        self.share_open = false;
        self.share_preview = None;
        self.share_wait = None;
        #[cfg(all(windows,feature="product-poster-export"))]
        self.share_export.clear();
        self.live_interaction.clear();
        if self.reader.page() != Page::Settings {
            self.release_notes_open = false;
        }
        if intent == Intent::OpenSettings {
            #[cfg(feature="dev-vault")]
            { self.dev.api_key=None; }
            self.settings_section = settings_view::Section::default();
        }
        #[cfg(feature = "dev-vault")]
        {
            self.tft_tip=None;
            self.dev.dismiss();
            self.collections.dismiss();
            if intent == Intent::LockVault { self.collections = Default::default(); }
        }
        #[cfg(feature="daily")]
        if intent==Intent::LockVault{crate::daily_shell::recent(&[]);}
        if matches!(intent, Intent::Refresh | Intent::LockVault) {
            self.account_filter = rune::TextEdit::new("");
            self.account_carousel = None;
            self.portraits.clear();
            self.report_art.clear();
            self.watchlist_art.clear();
        } else if had_page == Page::Accounts && self.reader.page() != Page::Accounts {
            // Keep the query for Back, but do not restore the text model's
            // focus ahead of the row selected from the filtered grid.
            self.account_filter.focused = false;
        }
        if had_page == Page::Report && self.reader.page() != Page::Report {
            self.report_art.clear();
        }
        if had_page == Page::Search && self.reader.page() != Page::Search {
            self.search_editor = rune::TextEdit::new("");
        }
        if had_page == Page::Watchlist && self.reader.page() == Page::FollowedPlayer {
            // Keep the text filter for Back, but a remounted TextEdit
            // must not steal focus from the selected saved player's row.
            self.watch_filter.focused = false;
        }
        if matches!(had_page, Page::Watchlist | Page::FollowedPlayer)
            && !matches!(self.reader.page(), Page::Watchlist | Page::FollowedPlayer)
        {
            self.watch_filter = rune::TextEdit::new("");
            self.watchlist_art.clear();
        }
        self.timeline_expanded = false;
        self.unlock_editor.clear();
        // A refresh suspends old content until the new snapshot is verified.
        // Expiring the old notice retains the dedup key without restoring it.
        if intent == Intent::Refresh {
            self.clear_announcement();
        } else if intent == Intent::LockVault {
            self.report_row = None;
            self.revoke_toast();
        }
        #[cfg(feature = "daily")]
        if intent == Intent::OpenLive && self.reader.live_expired() {
            self.reader.dev_action(crate::product_bridge::dev::Action::Poll);
        }
        self.dispatch_if_bound();
        let target = match (intent, had_page, self.reader.page()) {
            #[cfg(feature = "daily")]
            (Intent::OpenOptimization, _, Page::Optimization) => Some(optimization::HEADING.into()),
            #[cfg(feature = "daily")]
            (Intent::Back, Page::Optimization, Page::Accounts) => Some(optimization::ENTRY.into()),
            (Intent::OpenSettings, _, Page::Settings) => Some(SETTINGS_HEADING.into()),
            (Intent::Back, Page::Settings, Page::Accounts) => Some(SETTINGS.into()),
            (Intent::OpenLive, _, Page::Live) => Some(live_view::HEADING.into()),
            (Intent::Back, Page::Live, Page::Accounts) => Some(live_view::ENTRY.into()),
            (Intent::OpenWatchlist, _, Page::Watchlist) => Some(watchlist_view::HEADING.into()),
            (Intent::OpenSearch, _, Page::Search) => Some(search_view::INPUT.into()),
            (Intent::Back, Page::Search, Page::Accounts) => Some(search_view::ENTRY.into()),
            (Intent::Back, Page::Search, Page::Disconnected) => Some(HEADING.into()),
            (Intent::OpenFollowedPlayer(_) | Intent::SelectFollowedPlayer { .. }, _, Page::FollowedPlayer) => {
                tx.scroll_to_instant("product-followed-detail",0.,0.);
                Some(watchlist_view::DETAIL_HEADING.into())
            }
            (Intent::Back, Page::FollowedPlayer, Page::Watchlist) => followed
                .filter(|&index| {
                    self.reader
                        .with_watchlist(|rows| rows.is_some_and(|rows| index < rows.len()))
                        == Some(true)
                })
                .map(watchlist_view::player_key)
                .or_else(|| Some(watchlist_view::HEADING.into())),
            (Intent::Back, Page::Watchlist, Page::Accounts) => Some(watchlist_view::ENTRY.into()),
            (
                Intent::Refresh | Intent::LockedStatus | Intent::LockVault | Intent::CancelUnlock,
                _,
                _,
            ) => Some(HEADING.into()),
            (Intent::OpenReport(row), _, Page::Report) => {
                self.report_row = Some(row);
                Some(BACK.into())
            }
            (Intent::OpenAccount(_), _, Page::History)
            | (Intent::Next | Intent::Previous, _, Page::History) => Some(BACK.into()),
            (Intent::FilterHistory(filter), _, Page::History) => {
                tx.scroll_to_instant("product-history",0.,0.);
                self.report_row = None;
                Some(history_filter_key(filter).into())
            }
            (Intent::Back, Page::Report, Page::History) => self
                .report_row
                .take()
                .map(|row| format!("product-report-{row}")),
            (Intent::Back, Page::History, Page::Accounts) => {
                account.map(|index| format!("product-account-{index}"))
            }
            _ => None,
        };
        if let Some(target) = target {
            tx.focus_when_shown_in(ROOT, target, ring);
        }
    }
}

impl Drop for ReadSurface {
    fn drop(&mut self) {
        if self.dispatcher.is_some() {
            // Revoke first, then drop the sole sender. A job already written
            // may finish its bounded read; the worker dies off the UI thread.
            self.reader.revoke();
            self.dispatcher = None;
        }
    }
}

fn button(key: &'static str, label: &'static str, intent: Intent) -> El {
    action(key, label)
        .child(body(label))
        .on_press(move |s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, intent))
}

fn status(key: &'static str, message: impl Into<String>) -> El {
    let name = message.into();
    col()
        .key(key)
        .role("status")
        .label(name.clone())
        .child(subdued(name))
}

fn account_name(l: Locale, index: usize) -> String {
    format!("{} {}", l.text(["Account", "Compte", "계정"]), index + 1)
}

#[cfg(feature = "dev-vault")]
fn private_account_name(l: Locale, index: usize) -> String {
    format!("{} {}", l.text(["Player", "Joueur", "플레이어"]), index + 1)
}

fn readiness(l: Locale, status: crate::product_bridge::AccountReadiness) -> Option<&'static str> {
    use crate::product_bridge::AccountReadiness::*;
    Some(match status {
        ReusableSession => l.text([
            "Reusable session",
            "Session réutilisable",
            "재사용 가능한 세션",
        ]),
        LocalOnly => l.text(["Local account", "Compte local", "로컬 계정"]),
        SignInRequired => l.text([
            "Sign-in required",
            "Reconnexion nécessaire",
            "다시 로그인 필요",
        ]),
        Unknown => return None,
    })
}

fn score(field: &MatchField<MatchScore>) -> Option<String> {
    match field {
        MatchField::Value(MatchScore::Text(s)) if !s.is_empty() => Some(s.clone()),
        MatchField::Value(MatchScore::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

// Summarize only the already authorized archive/report fields. Distinguish an unknown
// result from a defeat, and a missing duration from a recorded zero.
fn archive_line(l: Locale, summary: &crate::product_bridge::ArchiveSummary) -> String {
    use crate::product_bridge::{MatchGame, MatchResult};
    let mut parts = Vec::new();
    let game = match summary.game {
        MatchField::Value(MatchGame::Valorant) => Some("VALORANT"),
        MatchField::Value(MatchGame::League) => Some("League of Legends"),
        MatchField::Value(MatchGame::Tft) => Some("Teamfight Tactics"),
        _ => None,
    };
    if let Some(game) = game {
        parts.push(game.to_owned());
    }
    let result = match summary.result {
        MatchField::Value(MatchResult::Win) => {
            Some(l.text(["Win", "Victoire", "\u{C2B9}\u{B9AC}"]))
        }
        MatchField::Value(MatchResult::Defeat) => {
            Some(l.text(["Defeat", "Défaite", "\u{D328}\u{BC30}"]))
        }
        MatchField::Value(MatchResult::Draw) => {
            Some(l.text(["Draw", "Égalité", "\u{BB34}\u{C2B9}\u{BD80}"]))
        }
        MatchField::Value(MatchResult::TopFour) => Some("Top 4"),
        MatchField::Value(MatchResult::TopTwo) => Some("Top 2"),
        MatchField::Value(MatchResult::Placement) => {
            Some(l.text(["Placement", "Classement", "\u{C21C}\u{C704}"]))
        }
        _ => None,
    };
    if let Some(result) = result {
        parts.push(result.to_owned());
    }
    if let MatchField::Value(mode) = &summary.mode
        && !mode.trim().is_empty()
    {
        parts.push(mode.clone());
    }
    if let MatchField::Value(map) = &summary.map
        && !map.trim().is_empty()
    {
        parts.push(map.clone());
    }
    #[cfg(feature="dev-vault")]
    let primary=history_view::primary_score(summary);
    #[cfg(not(feature="dev-vault"))]
    let primary=score(&summary.score);
    if let Some(score) = primary {
        parts.push(score);
    }
    if let MatchField::Value(delta) = &summary.delta
        && !delta.trim().is_empty()
    {
        parts.push(delta.clone());
    }
    if let MatchField::Value(secs) = summary.duration_seconds {
        parts.push(format!("{secs} {}", l.text(["s", "s", "\u{CD08}"])));
    }
    if parts.is_empty() {
        parts.push(
            l.text([
                "Recorded match",
                "Partie enregistrée",
                "\u{C800}\u{C7A5}\u{B41C} \u{ACBD}\u{AE30}",
            ])
            .to_owned(),
        );
    }
    parts.join(" • ")
}
fn history_filter_key(filter: HistoryFilter) -> &'static str {
    match filter {
        HistoryFilter::All => "product-history-filter-all",
        HistoryFilter::Valorant => "product-history-filter-valorant",
        HistoryFilter::League => "product-history-filter-league",
        HistoryFilter::Tft => "product-history-filter-tft",
    }
}

fn timeline_button(l: Locale, expanded: bool) -> El {
    let label = if expanded {
        l.text(["Hide rounds", "Masquer les manches", "이력 숨기기"])
    } else {
        l.text(["Show rounds", "Afficher les manches", "이력 표시"])
    };
    action("product-timeline-toggle", label)
        .child(body(label))
        .on_press(|s: &mut ReadSurface| {
            if s.reader.page() == Page::Report {
                s.timeline_expanded = !s.timeline_expanded;
            }
        })
}

pub(crate) fn view_frame(s: &ReadSurface, cx: &mut Cx<ReadSurface>) -> El {
    if s.reader.reduce_motion().effective(false) {
        // Rune seeds each commit from the OS setting. Never force it false.
        cx.reduced_motion(true);
    }
    view_at_size(s, cx.window_size())
}

pub fn view(s: &ReadSurface) -> El {
    view_at_size(s, (1080., 680.))
}

fn view_at_size(s: &ReadSurface, (width, _height): (f32, f32)) -> El {
    let l = s.locale;
    let loading = l.text(["Loading…", "Chargement…", "불러오는 중…"]);
    let back = l.text(["Back", "Retour", "\u{B4A4}\u{B85C}"]);
    let mut chrome: Option<El> = None;
    #[cfg(all(windows, feature = "qa-dev-reader"))]
    if s.reader.is_dev_read_only() {
        chrome = Some(col().w_full().child(status("synthetic-dev-warning", l.text([
            "DEV / SYNTHETIC · Fictional accounts only. Lab code: 2468. Never enter your actual PIN.",
            "DEV / SYNTHÉTIQUE · Comptes fictifs. Code de labo : 2468. Ne saisis jamais ton vrai PIN.",
            "DEV / SYNTHETIC · 가상 계정 전용. 테스트 코드: 2468. 실제 PIN을 입력하지 마세요.",
        ]))));
    }
    #[cfg(all(windows, feature = "dev-vault"))]
    if s.reader.is_dev_read_only() {
        if matches!(s.reader.page(), Page::Locked(_)) {
            chrome = Some(rune::el().key("dev-vault-warning").h(0.).a11y_hidden());
        }
    }
    if let Some(toast) = s.launch_toast.visible() {
        let text = toast.message(match l {
            Locale::En => ToastLocale::En,
            Locale::Fr => ToastLocale::Fr,
            Locale::Ko => ToastLocale::Ko,
        });
        chrome = Some(chrome.unwrap_or_else(|| col().w_full()).child(
            panel()
                .key(TOAST_KEY)
                .role(toast.role())
                .label(text.clone())
                .px(16.)
                .py(8.)
                .fill(crate::theme::surface())
                .child(body(text)),
        ));
    }
    if let Page::Locked(mode)=s.reader.page() {
        return locked_view::view(s,mode,width,chrome);
    }
    if workspace_view::mounted(s.reader.page()) {
        let content_width = workspace_view::content_width(s,width);
        let content = match s.reader.page() {
            Page::Settings => settings_view::view(s, content_width),
            #[cfg(feature = "daily")]
            Page::Optimization => optimization::view(s, content_width, _height),
            Page::Accounts => account_cards_view::view(s, content_width, _height),
            _ => route_view(s, col().grow(1.).min_h(0.).gap(8.), content_width, loading, back),
        };
        let base=workspace_view::view(s,width,chrome,content);
        #[cfg(feature="dev-vault")]
        if let Some(dialog)=collections::overlay(s) {return base.child(dialog);}
        #[cfg(feature="dev-vault")]
        if let Some(dialog)=dev_panel::overlay(s) {return base.child(dialog);}
        #[cfg(feature = "daily")]
        if let Some(dialog)=optimization::account_picker(s) {return base.child(dialog);}
        #[cfg(feature = "daily")]
        if let Some(dialog)=live_view::profile_overlay(s) {return base.child(dialog);}
        let layout = if s.reader.page()==Page::Settings && s.release_notes_open {
            let language = match s.locale {Locale::En=>0,Locale::Fr=>1,Locale::Ko=>2};
            #[cfg(feature = "daily")]
            if s.reader.is_dev_read_only() {
                return base.child(crate::native_release_notes::daily_overlay(
                    language, settings_view::close_notes));
            }
            base.child(crate::native_release_notes::overlay(
                language,
                None,
                crate::native_release_notes::PRODUCT_KEYS,
                true,
                settings_view::close_notes))
        } else if let Some(share)=share_view::overlay(s) {
            base.child(share)
        } else if let Some(recap)=recap_view::overlay(s, width, _height) {
            base.child(recap)
        } else if let Some(appearance)=appearance_view::overlay(s) {
            base.child(appearance)
        } else if let Some(palette)=workspace_view::palette_overlay(s) {
            base.child(palette)
        } else {base};
        #[cfg(feature="dev-vault")]
        if let Some(tip)=&s.tft_tip {return layout.child(tip.view(s.locale));}
        return layout;
    }
    locked_view::recovery(s,width,chrome)
}

fn route_view(s: &ReadSurface, root: El, content_width:f32, loading: &'static str, back: &'static str) -> El {
    let l = s.locale;
    match s.reader.page() {
        Page::Disconnected | Page::Connecting | Page::Locking | Page::LockUnconfirmed
        | Page::Unlocking | Page::UnlockUnconfirmed | Page::Private | Page::Locked(_)
        | Page::Accounts | Page::Settings => unreachable!("page has its own presentation"),
        #[cfg(feature = "daily")]
        Page::Optimization => unreachable!("page has its own presentation"),
        #[cfg(feature = "daily")]
        Page::Live if s.reader.is_dev_read_only() => root.child(live_view::view(s)),
        Page::Live => root
            .child(live_view::view(s))
            .child(button(BACK, back, Intent::Back)),
        Page::Search => root.child(search_view::view(s,content_width)),
        Page::Watchlist => root.child(watchlist_view::list(s,content_width)),
        Page::FollowedPlayer => root.child(watchlist_view::detail(s,content_width)),
        Page::History => history_view::view(s, root.child(owned_profile_view::view(s,content_width,back)), back, loading,content_width),
        Page::Report => {
            let title = l.text(["Match report", "Rapport de partie", "경기 보고서"]);
            let content = s
                .reader
                .with_report_slot(|slot| match slot {
                    MatchSlot::Found(detail) => report_view::detail(
                        l,
                        detail,
                        &s.report_art,
                        || timeline_button(l, s.timeline_expanded),
                        s.timeline_expanded,
                    ),
                    MatchSlot::Missing => status(
                        "product-report-missing",
                        l.text(["Report unavailable", "Rapport indisponible", "보고서 없음"]),
                    ),
                })
                .unwrap_or_else(|| status("product-loading", loading));
            let mut heading = row().h(48.).px(16.).center_y().gap(12.)
                .child(action(BACK,back).size(32.,32.)
                    .child(body("<")).on_press(|s:&mut ReadSurface,tx:&mut Tx|s.perform(tx,Intent::Back)))
                .child(subdued(title)).child(rune::el().grow(1.));
            if let Some(recap)=recap_view::entry(s) { heading=heading.child(recap); }
            let region = panel()
                .key("product-report")
                .role("region")
                .label(title)
                .grow(1.)
                .min_h(0.)
                .fill(crate::theme::surface())
                .radius(18.)
                .child(heading)
                .child(rune::el().w_full().h(1.).fill(crate::theme::edge()))
                .child(col().grow(1.).min_h(0.)
                    .scroll(rune::ScrollSpec {stick_bottom:false})
                    .child(content));
            root.child(region)
        }
    }
}
