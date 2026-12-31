#![forbid(unsafe_code)]

//! Native UI preview. Only synthetic accounts and local fixtures are used.
//! There is no Riot session or profile access. Windows shell is an opt-in preview.

mod account_view;
mod demo_search;
#[cfg(all(windows, any(debug_assertions, feature = "qa-native")))]
mod active_qa;
#[cfg(all(windows, any(debug_assertions, feature = "qa-native")))]
mod perf_frames;

#[inline]
fn mark_qa(_kind: u32) {
    #[cfg(all(windows, any(debug_assertions, feature = "qa-native")))]
    perf_frames::mark(_kind);
}

mod preview_accounts;
mod preview_follow;
mod player_preview;
mod player_history;
mod post_match_preview;
mod preview_report_flow;
mod preview_abyss_fixture;
mod preview_abyss_report;
mod preview_rating_tags;
mod preview_onboarding;
mod preview_account_launch;
mod preview_account_enrollment;
mod preview_mode;
mod preview_release_reference;
mod preview_boot;
#[cfg(test)]
use preview_boot::{preview_app,preview_app_in_population,preview_app_with_preferences};
mod preview_account_edit;
mod account_nickname;
mod preview_account_edit_peer;
mod preview_account_history;
mod account_editor_ui;
mod preview_portrait_catalog;
mod preview_enrollment_flow;
mod preview_updates_flow;
mod preview_discord_flow;
#[cfg_attr(not(test), allow(dead_code, reason = "offline fixture refuses activity; failure-only branches are verified in contract tests"))]
mod preview_discord_native;
#[cfg_attr(not(test), allow(dead_code, reason = "installer and wire-only contract branches are exercised with fixtures, never exposed by the preview"))]
mod preview_updates_native;
#[cfg_attr(not(test),allow(dead_code))] // External replacement is exercised only by the fake clipboard tests.
mod preview_totp_delivery;
mod preview_totp_flow;
mod preview_app_preferences;
#[cfg_attr(not(test),allow(dead_code))] // Real shell integration is separately gated; this path only simulates.
mod preview_window_preferences;
mod preview_settings_view;
mod preview_snapshot_status;
mod preview_workspace;
mod preview_widgets;
mod preview_search_view;
mod preview_live_surface;
mod preview_lab_path;
mod preview_export_store;
mod preview_preferences_store;
mod preview_preferences_flow;
mod match_poster_preview;
mod preview_poster_flow;
mod preview_pin;
#[cfg_attr(not(test), allow(dead_code))] // The fixture clock has no OS idle observer yet.
mod preview_privacy_settings;
mod profile_art;
mod preview_profile_shell;
mod preview_empty_accounts;
mod preview_riot_profile;
mod watchlist_view;
mod labels;
mod live_preview;
mod rune_lol_profile;
mod rune_val_profile;
mod rune_tft_profile;
#[cfg(test)]
mod preview_tests;
use peaks_rune::theme;

use demo_search::{Completion, DemoWorker, Job, Query, SearchHit};
use preview_accounts::{AccountJob, AccountPhase, AccountResult, Operation, Snapshot};
use std::sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}};
use peaks_rune::bridge_client::BridgeError;
use preview_widgets::{action, body, panel, player_line, preference_row, subdued};
use preview_workspace::view;
use rune::{AppHandle, TextEdit};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Accounts,
    Search,
    Watchlist,
    Current,
    Settings,
    RiotProfile,
    LeagueProfile,
    ValorantProfile,
    TftProfile,
}

impl Route {
    const PRIMARY: [Self; 4] = [Self::Accounts, Self::Search, Self::Watchlist, Self::Current];
    const fn index(self) -> usize {
        match self {
            Self::Accounts | Self::RiotProfile | Self::LeagueProfile | Self::ValorantProfile | Self::TftProfile => 0,
            Self::Search => 1,
            Self::Watchlist => 2,
            Self::Current => 3,
            Self::Settings => 4,
        }
    }
    const fn key(self) -> &'static str {
        match self {
            Self::Accounts => "accounts",
            Self::Search => "search",
            Self::Watchlist => "watchlist",
            Self::Current => "current",
            Self::Settings => "settings",
            Self::RiotProfile => "riot-profile",
            Self::LeagueProfile => "league-profile",
            Self::ValorantProfile => "valorant-profile",
            Self::TftProfile => "tft-profile",
        }
    }
    const fn marker(self) -> &'static str {
        match self {
            Self::Accounts => " ◉ ",
            Self::Search => " ◇ ",
            Self::Watchlist => " ☆ ",
            Self::Current => " ◎ ",
            Self::Settings => " ≡ ",
            Self::RiotProfile | Self::LeagueProfile | Self::ValorantProfile | Self::TftProfile => "R",
        }
    }
}

