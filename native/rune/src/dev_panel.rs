use super::{Intent, Locale, Page, ReadSurface, action, body, subdued};
use crate::{
    native_account_grid::artwork,
    native_lucide::{Glyph as G, icon},
    native_portrait_catalog::{self, Game, Id},
    native_ui::{action_chrome, selected_action_chrome},
    product_account_card::{AccountCard, FavoriteAppearance},
    product_bridge::{AccountReadiness, MatchGame, dev::Action},
    product_game_launch::LaunchGame,
    theme as t,
};
use rune::{Color, El, TextEdit, Tx, col, el, row, text, tok::TextStyle};
use std::time::{Duration, Instant};
#[path = "account_game_choice_view.rs"]
mod chooser;
#[path = "workspace_game_controls.rs"]
mod game_controls;
#[path = "profile_editor_view.rs"]
mod profile;
pub(super) use profile::profile_completed;

const GAMES: [(&str, &str); 3] = [
    ("VALORANT", "VALORANT"),
    ("LoL", "League of Legends"),
    ("TFT", "Teamfight Tactics"),
];
const MARKS: [MatchGame; 3] = [MatchGame::Valorant, MatchGame::League, MatchGame::Tft];
const PORTRAITS_PER_PAGE: usize = 18;
#[derive(Default, PartialEq)]
enum Dialog {
    #[default]
    None,
    Menu,
    Favorite,
    #[cfg(feature = "daily")]
    Actions,
    #[cfg(feature = "daily")]
    Qr,
    SignIn,
    Edit,
    Pick,
    Choose,
    ChooseActive,
    Logout,
    Mfa,
    Remove,
}
#[derive(Default)]
pub(super) struct Panel {
    dialog: Dialog,
    pub(super) index: Option<usize>,
    pub(super) collection_draft: super::collections::Draft,
    profile_save: profile::SaveState,
    confirm_tool: Option<profile::Tool>,
    equipped: Option<Game>,
    pub(super) return_watchlist: bool,
    pub(super) api_key: Option<TextEdit>,
    alias: TextEdit,
    filter: TextEdit,
    icon: Option<Option<Id>>,
    favorite: usize,
    page: usize,
    #[cfg(feature = "daily")]
    pub(super) lock_poll: bool,
    #[cfg(feature = "daily")]
    pub(super) lock_dialog: Option<super::locked_controls::Dialog>,
    #[cfg(feature = "daily")]
    pub(super) lock_confirm_pending: bool,
    pub(super) last_poll: Option<Instant>,
    #[cfg(feature = "daily")]
    pub(super) live_expired: bool,
    pub(super) hovered: Option<usize>,
    // Receipt-local account index and game slot, never a cached player label.
    pub(super) rank_tip: Option<(usize, usize)>,
    pub(super) language_open: bool,
    pub(super) pin_help: bool,
    pending: Option<usize>,
}
impl Panel {
    pub(super) fn clear_grid_hover(&mut self) {
        self.hovered = None;
        self.rank_tip = None;
    }

    pub(super) fn dismiss(&mut self) {
        let pending = self.pending;
        *self = Self {
            pending,
            ..Self::default()
        };
    }
    pub(super) fn connecting(&self, index: usize) -> bool {
        self.pending == Some(index)
    }
    fn matches(&self) -> Vec<Id> {
        let q = self.filter.text.trim().to_lowercase();
        native_portrait_catalog::entries()
            .iter()
            .filter(|e| e.names.iter().any(|name| name.to_lowercase().contains(&q)))
            .filter_map(|e| Id::resolve(e.game, e.id))
            .collect()
    }
    pub(super) fn images(&self) -> Vec<Id> {
        let mut images = Vec::new();
        if self.dialog == Dialog::Pick {
            let ids = self.matches();
            images.extend(
                ids.chunks(PORTRAITS_PER_PAGE)
                    .nth(self.page)
                    .or_else(|| ids.chunks(PORTRAITS_PER_PAGE).next())
                    .unwrap_or_default(),
            );
        }
        if let Some(Some(id)) = self.icon {
            images.push(id);
        }
        images
    }
}
fn back_to_accounts(s: &mut ReadSurface) {
    for _ in 0..3 {
        if s.reader.page() == Page::Accounts || !s.reader.act(Intent::Back) {
            break;
        }
    }
}
impl ReadSurface {
    pub(super) fn send_dev(&mut self, action: Action) {
        if self.reader.loading() {
            return;
        }
        if !matches!(
            action,
            Action::ApiKey(_)
                | Action::Preference(..)
                | Action::Timeout(_)
                | Action::Motion(_)
                | Action::Mode(_)
                | Action::DefaultGame(_)
                | Action::LaunchActive(..)
                | Action::RefreshAccount(_)
                | Action::Poll
        ) {
            back_to_accounts(self);
        }
        let target = match &action {
            #[cfg(feature = "daily")]
            Action::Qr(i, _) => Some(*i),
            Action::CopyCode(i)
            | Action::EnableMfa(i)
            | Action::Local(Some(i))
            | Action::Connect(i)
            | Action::Browser(i)
            | Action::Launch(i, _)
            | Action::LaunchActive(i, _)
            | Action::SignOut(i, _) => Some(*i),
            _ => None,
        };
        let follow = matches!(action, Action::Follow(..));
        if self.reader.dev_action(action) {
            self.dev.dismiss();
            self.dev.pending = target;
            self.dev.return_watchlist = follow;
            self.dispatch_if_bound();
        }
    }
    #[cfg(feature = "daily")]
    pub(crate) fn connect_recent(&mut self, token: &str) -> bool {
        if self.dev.dialog != Dialog::None
            || super::collections::modal_open(self)
            || self.reader.loading()
            || self.reader.dev_busy()
            || self.reader.aliases()
            || !self.reader.can_lock()
        {
            return false;
        }
        let Some(index) = self
            .reader
            .desktop()
            .and_then(|d| d.recent.iter().find(|(_, t, _)| t == token))
            .map(|v| v.0)
        else {
            return false;
        };
        self.send_dev(Action::Connect(index));
        true
    }