struct Player {
    name: &'static str,
    region: &'static str,
    current: &'static str,
    peak: &'static str,
    rank_labels: [[&'static str; 2]; 3],
}
// Only the synthetic records already shown by the Electron renderer preview.
const PLAYERS: [Player; 3] = [
    Player {
        name: "quietly#EUW",
        region: "EUW",
        current: "112 RR",
        peak: "#418",
        rank_labels: [
            ["Immortal 2 · 112 RR", "Radiant #418"],
            ["Immortel 2 · 112 RR", "Radiant #418"],
            ["\u{BD88}\u{BA78} 2 · 112 RR", "\u{B808}\u{B514}\u{C5B8}\u{D2B8} #418"],
        ],
    },
    Player {
        name: "lumen#soft",
        region: "NA",
        current: "184 LP",
        peak: "421 LP",
        rank_labels: [
            ["Master · 184 LP", "Grandmaster · 421 LP"],
            ["Maître · 184 LP", "Grand maître · 421 LP"],
            ["\u{B9C8}\u{C2A4}\u{D130} · 184 LP", "\u{ADF8}\u{B79C}\u{B4DC}\u{B9C8}\u{C2A4}\u{D130} · 421 LP"],
        ],
    },
    Player {
        name: "nori#000",
        region: "AP",
        current: "33 RR",
        peak: "Immortal 1",
        rank_labels: [
            ["Ascendant 1 · 33 RR", "Immortal 1"],
            ["Ascendant 1 · 33 RR", "Immortel 1"],
            ["\u{CD08}\u{C6D4}\u{C790} 1 · 33 RR", "\u{BD88}\u{BA78} 1"],
        ],
    },
];

#[derive(Default)]
enum SearchPhase {
    #[default]
    Idle,
    Loading(Query),
    Ready(Query, Vec<SearchHit>),
    Failed(Query, BridgeError),
}

impl SearchPhase {
    fn query(&self) -> Option<&Query> {
        match self {
            Self::Idle => None,
            Self::Loading(query) | Self::Ready(query, _) | Self::Failed(query, _) => Some(query),
        }
    }
}

// Defer profile thumbnails and charts until the first visit; locking purges
// the previous panel without allocating content that isn't on screen.
struct Deferred<T: Default>(std::cell::OnceCell<T>);
impl<T: Default> Default for Deferred<T> {
    fn default() -> Self { Self(std::cell::OnceCell::new()) }
}
impl<T: Default> std::ops::Deref for Deferred<T> {
    type Target=T;
    fn deref(&self)->&T { self.0.get_or_init(T::default) }
}
impl<T: Default> std::ops::DerefMut for Deferred<T> {
    fn deref_mut(&mut self)->&mut T {
        if self.0.get().is_none() { let _=self.0.set(T::default()); }
        self.0.get_mut().expect("initialized above")
    }
}

struct Shell {
    route: Route,
    language: usize,
    collapsed: bool,
    query: TextEdit,
    search: SearchPhase,
    next_search_id: u64,
    worker: Option<DemoWorker>,
    vault_gate: Arc<AtomicBool>,
    vault_epoch: u64,
    fixture_epoch:Arc<AtomicU64>,
    enrollment:preview_account_enrollment::Model,
    preview_qr:preview_enrollment_flow::QrState,
    totp:preview_totp_flow::State,
    preview_pin: preview_pin::State,
    next_account_id: u64,
    account_phase: AccountPhase,
    snapshot: Option<Snapshot>,
    live_scene: live_preview::Scene,
    live: Option<Arc<live_preview::Live>>,
    live_art: Option<live_preview::Art>,
    live_art_pending: bool,
    live_selected: Option<usize>,
    live_reorder: live_preview::OrderState,
    live_picker: bool,
    live_recent: bool,
    app_handle: Option<AppHandle<Self>>,
    watchlist: watchlist_view::State,
    follow_peer: preview_follow::Fixture,
    follow_serial: u64,
    follow_pending: Option<preview_follow::Ticket>,
    follow_failed: bool,
    player_profile: Option<player_preview::PlayerPreview>,
    player_profile_serial:u64,
    settings_tab: usize,
    updates: preview_updates_flow::State,
    discord: preview_discord_flow::State,
    privacy_interval_menu: bool,
    game_mode_menu: bool,
    account_projection_dirty: bool,
    app_preferences: preview_app_preferences::Preferences,
    preview_lock_interval:preview_privacy_settings::Interval,
    preferences_lab:Option<Box<preview_preferences_flow::Session>>,
    window_controls: preview_window_preferences::Controls,
    window_fixture: preview_window_preferences::Fixture,
    window_request_serial:u64,
    recap: preview_report_flow::State,
    recap_fixture: post_match_preview::FixtureTimeline,
    abyss_report: preview_abyss_report::State,
    onboarding: preview_onboarding::State,
    poster: preview_poster_flow::State,
    accounts: account_view::State,
    riot_profile: Deferred<preview_riot_profile::State>,
    lol_profile: Deferred<rune_lol_profile::State>,
    valorant_profile: Deferred<rune_val_profile::State>,
    tft_profile: Deferred<rune_tft_profile::State>,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            route: Route::Accounts,
            language: 1,
            collapsed: false,
            query: TextEdit::new(""),
            search: SearchPhase::Idle,
            next_search_id: 0,
            worker: None,
            vault_gate: Arc::new(AtomicBool::new(false)),
            vault_epoch: 0,
            fixture_epoch:Arc::new(AtomicU64::new(0)),
            enrollment:Default::default(),
            preview_qr:Default::default(),
            totp:Default::default(),
            preview_pin: preview_pin::State::default(),
            next_account_id: 0,
            account_phase: AccountPhase::Idle,
            snapshot: None,
            live_scene: live_preview::Scene::Idle, live: None, live_art: None, live_art_pending: false, live_selected: None, live_reorder: Default::default(), live_picker: false, live_recent: false,
            app_handle: None,
            watchlist: watchlist_view::State::default(),
            follow_peer: preview_follow::Fixture::default(), follow_serial:0, follow_pending:None, follow_failed:false,
            player_profile:None, player_profile_serial:0,
            settings_tab: 0,
            updates: Default::default(),
            discord: Default::default(),
            privacy_interval_menu: false,
            game_mode_menu: false,
            account_projection_dirty:false,
            app_preferences: Default::default(),
            preview_lock_interval:Default::default(),
            preferences_lab:None,
            window_controls: Default::default(),
            window_fixture: preview_window_preferences::Fixture::new(cfg!(windows)),
            window_request_serial:0,
            recap: Default::default(),
            recap_fixture: Default::default(),
            abyss_report: Default::default(),
            onboarding: Default::default(),
            poster: Default::default(),
            accounts: account_view::State::default(),
            riot_profile: Default::default(),
            lol_profile: Default::default(), valorant_profile: Default::default(), tft_profile: Default::default(),
        }
    }
}

impl Shell {
    fn is_locked(&self) -> bool {
        self.vault_gate.load(Ordering::Acquire)
    }

    fn navigate(&mut self, route: Route) {
        if self.is_locked() || (self.accounts.private_mode() && matches!(route,Route::RiotProfile|Route::LeagueProfile|Route::ValorantProfile|Route::TftProfile))
            || (!self.accounts.has_account(0) && matches!(route,Route::RiotProfile|Route::LeagueProfile|Route::ValorantProfile|Route::TftProfile)) {
            return;
        }
        mark_qa(1);
        self.player_profile=None;
        self.accounts.clear_history_return();
        self.accounts.close_context_menu();
        self.abyss_report.return_focus=None;
        self.abyss_report.tag_dialog=None;
        if self.route==Route::Accounts && route!=Route::Accounts {
            self.request_preview_enrollment_cancel();
            self.stop_session_task();
        }
        self.updates.close();
        self.discord.reset();
        self.route = route;
        self.window_request_serial=self.window_request_serial.wrapping_add(1);
        self.game_mode_menu=false;
        self.window_controls.cancel();
        self.recap.clear();
        self.poster.close();
        self.privacy_interval_menu = false;
        match route {
            Route::RiotProfile => {
                preview_riot_profile::start_art(self);
                self.request_riot_profile();
            }
            Route::LeagueProfile => rune_lol_profile::start_art(self),
            Route::TftProfile => rune_tft_profile::start_art(self),
            Route::ValorantProfile => rune_val_profile::start_art(self),
            _ => {}
        }
        self.live_selected=None;
        self.live_reorder.clear();
        self.live_picker=false;
        if route == Route::Current { self.request_live(); }
        if route == Route::Settings {
            self.request_account(Operation::Snapshot);
            if self.settings_tab==2 {self.request_demo_window_preference(preview_window_preferences::Request::Read);}
            if self.settings_tab==5 {preview_discord_flow::request(self,preview_discord_native::Request::Read);}
        }
        if route==Route::Accounts && self.worker.is_some() && self.account_projection_dirty {
            self.request_account(Operation::Snapshot);
        }
        if route == Route::Watchlist { self.request_follow(preview_follow::Intent::Read); }
    }