    pub(crate) fn poll_dev(&mut self) -> bool {
        // Request a redraw even when a slow operation or dialog defers
        // polling. A player list from a previous page must expire on time.
        #[cfg(feature = "daily")]
        let invalidate = {
            let expired = self.reader.live_expired();
            let changed = expired && !self.dev.live_expired;
            self.dev.live_expired = expired;
            if changed { self.live_interaction.clear(); }
            changed
        };
        #[cfg(not(feature = "daily"))]
        let invalidate = false;
        self.poll_dev_at(Instant::now()) || invalidate
    }

    pub(crate) fn poll_dev_at(&mut self, now: Instant) -> bool {
        #[cfg(feature = "daily")]
        if self.dev.lock_dialog.is_some() {
            return false;
        }
        if self.recap_open || self.share_open {
            return false;
        }
        if (super::collections::modal_open(self) || self.palette.is_open() || self.release_notes_open)
            && !self.reader.dev_busy() {
            return false;
        }
        if (self.dev.dialog != Dialog::None
            && !self.reader.dev_busy()
            && self.dev.dialog != Dialog::Pick)
            || self.reader.loading()
        {
            return false;
        }
        #[cfg(feature = "daily")]
        if self.reader.is_dev_read_only()
            && self.reader.page() == Page::Locked(crate::product_bridge::PinMode::Unlock)
            && self.reader.dev_status() != "current_pin" && self.reader.can_unlock()
        {
            let interval = if self.reader.lock_preview.as_ref().is_some_and(|p| p.busy) {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(1)
            };
            if self.dev.last_poll.is_none_or(|t| now.duration_since(t) >= interval)
                && self.reader.act(Intent::LockedStatus)
            {
                self.dev.last_poll = Some(now);
                self.dev.lock_poll = true;
                self.dispatch_if_bound();
            }
            return false;
        }
        let fast = self.reader.dev_busy() || self.reader.dev_status() == "detecting";
        let discord = self.reader.page() == Page::Settings
            && self.settings_section == super::settings_view::Section::Discord;
        #[cfg(feature = "daily")]
        let checking = self.reader.page() == Page::Settings
            && self.settings_section == super::settings_view::Section::Updates
            && self.reader.desktop().is_some_and(|d| d.update == crate::product_bridge::dev::Update::Checking);
        #[cfg(not(feature = "daily"))]
        let checking = false;
        let live = self.reader.page() == Page::Live
            || discord
            || checking
            || self
                .reader
                .game_launch_progress()
                .is_some_and(|p| p.phase == crate::product_game_launch::LaunchPhase::Waiting);
        if !fast && !live && self.reader.page() != Page::Accounts {
            return false;
        }
        let every = if self.dev.dialog == Dialog::Pick {
            1500
        } else if fast {
            300
        } else if checking {
            700
        } else if discord {
            5000
        } else if live {
            1800
        } else {
            4000
        };
        if !fast
            && self
                .dev
                .last_poll
                .is_some_and(|t| now.duration_since(t) < Duration::from_millis(every))
        {
            return false;
        }
        if self.reader.dev_action(Action::Poll) {
            self.dev.last_poll = Some(now);
            self.dispatch_if_bound();
        }
        false
    }
}
fn close(s: &mut ReadSurface, _: &mut Tx) {
    s.dev.dismiss();
}
pub(super) fn compact(key: impl Into<String>, label: &str, glyph: G) -> El {
    action_chrome()
        .key(key.into())
        .label(label.to_owned())
        .help(label.to_owned())
        .size(34., 34.)
        .radius(10.)
        .px(0.)
        .fill(t::card())
        .border(1., t::edge())
        .hover_fill(t::muted())
        .child(icon(glyph, 16., t::primary()))
}
fn control(key: impl Into<String>, label: &'static str) -> El {
    action_chrome()
        .key(key.into())
        .label(label)
        .h(34.)
        .child(body(label))
}
pub(super) fn library_actions(s: &ReadSurface) -> El {
    let l = s.locale;
    let add = l.text(["Add account", "Ajouter un compte", "계정 추가"]);
    let refresh = l.text(["Refresh statistics", "Actualiser les statistiques", "통계 새로 고침"]);
    row().gap(8.)
        .child(compact("dev-refresh", refresh, G::RefreshCw)
            .aria_disabled(s.reader.dev_busy() || s.reader.loading())
            .on_press(|s: &mut ReadSurface| {
                if !s.reader.dev_busy() { s.send_dev(Action::Refresh); }
            }))
        .child(action("dev-add", add)
        .help(add)
        .size(34., 34.)
        .px(0.)
        .radius(12.)
        .fill(t::accent())
        .hover_fill(t::primary())
        .child(icon(G::Plus, 18., t::body()))
        .on_press(|s: &mut ReadSurface| sign_in(s, None)))
}