    fn start_live_art(&mut self) {
        if self.live_art.is_some() || self.live_art_pending { return; }
        let Some(handle)=self.app_handle.clone() else { return; };
        self.live_art_pending=std::thread::Builder::new().name("peaks-live-art".into())
            .spawn(move || {
                let art=live_preview::Art::default();
                handle.update_if(move |s,tx| {
                    tx.add_static_font(peaks_rune::native_preview_art::PreviewArt::BarlowCondensedExtraBold.bytes());
                    s.live_art=Some(art);
                    s.live_art_pending=false;
                    !s.is_locked() && s.route==Route::Current && s.live_scene!=live_preview::Scene::Idle
                });
            }).is_ok();
    }

    fn request_live(&mut self) {
        let operation=if self.live_scene==live_preview::Scene::Idle { Operation::Snapshot }
            else { Operation::LiveSnapshot(self.live_scene) };
        self.request_account(operation);
    }

    fn select_live(&mut self, scene:live_preview::Scene) {
        if self.is_locked() || self.route!=Route::Current { return; }
        mark_qa(2);
        self.live_scene=scene;
        self.recap.clear();
        if scene!=live_preview::Scene::Idle { self.start_live_art(); }
        self.live_recent=false;
        self.live=None;
        self.live_picker=false;
        self.live_selected=None;
        self.live_reorder.clear();
        self.request_live();

    }

    fn set_preview_private(&mut self, value: bool) {
        if self.is_locked() || value == self.accounts.private_mode() {
            return;
        }
        self.accounts.set_private(value);
        self.abyss_report=Default::default();
        self.discord.reset();
        self.recap.clear();
        self.stop_session_task();
        self.totp.clear();
        self.poster.close();
        self.follow_pending=None;
        self.follow_failed=false;
        self.player_profile=None;
        if matches!(self.route,Route::RiotProfile|Route::LeagueProfile|Route::ValorantProfile|Route::TftProfile) { self.route=Route::Accounts; }
        self.riot_profile=Default::default();
        self.lol_profile=Default::default(); self.valorant_profile=Default::default(); self.tft_profile=Default::default();
        self.vault_epoch = self.vault_epoch.wrapping_add(1);
        self.fixture_epoch.store(self.vault_epoch,Ordering::Release);
        self.request_preview_enrollment_cancel();
        self.account_phase = AccountPhase::Idle;
        self.query = TextEdit::new("");
        self.watchlist.reset_editors();
        self.search = SearchPhase::Idle;
        self.live=None;
        self.live_selected=None;
        self.live_reorder.clear();
        if self.route == Route::Current { self.request_live(); }
        if self.route == Route::Settings {
            self.request_account(Operation::Snapshot);
            preview_discord_flow::request(self,preview_discord_native::Request::Read);
        }
        if self.route == Route::Watchlist && !value { self.request_follow(preview_follow::Intent::Read); }
    }

    fn set_preview_locked(&mut self, value: bool) {
        if self.is_locked() == value {
            return;
        }
        // This is a boundary only for the in-process synthetic service.
        // Production must never obtain an unlocked state from a UI flag.
        self.vault_gate.store(value, Ordering::Release);
        self.discord.set_unlocked(!value);
        self.abyss_report=Default::default();
        self.preview_pin = preview_pin::State::default();
        self.updates.close();
        self.stop_session_task();
        self.totp.clear();
        self.window_controls.cancel();
        self.game_mode_menu=false;
        self.recap.clear();
        self.poster.close();
        self.privacy_interval_menu = false;
        self.follow_pending=None;
        self.follow_failed=false;
        self.player_profile=None;
        self.vault_epoch = self.vault_epoch.wrapping_add(1);
        self.fixture_epoch.store(self.vault_epoch,Ordering::Release);
        self.request_preview_enrollment_cancel();
        self.search = SearchPhase::Idle;
        self.query = TextEdit::new("");
        self.watchlist.reset_editors();
        self.accounts.reset_editors();
        self.riot_profile=Default::default();
        self.lol_profile=Default::default(); self.valorant_profile=Default::default(); self.tft_profile=Default::default();
        self.account_phase = AccountPhase::Idle;
        self.snapshot = None;
        self.live=None; self.live_scene=live_preview::Scene::Idle; self.live_selected=None; self.live_reorder.clear(); self.live_picker=false; self.live_recent=false;
        self.route = Route::Accounts;
        if value {
            self.request_account(Operation::LockedStatus);
        } else if self.worker.is_some() && self.account_projection_dirty {
            self.request_account(Operation::Snapshot);
        }
    }

    pub(crate) fn preview_launch_mode(&self)->preview_account_launch::Mode {
        self.app_preferences.mode
    }

    pub(crate) fn request_preview_game_choice(&mut self, req: preview_account_launch::Request) {
        if self.route==Route::Accounts && !self.is_locked() {
            self.request_account(Operation::DemoLaunch(req));
        }
    }

    pub(crate) fn request_preview_sign_out(&mut self, account:usize) {
        if self.route==Route::Accounts && !self.is_locked() && self.accounts.active_fixture()==Some(account) {
            self.request_account(Operation::DemoSignOut(account));
        }
    }

    fn request_riot_profile(&mut self) {
        if self.route != Route::RiotProfile || self.is_locked() || self.accounts.private_mode() { return; }
        self.request_account(Operation::Activity("account-a"));
        if matches!(&self.account_phase, AccountPhase::Failed(job) if job.operation == Operation::Activity("account-a")) {
            self.riot_profile.failed();
        }
    }

    fn request_account(&mut self, operation: Operation) {
        if !operation.allowed(self.is_locked()) || !self.accounts.population().owns(operation)
            || matches!(&self.account_phase, AccountPhase::Pending(job) if job.operation == operation)
        {
            return;
        }
        if matches!(operation,Operation::DemoLaunch(_) | Operation::DemoSignOut(_)) {self.account_projection_dirty=true;}
        self.next_account_id = self.next_account_id.wrapping_add(1);
        let job = AccountJob { id: self.next_account_id, epoch: self.vault_epoch, operation };
        self.account_phase = AccountPhase::Pending(job);
        if self.dispatch(Job::Account(job)).is_err() {
            self.account_phase = AccountPhase::Failed(job);
        }
    }