pub(super) fn sign_in(s: &mut ReadSurface, index: Option<usize>) {
    if s.reader.dev_busy() || s.reader.loading() {
        return;
    }
    // A recognized client account cannot add a new identity. Reconnection
    // still offers both sources, bound to the selected account.
    if index.is_none()
        && (s.reader.dev_account(None).is_some()
            || s.reader.desktop().is_some_and(|d| d.riot_signed_out))
    {
        s.send_dev(Action::Add);
        return;
    }
    s.dev = Panel {
        dialog: Dialog::SignIn,
        index,
        ..Default::default()
    };
}
#[cfg(feature = "daily")]
pub(super) fn modal_open(s: &ReadSurface) -> bool {
    s.dev.dialog != Dialog::None || s.dev.lock_dialog.is_some()
}

fn sign_in_options(s: &ReadSurface) -> El {
    let index = s.dev.index;
    let l = s.locale;
    let title = if index.is_some() {
        l.text(["Reconnect", "Reconnexion", "다시 연결"])
    } else {
        l.text(["Add account", "Ajouter un compte", "계정 추가"])
    };
    let hint = index
        .and_then(|i| s.reader.dev_account(Some(i)))
        .and_then(|(_, card, _)| card.riot)
        .map(|name| match l {
            Locale::En => format!("Sign in as {name} in the Riot Client, then save the session here."),
            Locale::Fr => format!("Connecte-toi à {name} dans le client Riot, puis enregistre la session ici."),
            Locale::Ko => format!("라이엇 클라이언트에 {name} 계정으로 로그인한 후 여기에서 세션을 저장하세요."),
        })
        .unwrap_or_else(|| {
            l.text([
                "Sign in to the Riot Client, then save the active account here.",
                "Connecte-toi dans le client Riot, puis enregistre le compte actif ici.",
                "라이엇 클라이언트에 로그인한 후 여기에서 현재 계정을 저장하세요.",
            ]).into()
        });
    layer(
        title,
        col()
            .w(416.)
            .child(body(title))
            .child(subdued(hint).wrap())
            .child(
                control("dev-local", l.text(["Save from Riot Client", "Enregistrer depuis le client Riot", "라이엇 클라이언트에서 저장"]))
                    .on_press(move |s: &mut ReadSurface| s.send_dev(Action::Local(index))),
            )
            .child(
                control("dev-browser", l.text(["Sign in with browser", "Connexion dans le navigateur", "브라우저에서 로그인"])).on_press(
                    move |s: &mut ReadSurface| {
                        s.send_dev(index.map_or(Action::Add, Action::Browser))
                    },
                ),
            )
            .child(control("dev-close-signin", l.text(["Cancel", "Annuler", "취소"])).on_press(close)),
    )
}
pub(super) fn profile_action(s: &ReadSurface, i: usize, active: bool) -> El {
    control(
        "dev-profile-start",
        if active { s.locale.text(["Start", "Démarrer", "시작"]) }
        else { s.locale.text(["Use", "Utiliser", "사용"]) },
    )
    .aria_disabled(s.reader.dev_busy() || s.reader.loading())
    .on_press(move |s: &mut ReadSurface| activate(s, i))
}
fn game_slot(game: LaunchGame) -> usize {
    match game {
        LaunchGame::Valorant => 0,
        LaunchGame::League => 1,
        LaunchGame::Tft => 2,
    }
}
pub(super) fn tools(s: &ReadSurface, width: f32) -> El {
    let mut line = row().gap(10.).center_y().min_w(0.);
    use crate::product_bridge::dev::{self, ADDED, CONNECTED, LAUNCHED, RENEWED};
    let status = s.reader.dev_status();
    if matches!(status, CONNECTED | RENEWED | ADDED | LAUNCHED) {
        const APPROVED: &[rune::Beat] = &[
            rune::Beat::new(0.).scale(0.7).opacity(0.),
            rune::Beat::new(0.32),
        ];
        line = line.child(
            icon(G::CircleCheck, 20., Color::srgb(0x9bd5b2))
                .key("dev-approved")
                .sequence(rune::Sequence::new(APPROVED))
                .a11y_hidden(),
        );
    }
    let msg = s.locale.text(dev::message(status));
    if !msg.is_empty() && status != "detecting" {
        line = line.child(
            subdued(msg)
                .truncate_fade()
                .max_w((width - 780.).clamp(72., 340.))
                .help(msg)
                .role("status"),
        );
    }
    if s.reader.dev_busy() {
        line = line.child(
            control("dev-cancel", s.locale.text(["Cancel", "Annuler", "취소"]))
                .on_press(|s: &mut ReadSurface| s.send_dev(Action::Cancel)),
        );
    }
    line.child(game_controls::view(s, width))
}
fn favorite(card: &AccountCard) -> usize {
    match card.appearance.favorite {
        FavoriteAppearance::Game(MatchGame::Valorant) => 1,
        FavoriteAppearance::Game(MatchGame::League) => 2,
        FavoriteAppearance::Game(MatchGame::Tft) => 3,
        FavoriteAppearance::Ask => 4,
        _ => 0,
    }
}
pub(super) fn edit(s: &mut ReadSurface, i: usize) {
    if s.reader.dev_busy() || s.reader.loading() {
        return;
    }
    if s.reader.aliases() {
        return;
    }
    if let Some((_, card, _)) = s.reader.dev_account(Some(i)) {
        if s.reader.page() != Page::Accounts {
            back_to_accounts(s);
        }
        s.dev = Panel {
            dialog: Dialog::Edit,
            index: Some(i),
            alias: TextEdit::new(card.alias.as_deref().unwrap_or("")),
            favorite: favorite(&card),
            collection_draft: super::collections::Draft::new(s, Some(i)),
            ..Panel::default()
        };
    }
}
fn choose(s: &mut ReadSurface, i: usize) {
    if s.reader.dev_busy() || s.reader.loading() {
        return;
    }
    s.dev = Panel {
        dialog: Dialog::Choose,
        index: Some(i),
        ..Panel::default()
    };
}
pub(super) fn activate(s: &mut ReadSurface, i: usize) {
    if s.reader.dev_busy() || s.reader.loading() {
        return;
    }
    if s.reader.page() == Page::History {
        back_to_accounts(s);
    }
    let Some((_, card, active)) = s.reader.dev_account(Some(i)) else {
        return;
    };
    let pref = favorite(&card);
    if pref == 4 || s.reader.dev_ask() {
        choose(s, i);
    } else if active {
        let slot = if pref == 0 {
            s.reader.dev_game().map(game_slot)
        } else {
            Some(pref - 1)
        };
        if let Some(n) = slot {
            s.send_dev(Action::Launch(i, GAMES[n].1))
        } else {
            choose(s, i)
        }
    } else {
        s.send_dev(Action::Connect(i));
    }
}
pub(super) fn tag(card: Option<&AccountCard>) -> El {
    let mut line = row().h(18.).gap(8.).center_y();
    if let Some(c) = card {
        if let Some((_, tag)) = c.riot.as_ref().and_then(|v| v.split_once('#')) {
            line = line.child(subdued(format!("#{tag}")));
        }
        if let Some(r) = &c.region {
            line = line.child(subdued(r).px(6.).fill(t::muted()).radius(5.));
        }
    }
    line
}
pub(super) fn progress(i: usize) -> El {
    const SPIN: &[rune::Beat] = &[
        rune::Beat::new(0.),
        rune::Beat::new(0.95)
            .rotate(std::f32::consts::TAU)
            .easing(rune::Easing::LINEAR),
    ];
    icon(G::RefreshCw, 16., t::body())
        .key(format!("dev-progress-{i}"))
        .sequence(rune::Sequence::new(SPIN).repeating().fps(30.))
}

pub(super) fn start(
    s: &ReadSurface,
    i: usize,
    active: bool,
    carousel: bool,
    state: Option<AccountReadiness>,
) -> El {
    let busy = s.reader.dev_busy();
    let label = if busy && s.dev.pending == Some(i) {
        s.locale.text(["Working…", "En cours…", "진행 중…"])
    } else if active {
        s.locale.text(["Launch", "Démarrer", "시작"])
    } else if state == Some(AccountReadiness::ReusableSession) {
        s.locale.text(["Use", "Utiliser", "사용"])
    } else {
        s.locale.text(["Connect", "Connecter", "연결"])
    };
    let mut start = action_chrome()
        .key(format!("dev-connect-{i}"))
        .aria_disabled(busy)
        .label(label)
        .w_full()
        .h(if carousel { 24. } else { 34. })
        .radius(12.)
        .fill(if carousel { t::accent() } else { t::primary() })
        .hover_fill(t::accent())
        .gap(6.)
        .on_press(move |s: &mut ReadSurface| activate(s, i));
    if busy && s.dev.connecting(i) {
        start = start.child(progress(i));
    } else if active {
        start = start.child(icon(G::Play, 16., t::body()));
    }
    start.child(text(label).font(TextStyle::new(13., 650.)).color(t::body()))
}
pub(super) fn controls(
    s: &ReadSurface,
    i: usize,
    active: bool,
    carousel: bool,
    state: Option<AccountReadiness>,
) -> El {
    let mut stack = col()
        .min_w(0.)
        .grow(1.)
        .gap(4.)
        .child(start(s, i, active, carousel, state));
    if active {
        let red = Color::srgb(0xff7081);
        let label = s.locale.text(["Sign out", "Se déconnecter", "로그아웃"]);
        stack = stack.child(
            action_chrome()
                .key(format!("dev-signout-{i}"))
                .label(label)
                .w_full()
                .h(32.)
                .fill(Color::TRANSPARENT)
                .gap(6.)
                .child(icon(G::LogOut, 14., red))
                .child(
                    text(label)
                        .font(TextStyle::new(12., 500.))
                        .color(red),
                )
                .on_press(move |s: &mut ReadSurface| logout(s, i)),
        );
    }
    let size = if carousel { 44. } else { 34. };
    let controls = row()
        .w_full()
        .max_w(if carousel { 310. } else { 204. })
        .gap(8.)
        .center_y()
        .child(stack);
    if s.reader.aliases() { return controls; }
    let controls = controls.child(
            compact(format!("dev-manage-{i}"), s.locale.text(["Edit profile", "Modifier le profil", "프로필 편집"]), G::Pencil)
                .size(size, size)
                .on_press(move |s: &mut ReadSurface| edit(s, i)),
        );
    #[cfg(feature = "daily")]
    let controls = controls.child(more(s.locale, i).size(size, size));
    controls
}

#[cfg(feature = "daily")]
pub(super) fn more(l: Locale, i: usize) -> El {
    compact(format!("daily-actions-{i}"), l.text(["Account actions", "Actions du compte", "계정 작업"]), G::Ellipsis)
        .on_press(move |s: &mut ReadSurface| {
            if s.reader.loading() || s.reader.dev_busy() || s.reader.aliases() {return;}
            s.dev = Panel {dialog: Dialog::Actions, index: Some(i), ..Panel::default()};
        })
}