    fn complete_account(&mut self, job: AccountJob, result: Result<AccountResult, BridgeError>) -> bool {
        if job.epoch != self.vault_epoch
            || !job.operation.allowed(self.is_locked())
            || !matches!(&self.account_phase, AccountPhase::Pending(active) if *active == job)
        {
            return false;
        }
        if let (Operation::DemoActivity(sample),Ok(AccountResult::DemoActivity(value))) = (job.operation, &result) {
            if !preview_report_flow::allowed(self) { return false; }
            if let Some(review)= self.recap.accept(sample,value) {
                self.navigate(Route::ValorantProfile);
                self.valorant_profile.open_abyss_report();
                self.recap.review=Some(review);
                preview_abyss_report::start_art(self);
                preview_report_flow::start_art(self);
            } else if self.recap.waiting() { self.live=None; }
        }
        if self.route == Route::RiotProfile && !self.accounts.private_mode() && job.operation == Operation::Activity("account-a") {
            match &result {
                Ok(AccountResult::Activity { analytics: Some(activity), .. }) => self.riot_profile.install(activity.clone()),
                _ => self.riot_profile.failed(),
            }
        }
        self.account_phase = match result {
            Ok(reply) => {
                if let AccountResult::Snapshot(snapshot) = reply {
                    if snapshot.locked != self.is_locked() {
                        self.account_phase = AccountPhase::Failed(job);
                        return true;
                    }
                    self.app_preferences=snapshot.prefs;
                    if let Some(interval)=preview_privacy_settings::Interval::from_minutes(snapshot.auto_lock_minutes) {
                        self.preview_lock_interval=interval;
                    }
                    self.save_preview_preferences();
                    if let Some(mask)=snapshot.owned_accounts {self.accounts.observed_account_mask(mask);}
                    if let Some(active)=snapshot.active {
                        self.accounts.set_preview_active(active);
                        self.account_projection_dirty=false;
                    }
                    self.snapshot = Some(snapshot);
                }
                if let AccountResult::DemoLaunch(outcome)=reply {
                    if !matches!(job.operation,Operation::DemoLaunch(request) if request.account()==outcome.account()) {
                        self.account_phase=AccountPhase::Failed(job);
                        return true;
                    }
                    if self.route==Route::Accounts && !self.accounts.complete_preview_launch(outcome) {
                        self.account_phase=AccountPhase::Failed(job);
                        return true;
                    }
                    self.account_projection_dirty=self.route!=Route::Accounts;
                }
                if let AccountResult::DemoSignedOut(account)=reply {
                    if self.route==Route::Accounts && !self.accounts.complete_preview_sign_out(account) {
                        self.account_phase=AccountPhase::Failed(job);
                        return true;
                    }
                    self.account_projection_dirty=self.route!=Route::Accounts;
                }
                if let AccountResult::Live(ref game)=reply {
                    if self.route != Route::Current || game.scene != self.live_scene { return false; }
                    if !live_preview::sync_order(&mut self.live_reorder, game) && game.scene==live_preview::Scene::Valorant {
                        self.live_selected=None;
                    }
                    self.live=Some(game.clone());
                }
                AccountPhase::Ready(job, reply)
            },
            Err(error) => {
                self.recover_worker(error);
                AccountPhase::Failed(job)
            }
        };
        true
    }

    fn recover_worker(&mut self, error: BridgeError) {
        if matches!(error, BridgeError::Closed | BridgeError::Unavailable) {
            self.worker = None;
        }
    }

    fn submit_search(&mut self) {
        if self.is_locked() || self.accounts.private_mode() {
            return;
        }
        let text = self.query.text.trim().to_owned();
        if text.is_empty() {
            self.search = SearchPhase::Idle;
            return;
        }
        if matches!(&self.search, SearchPhase::Loading(job) if job.text == text) {
            return;
        }
        self.next_search_id = self.next_search_id.wrapping_add(1);
        let job = Query { id: self.next_search_id, text };
        mark_qa(3);
        self.search = SearchPhase::Loading(job.clone());
        if let Err(failure) = self.dispatch(Job::Search(job.clone())) {
            self.recover_worker(failure);
            self.search = SearchPhase::Failed(job, failure);
        }
    }

    pub(crate) fn open_player_preview(&mut self, name:&str) {
        let name=name.trim();
        if self.is_locked() || self.accounts.private_mode() || name.is_empty()
            || name.chars().count()>128 || name.chars().any(char::is_control) { return; }
        self.player_profile_serial=self.player_profile_serial.wrapping_add(1);
        let previous=self.player_profile.take();
        let popup=player_preview::PlayerPreview::new(
            Query {id:self.player_profile_serial,text:name.into()},self.vault_epoch,previous);
        let request=popup.request();
        self.player_profile=Some(popup);
        if let Err(failure)=self.dispatch(Job::Profile(request)) {
            self.recover_worker(failure);
            if let Some(popup)=&mut self.player_profile {popup.fail();}
        }
    }