#[cfg(feature = "daily")]
fn account_actions(locale: Locale, i: usize, card: &AccountCard, title: &str, active: bool) -> El {
    let item = |key, label, glyph, color| {
        action_chrome().key(key).label(label).w_full().h(40.).radius(10.).px(12.)
            .fill(t::card()).hover_fill(t::muted()).gap(10.)
            .child(icon(glyph,17.,color)).child(body(label).color(color)).child(el().grow(1.))
    };
    let auth = if card.authenticator_available {
        item("daily-copy-code", locale.text(["Copy one-time code", "Copier le code OTP", "일회용 코드 복사"]), G::Copy, t::primary())
            .on_press(move |s:&mut ReadSurface| s.send_dev(Action::CopyCode(i)))
    } else {
        item("daily-mfa", locale.text(["Enable Riot MFA", "Activer la MFA Riot", "Riot 다단계 인증 활성화"]), G::ShieldCheck, t::primary())
            .on_press(|s:&mut ReadSurface| s.dev.dialog = Dialog::Mfa)
    };
    let mut actions = col().w(364.).key("daily-actions")
        .child(row().w_full().center_y().gap(8.)
            .child(body(title.to_owned()).grow(1.).min_w(0.).truncate())
            .child(compact("daily-actions-close",locale.text(["Close", "Fermer", "닫기"]),G::X).on_press(close)))
        .child(item("daily-qr", locale.text(["Scan a Riot QR code", "Scanner un QR code Riot", "Riot QR 코드 스캔"]), G::QrCode, t::primary())
            .on_press(|s:&mut ReadSurface| s.dev.dialog = Dialog::Qr))
        .child(auth)
        .child(item("daily-manage-riot", locale.text(["Manage Riot account", "Gérer le compte Riot", "Riot 계정 관리"]), G::ExternalLink, t::primary())
            .on_press(move |s:&mut ReadSurface| s.send_dev(Action::Manage(i))))
        .child(item("daily-reauth",locale.text(["Reconnect", "Reconnexion", "다시 연결"]),G::RefreshCw,t::primary())
            .on_press(move |s:&mut ReadSurface| sign_in(s, Some(i))));
    if active {
        let label = locale.text(["Sign out", "Se déconnecter", "로그아웃"]);
        actions = actions.child(item("daily-signout", label, G::LogOut, t::primary())
            .on_press(move |s: &mut ReadSurface| logout(s, i)));
    }
    layer(locale.text(["Account actions", "Actions du compte", "계정 작업"]), actions
        .child(item("daily-remove", locale.text(REMOVE_LABEL), G::Trash2, Color::srgb(0xff8190))
            .on_press(|s:&mut ReadSurface| s.dev.dialog = Dialog::Remove)))
}

#[cfg(feature = "daily")]
fn qr_dialog(l: Locale, i: usize, title: &str) -> El {
    let paste = move |s:&mut ReadSurface| {
        if s.dev.dialog == Dialog::Qr && s.dev.index == Some(i) && !s.reader.aliases() {
            s.send_dev(Action::Qr(i, None));
        }
    };
    let heading = match l {
        Locale::En => format!("Sign in as {title} with a QR code"),
        Locale::Fr => format!("Connecter {title} par QR code"),
        Locale::Ko => format!("QR 코드로 {title} 로그인"),
    };
    layer(l.text(["Scan a Riot QR code", "Scanner un QR code Riot", "Riot QR 코드 스캔"]), col().w(410.).key("daily-qr-prompt")
        .child(body(heading).wrap())
        .child(subdued(l.text([
            "Use only the sign-in code shown in your own Riot Client. Rune reads the image on this device and starts sign-in immediately.",
            "Utilise uniquement le QR de connexion affiché sur ton propre client Riot. L’image sera lue localement et la connexion sera lancée aussitôt.",
            "본인의 라이엇 클라이언트에 표시된 로그인 QR 코드만 사용하세요. 이 기기에서 이미지를 읽는 즉시 로그인이 시작됩니다.",
        ])).wrap())
        .child(control("daily-qr-paste",l.text(["Paste image from clipboard", "Coller l’image du presse-papiers", "클립보드에서 이미지 붙여넣기"])).on_press(paste))
        .child(control("daily-qr-file",l.text(["Choose an image", "Choisir une image", "이미지 선택"])).on_press(move |_:&mut ReadSurface, tx:&mut Tx| {
            let options = rune::FileDialogOptions {title:l.text(["Choose the Riot sign-in QR code", "Choisir le QR de connexion Riot", "Riot 로그인 QR 코드 선택"]).into(), ..Default::default()}
                .filter(l.text(["Images", "Images", "이미지"]), &["png","jpg","jpeg","bmp","webp"]).add_to_recent(false);
            tx.open_file(options, move |s:&mut ReadSurface,result,_| {
                if s.dev.dialog == Dialog::Qr && s.dev.index == Some(i) && !s.reader.aliases()
                    && let Ok(Some(path)) = result && let Some(name) = path.to_str() {
                    s.send_dev(Action::Qr(i,Some(name.to_owned())));
                }
            });
        }))
        .child(control("daily-qr-cancel",l.text(["Cancel", "Annuler", "취소"])).on_press(close))
        .on_key(move |s:&mut ReadSurface,ev:&rune::KeyEvent,_:&mut Tx|{
            if ev.mods.ctrl && matches!(&ev.key, rune::Key::Text(key) if key.eq_ignore_ascii_case("v")) {
                paste(s);
                return true;
            }
            false
        }))
}

pub(super) fn logout(s: &mut ReadSurface, i: usize) {
    s.dev = Panel {
        dialog: Dialog::Logout,
        index: Some(i),
        ..Panel::default()
    };
}
pub(super) fn account_menu(s: &ReadSurface, compact: bool) -> El {
    let current = s.reader.dev_account(None);
    let name = current
        .as_ref()
        .and_then(|(index,c,_)| if s.reader.aliases() {
            Some(super::private_account_name(s.locale,*index))
        } else {
            c.riot.as_deref().or(c.title()).map(str::to_owned)
        })
        .unwrap_or_else(||"Riot Client".to_owned());
    let label=s.locale.text(["Account menu", "Menu du compte", "계정 메뉴"]);
    let collapsed = !compact && s.workspace_collapsed;
    let open = s.locale.text(["Open profile", "Ouvrir le profil", "프로필 열기"]);
    let mut profile = action("dev-active-profile", open)
        .label(format!("{open}, {name}")).help(name.clone())
        .gap(9.).px(if compact || collapsed {0.} else {10.})
        .min_w(0.).radius(12.).fill(t::surface()).hover_fill(t::muted())
        .child(picture(current.as_ref().filter(|_|!s.reader.aliases())
                .and_then(|(_, c, _)| s.portraits.account(c)),26.));
    if current.is_some() {
        profile = profile.on_press(super::workspace_view::active_profile);
    } else {
        profile = profile.label(label).on_press(|s: &mut ReadSurface| s.dev.dialog = Dialog::Menu);
    }
    let menu = action("dev-account-menu",label).help(label).px(0.)
        .fill(t::surface()).hover_fill(t::muted()).radius(9.)
        .child(icon(G::ChevronUp, 15., t::secondary()))
        .on_press(|s: &mut ReadSurface| s.dev.dialog = Dialog::Menu);
    if compact {return row().center_y().child(profile.size(34.,34.)).child(menu.size(26.,34.));}
    if collapsed {return col().items_center().child(profile.size(44.,38.)).child(menu.size(44.,24.));}
    profile = profile.grow(1.).h(54.).child(
        col().grow(1.).min_w(0.)
            .child(subdued(if current.is_some() {
                s.locale.text(["Online", "En ligne", "온라인"])
            } else {
                s.locale.text(["No active account", "Aucun compte actif", "활성 계정 없음"])
            }))
            .child(body(name).truncate_fade()));
    row().w_full().h(60.).px(3.).radius(16.).center_y()
        .fill(t::surface()).border(1.,t::edge())
        .child(profile).child(el().w(1.).h(26.).fill(t::edge()))
        .child(menu.size(34.,44.))

}
fn avatar(s: &ReadSurface, id: Option<Id>, side: f32) -> El {
    picture(id.and_then(|id| s.portraits.get(id)), side)
}
fn picture(image: Option<&rune::Image>, side: f32) -> El {
    let frame = el()
        .size(side, side)
        .clip_rounded(side * 0.2)
        .center()
        .fill(t::card());
    if let Some(pic) = image {
        frame.pixels_fit(pic.pixels(), rune::SurfaceFit::Fit)
    } else {
        frame.child(icon(G::UserRound, side * 0.5, t::secondary()))
    }
}
pub(super) fn arrival() -> rune::Transition {
    rune::Transition::offset(0., 8.).combined(rune::Transition::opacity())
}

fn layer(title: &str, content: El) -> El {
    col()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::srgba(0x00000080))
        .child(
            content
                .transition(arrival())
                .role("dialog")
                .label(title.to_owned())
                .modal_tx(true, close)
                .fill(t::surface())
                .radius(24.)
                .border(1., t::edge())
                .px(22.)
                .py(20.)
                .gap(12.),
        )
}
fn menu(s: &ReadSurface) -> El {
    let l = s.locale;
    let mut items = col()
        .transition(arrival())
        .w(224.)
        .gap(5.)
        .px(10.)
        .py(10.)
        .fill(t::surface())
        .radius(18.)
        .border(1., t::edge())
        .role("dialog")
        .label(l.text(["Active account", "Compte actif", "활성 계정"]))
        .modal_tx(true, close);
    if let Some((i, _, _)) = s.reader.dev_account(None) {
        items = items
            .child(
                control("dev-play", l.text(["Launch game", "Démarrer un jeu", "게임 시작"]))
                    .on_press(move |s: &mut ReadSurface| choose(s, i)),
            );
        if !s.reader.aliases() {
            items = items.child(
                control("dev-menu-edit", l.text(["Edit profile", "Modifier le profil", "프로필 편집"]))
                    .on_press(move |s: &mut ReadSurface| edit(s, i)),
            );
        }
        items = items.child(
                control("dev-menu-out", l.text(["Sign out", "Se déconnecter", "로그아웃"]))
                    .on_press(move |s: &mut ReadSurface| logout(s, i)),
            );
    }
    #[cfg(feature = "daily")]
    if !s.reader.dev_busy() {
        items = items.child(
            control("daily-change-pin", l.text(["Change Rune PIN", "Changer le code Rune", "Rune PIN 변경"]))
                .on_press(|s: &mut ReadSurface| s.send_dev(Action::ChangePin)),
        );
    }
    items = items
        .child(
            control("product-lock-vault", l.text(["Lock vault", "Verrouiller le coffre", "보관함 잠금"]))
                .on_press(|s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, Intent::LockVault)),
        )
        .child(control("dev-menu-close", l.text(["Close", "Fermer", "닫기"])).on_press(close));
    if rune::memo::layout_with("dev-account-menu",|r| r[1] < 76.).unwrap_or(false) {
        return col().absolute(0.,0.).w_full().h_full().items_end().pt(70.).pr(18.).child(items);
    }
    col()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .justify_end()
        .pl(12.)
        .pb(24.)
        .child(items)
}
const REMOVE_LABEL: [&str; 3] = ["Remove from Peaks", "Retirer de Peaks", "Peaks에서 삭제"];