    fn complete_profile(&mut self, request:player_preview::Request, result:Result<Vec<demo_search::SearchHit>,BridgeError>)->bool {
        if self.is_locked() || self.accounts.private_mode() || request.epoch!=self.vault_epoch { return false; }
        self.player_profile.as_mut().is_some_and(|p|p.apply(&request,result))
    }

    fn request_follow(&mut self, intent: preview_follow::Intent) {
        if self.is_locked() || self.accounts.private_mode() || self.follow_pending.is_some() { return; }
        self.follow_failed=false;
        self.follow_serial=self.follow_serial.wrapping_add(1);
        let ticket=preview_follow::Ticket { serial:self.follow_serial, epoch:self.vault_epoch, intent };
        self.follow_pending=Some(ticket);
        if self.dispatch(Job::Follow(ticket)).is_err() {
            self.follow_pending=None;
            self.follow_failed=true;
        }
    }

    fn complete_follow(&mut self, ticket:preview_follow::Ticket, result:Result<Vec<usize>,BridgeError>)->bool {
        if self.is_locked() || self.accounts.private_mode() || ticket.epoch!=self.vault_epoch || self.follow_pending!=Some(ticket) {
            return false;
        }
        self.follow_pending=None;
        match result {
            Ok(followed) => self.watchlist.replace_followed(&followed),
            Err(error) => { self.recover_worker(error); self.follow_failed=true; }
        }
        matches!(self.route, Route::Search|Route::Watchlist)
    }

    fn dispatch(&mut self, job: Job) -> Result<(), BridgeError> {
        if self.worker.is_none() {
            let handle = self.app_handle.clone().ok_or(BridgeError::Unavailable)?;
            let gate = Arc::clone(&self.vault_gate);
            self.worker = Some(DemoWorker::start(gate, self.follow_peer.clone(), self.fixture_epoch.clone(), self.totp.host.clone(), demo_search::FixtureBoot {
                preferences:self.app_preferences,
                auto_lock:self.preview_lock_interval,
                population:self.accounts.population(),
                recap:self.recap_fixture,
            }, move |result| {
                handle.update_if(move |shell, tx| match result {
                    Completion::Search(job, outcome) => shell.complete_search(job, outcome),
                    Completion::Edit(job,reply)=>shell.complete_preview_editor(job,reply,tx),
                    Completion::Profile(job, outcome) => shell.complete_profile(job,outcome),
                    Completion::Follow(job, outcome) => shell.complete_follow(job,outcome),
                    Completion::Account(job, outcome) => shell.complete_account(job, outcome),
                    Completion::Enroll(ticket, outcome) => {
                        let origin=shell.accounts.enrollment_focus();
                        let dirty=shell.complete_preview_enrollment(ticket,outcome);
                        if dirty && shell.route==Route::Accounts && !shell.is_locked() && !shell.accounts.private_mode()
                            && matches!(shell.enrollment.phase(), preview_account_enrollment::Phase::Idle)
                            && let Some(key)=origin
                        {tx.focus_when_shown(if shell.accounts.in_preview_enrolled_details() {"accounts-back"} else {key},true);}
                        dirty
                    },
                    Completion::EnrollCancel(ticket,outcome)=>shell.complete_preview_enrollment_cancel(ticket,outcome),
                    Completion::SessionTask(task,outcome)=>shell.complete_preview_session_task(task,outcome,tx),
                    Completion::CopyTotp(ticket,outcome)=>shell.complete_preview_copy_totp(ticket,outcome),
                });
            })?);
        }
        self.worker.as_ref().ok_or(BridgeError::Unavailable)?.submit(job)
    }

    fn complete_search(&mut self, job: Query, result: Result<Vec<SearchHit>, BridgeError>) -> bool {
        if self.is_locked() || self.accounts.private_mode() || self.query.text.trim() != job.text
            || !matches!(&self.search, SearchPhase::Loading(active) if active.id == job.id)
        {
            return false;
        }
        mark_qa(4);
        self.search = match result {
            Ok(hits) => SearchPhase::Ready(job, hits),
            Err(error) => {
                self.recover_worker(error);
                SearchPhase::Failed(job, error)
            }
        };
        true
    }
}

fn main() { preview_boot::launch(); }