fn remove_dialog(locale: Locale, i: usize, title: &str, has_authenticator: bool) -> El {
    let question = match locale {
        Locale::En => format!("Remove {title} from Peaks?"),
        Locale::Fr => format!("Retirer {title} de Peaks ?"),
        Locale::Ko => format!("Peaks에서 {title} 계정을 삭제할까요?"),
    };
    let notice = |glyph, color, labels| {
        row().w_full().gap(10.).center_y()
            .child(icon(glyph, 16., color))
            .child(subdued(locale.text(labels)).min_w(0.).grow(1.).wrap())
    };
    let mut details = col().w_full().gap(10.)
        .child(notice(G::Database, t::secondary(), [
            "Local account data will be deleted.",
            "Les données locales du compte seront supprimées.",
            "이 기기에 저장된 계정 데이터가 삭제됩니다.",
        ]))
        .child(notice(G::History, t::secondary(), [
            "Match history saved in Peaks will be deleted.",
            "L’historique des parties dans Peaks sera effacé.",
            "Peaks에 저장된 대전 기록이 삭제됩니다.",
        ]));
    if has_authenticator {
        let warning = Color::srgb(0xffc36b);
        details = details
            .child(notice(G::KeyRound, warning, [
                "Peaks will stop generating MFA codes for this account.",
                "Peaks ne générera plus de codes MFA pour ce compte.",
                "Peaks에서 이 계정의 MFA 코드를 더 이상 생성할 수 없습니다.",
            ]))
            .child(notice(G::LockKeyhole, warning, [
                "Make sure you have another way to sign in to Riot.",
                "Vérifie que tu peux te connecter à Riot autrement.",
                "Riot에 로그인할 다른 방법이 있는지 확인하세요.",
            ]));
    }
    details = details.child(notice(G::ShieldCheck, Color::srgb(0x9bd5b2), [
        "Your Riot account will stay intact.",
        "Ton compte Riot sera conservé.",
        "Riot 계정은 유지됩니다.",
    ]));
    let remove = locale.text(REMOVE_LABEL);
    let danger = Color::srgb(0xff8190);
    layer(remove, col().w(424.)
        .child(body(question).wrap())
        .child(details)
        .child(control("daily-remove-cancel", locale.text(["Cancel", "Annuler", "취소"])).on_press(close))
        .child(action_chrome().key("daily-remove-confirm").label(remove).h(34.).gap(8.)
            .child(icon(G::Trash2, 16., danger))
            .child(body(remove).color(danger))
            .on_press(move |s: &mut ReadSurface| s.send_dev(Action::Remove(i)))))
}

pub(super) fn overlay(s: &ReadSurface) -> Option<El> {
    if s.dev.dialog == Dialog::SignIn {
        return Some(sign_in_options(s));
    }
    if s.dev.dialog == Dialog::Menu {
        return Some(menu(s));
    }
    if s.dev.dialog == Dialog::Favorite {
        return Some(game_controls::favorites(s));
    }
    let (i, card, active) = s.reader.dev_account(Some(s.dev.index?))?;
    let alias = s.reader.aliases().then(||super::private_account_name(s.locale, i));
    let title = card
        .riot
        .as_deref()
        .or(card.title())
        .unwrap_or_else(||s.locale.text(["Riot account", "Compte Riot", "Riot 계정"]));
    let title = alias.as_deref().unwrap_or(title);
    match s.dev.dialog {
        #[cfg(feature = "daily")]
        Dialog::Actions => Some(account_actions(s.locale, i, &card, title, active)),
        #[cfg(feature = "daily")]
        Dialog::Qr => Some(qr_dialog(s.locale, i, title)),
        Dialog::Choose | Dialog::ChooseActive => {
            let launch_only = s.dev.dialog == Dialog::ChooseActive;
            let mut games = chooser::options();
            for (slot, (key, width)) in [
                ("dev-play-VALORANT", 124.),
                ("dev-play-LoL", 138.),
                ("dev-play-TFT", 144.),
            ]
            .into_iter()
            .enumerate()
            {
                games = games.child(
                    chooser::game(key, GAMES[slot].1, width, s.portraits.mark(MARKS[slot]))
                        .on_press(move |s: &mut ReadSurface| {
                            s.send_dev(if launch_only { Action::LaunchActive(i, GAMES[slot].1) }
                                else { Action::Launch(i, GAMES[slot].1) })
                        }),
                );
            }
            let l = s.locale;
            let dismiss = if active || launch_only {
                chooser::dismiss(l.text(["Close","Fermer","닫기"]), None).on_press(close)
            } else {
                chooser::dismiss(l.text(["Continue without a game","Continuer sans jeu","게임 없이 계속"]), Some(l.text(["Skip","Ignorer","건너뛰기"])))
                    .on_press(move |s: &mut ReadSurface| s.send_dev(Action::Connect(i)))
            };
            Some(
                chooser::screen(l.text(["Choose a game","Choisir un jeu","게임 선택"])).transition(arrival())
                    .modal_tx(false, close)
                    .child(chooser::header(dismiss))
                    .child(chooser::content(
                        games,
                        chooser::cancel(l.text(["Cancel","Annuler","취소"])).on_press(close),
                    )),
            )
        }
        Dialog::Mfa => Some(layer(
            s.locale.text(["Multi-factor authentication", "Double authentification", "다중 인증"]),
            col().w(404.)
                .child(body(match s.locale {
                    Locale::En => format!("Enable multi-factor authentication for {title}?"),
                    Locale::Fr => format!("Activer la double authentification pour {title} ?"),
                    Locale::Ko => format!("{title} 계정의 다중 인증을 활성화할까요?"),
                }).wrap())
                .child(subdued(s.locale.text([
                    "Riot may ask for verification in your browser. Rune will save the authenticator in its vault. Keep your Riot recovery methods available.",
                    "Riot peut demander une vérification dans le navigateur. Rune enregistrera l’authentificateur dans son coffre. Garde tes moyens de récupération Riot.",
                    "라이엇에서 브라우저 인증을 요청할 수 있습니다. Rune은 인증 정보를 보관함에 저장합니다. 라이엇 계정 복구 수단을 유지하세요.",
                ])).wrap())
                .child(control("daily-mfa-confirm", s.locale.text(["Enable MFA", "Activer la MFA", "다중 인증 활성화"]))
                    .on_press(move |s: &mut ReadSurface| s.send_dev(Action::EnableMfa(i))))
                .child(control("daily-mfa-cancel", s.locale.text(["Cancel", "Annuler", "취소"])).on_press(close)),
        )),
        Dialog::Remove => Some(remove_dialog(s.locale, i, title, card.authenticator_available)),
        Dialog::Logout => {
            let l = s.locale;
            let closing = cfg!(feature="daily") && s.reader.desktop()
                .is_some_and(|d| d.game_detected || d.confirm_logout);
            let (question, confirm) = sign_out_copy(l, title, closing);
            let mut content = col().w(420.).child(body(question.clone()).wrap());
            if closing { content = content.child(close_warning(l)); }
            Some(layer(&question, content.child(row().gap(8.).justify_end()
                .child(control("dev-abort", l.text(["Cancel", "Annuler", "취소"])).on_press(close))
                .child(control("dev-logout", confirm)
                    .on_press(move |s: &mut ReadSurface| s.send_dev(Action::SignOut(i, closing)))))))
        }
        Dialog::Edit | Dialog::Pick => Some(profile::view(s, &card, active)),
        _ => None,
    }
}

pub(super) fn sign_out_copy(l: Locale, name: &str, closing: bool) -> (String, &'static str) {
    let question = match l {
        Locale::En => format!("Sign {name} out of Riot Client?"),
        Locale::Fr => format!("Déconnecter {name} du client Riot ?"),
        Locale::Ko => format!("라이엇 클라이언트에서 {name} 계정을 로그아웃할까요?"),
    };
    let confirm = if closing {
        l.text(["Close game and sign out", "Fermer le jeu et se déconnecter", "게임 종료 및 로그아웃"])
    } else {
        l.text(["Sign out", "Se déconnecter", "로그아웃"])
    };
    (question, confirm)
}

pub(super) fn close_warning(l: Locale) -> El {
    row().key("riot-close-warning").w_full().center_y().gap(8.)
        .child(icon(G::Gamepad2, 18., t::gold_light()))
        .child(subdued(l.text([
            "Signing out will close your game, even during a match.",
            "La déconnexion fermera ton jeu, même en pleine partie.",
            "로그아웃하면 대전 중에도 게임이 종료됩니다.",
        ])).color(t::gold_light()).min_w(0.).grow(1.).wrap())
}

fn choice(key: String, label: &str, selected: bool) -> El {
    selected_action_chrome(selected)
        .key(key)
        .label(label.to_owned())
        .checked(selected)
        .h(32.)
        .px(10.)
        .child(
            text(label.to_owned())
                .font(TextStyle::new(13., 550.))
                .color(t::selected_foreground(selected)),
        )
}
pub(super) fn games(s: &ReadSurface) -> El {
    use crate::product_game_launch::LaunchGame;
    use crate::product_game_preferences::LaunchMode;
    let data = s.reader.game_preferences().unwrap_or_default();
    let mut modes = row().gap(8.);
    for (mode, wire, name) in [
        (LaunchMode::Off, "off", s.locale.text(["Off", "Aucun jeu", "사용 안 함"])),
        (LaunchMode::Favorite, "favorite", s.locale.text(["Favorite game", "Jeu favori", "즐겨찾는 게임"])),
        (LaunchMode::Ask, "ask", s.locale.text(["Ask", "Demander", "항상 묻기"])),
    ] {
        modes = modes.child(
            choice(format!("dev-mode-{wire}"), name, data.mode == Some(mode))
                .on_press(move |s: &mut ReadSurface| s.send_dev(Action::Mode(wire))),
        );
    }
    let mut games = row().gap(8.);
    for ((name, wire), game) in
        GAMES
            .into_iter()
            .zip([LaunchGame::Valorant, LaunchGame::League, LaunchGame::Tft])
    {
        games = games.child(
            choice(
                format!("dev-default-{name}"),
                name,
                data.favorite == Some(game),
            )
            .on_press(move |s: &mut ReadSurface| s.send_dev(Action::DefaultGame(wire))),
        );
    }
    col()
        .gap(14.)
        .px(18.)
        .py(20.)
        .child(body(s.locale.text(["Launch a game on sign-in", "Lancement du jeu à la connexion", "로그인 시 게임 실행"])))
        .child(modes)
        .child(body(s.locale.text(["Default favorite game", "Jeu favori par défaut", "기본 즐겨찾는 게임"])))
        .child(games)
}
