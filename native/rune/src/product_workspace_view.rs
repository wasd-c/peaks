//! Authenticated workspace chrome for actual product routes.
//! All actions reuse Reader intents and capability checks; no fake search,
//! account identity or status, and never an auth prompt or provider call.
use super::{
    HEADING, Locale, ROOT, ReadSurface, SETTINGS, button, live_view, search_view,
    watchlist_view,
};
use crate::{
    native_ui::{workspace_brand, workspace_nav_chrome, workspace_nav_label},
    native_shell_glyphs::{Glyph,icon},
    product_reader::{Intent, Page},
    theme as t,
};
use rune::{Color, El, KeyEvent, TextEdit, Tx, col, el, row, text, text_input, tok::TextStyle};

const NAV_ACCOUNTS: &str = "product-nav-accounts";
const NAV_SEARCH_UNAVAILABLE: &str = "product-nav-search-unavailable";
const WORKSPACE: &str = "product-workspace";
const PALETTE_TRIGGER: &str = "product-command-trigger";
const PALETTE_INPUT: &str = "product-command-query";
const PALETTE_DIALOG: &str = "product-command-dialog";

/// The query stays local and is cleared on navigation or loss of the receipt.
#[derive(Default)]
pub(super) struct Palette {
    open: bool,
    query: TextEdit,
}

impl Palette {
    pub(super) fn is_open(&self)->bool { self.open }

    pub(super) fn clear(&mut self) {
        self.open = false;
        self.query = TextEdit::new("");
    }
}

fn can_open_palette(s: &ReadSurface) -> bool {
    #[cfg(feature = "daily")]
    if s.reader.is_dev_read_only() && (s.reader.dev_busy()
        || super::collections::modal_open(s) || super::dev_panel::modal_open(s)
        || super::optimization::picker_open(s) || live_view::profile_open(s)) { return false; }
    s.transport_available
        && !s.release_notes_open
        && !s.account_appearance_open
        && !s.recap_open
        && !s.share_open
        && s.reader.workspace_nav_available(Intent::Back)
}

fn open_palette(s: &mut ReadSurface, tx: &mut Tx) {
    if !can_open_palette(s) || s.palette.open { return; }
    s.account_filter.focused = false;
    s.search_editor.focused = false;
    s.watch_filter.focused = false;
    s.palette.clear();
    s.palette.open = true;
    tx.instant();
    tx.focus_when_shown_in(ROOT, PALETTE_INPUT, tx.focus_visible());
}

fn close_palette(s: &mut ReadSurface, tx: &mut Tx) {
    if !s.palette.open { return; }
    s.palette.clear();
    tx.instant();
    if can_open_palette(s) {
        tx.focus_when_shown_in(ROOT, PALETTE_TRIGGER, tx.focus_visible());
    }
}

fn palette_shortcut(s: &mut ReadSurface, event: &KeyEvent, tx: &mut Tx) -> bool {
    if !(event.is_command('k') && (event.mods.cmd || event.mods.ctrl)
        && !event.mods.shift && !event.mods.alt) { return false; }
    if s.palette.open { close_palette(s, tx); true }
    else if can_open_palette(s) { open_palette(s, tx); true }
    else { false }
}

fn palette_title(l: Locale) -> &'static str {
    l.text(["Quick switch", "Navigation rapide", "\u{BE60}\u{B978} \u{C774}\u{B3D9}"])
}

fn palette_copy(value: impl Into<String>, size: f32, muted: bool) -> El {
    text(value.into()).font(TextStyle::new(size, if muted { 450. } else { 600. }))
        .color(if muted { t::secondary() } else { t::primary() })
}

fn palette_trigger(s: &ReadSurface, width: f32) -> El {
    let enabled = can_open_palette(s);
    let mut button = row().key(PALETTE_TRIGGER).role("button").label(search_title(s))
        .help(palette_title(s.locale)).help_keys(["Ctrl", "K"])
        .aria_disabled(!enabled).focusable(enabled).press_on_return().h(34.).px(14.).gap(12.).radius(10.)
        .center_y().fill(t::surface()).border(1.,t::edge()).hover_fill(t::muted())
        .child(icon(Glyph::Search,16.,t::secondary()));
    if width > 700. {
        let w = if width > 832. && s.locale == Locale::Fr { 210. } else { 192. };
        button = button.w(w).child(palette_copy(s.locale.text(["Search…","Rechercher…","검색…"]),12.,true))
            .child(el().grow(1.))
            .child(row().h(16.).px(6.).radius(5.).border(1.,t::edge()).center()
                .child(palette_copy("Ctrl K",10.,false)));
    }
    if enabled { button.on_press(open_palette) } else { button }
}


pub(super) fn mounted(page: Page) -> bool {
    #[cfg(feature = "daily")]
    if page == Page::Optimization { return true; }
    matches!(
        page,
        Page::Accounts
            | Page::Settings
            | Page::Live
            | Page::Search
            | Page::Watchlist
            | Page::FollowedPlayer
            | Page::History
            | Page::Report
    )
}

pub(super) fn wide(width: f32) -> bool {
    width >= 980.
}

pub(super) fn content_width(s: &ReadSurface, width: f32) -> f32 {
    (width
        - if wide(width) {
            rail_width(s) + 36.
        } else {
            24.
        })
    .max(0.)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Accounts,
    Search,
    Watchlist,
    Live,
    #[cfg(feature = "daily")]
    Optimization,
    Settings,
}

impl Route {
    #[cfg(not(feature = "daily"))]
    const START: [Self; 4] = [Self::Accounts, Self::Search, Self::Watchlist, Self::Live];
    #[cfg(feature = "daily")]
    const START: [Self; 5] = [Self::Accounts, Self::Search, Self::Watchlist, Self::Live, Self::Optimization];

    fn active(self, page: Page) -> bool {
        match self {
            Self::Accounts => matches!(page, Page::Accounts | Page::History | Page::Report),
            Self::Search => page == Page::Search,
            Self::Watchlist => matches!(page, Page::Watchlist | Page::FollowedPlayer),
            Self::Live => page == Page::Live,
            #[cfg(feature = "daily")]
            Self::Optimization => page == Page::Optimization,
            Self::Settings => page == Page::Settings,
        }
    }

    fn destination(self) -> Page {
        match self {
            Self::Accounts => Page::Accounts,
            Self::Search => Page::Search,
            Self::Watchlist => Page::Watchlist,
            Self::Live => Page::Live,
            #[cfg(feature = "daily")]
            Self::Optimization => Page::Optimization,
            Self::Settings => Page::Settings,
        }
    }

    fn intent(self) -> Intent {
        match self {
            Self::Accounts => Intent::Back,
            Self::Search => Intent::OpenSearch,
            Self::Watchlist => Intent::OpenWatchlist,
            Self::Live => Intent::OpenLive,
            #[cfg(feature = "daily")]
            Self::Optimization => Intent::OpenOptimization,
            Self::Settings => Intent::OpenSettings,
        }
    }

    fn key(self, search_available: bool) -> &'static str {
        match self {
            Self::Accounts => NAV_ACCOUNTS,
            Self::Search if search_available => search_view::ENTRY,
            Self::Search => NAV_SEARCH_UNAVAILABLE,
            Self::Watchlist => watchlist_view::ENTRY,
            Self::Live => live_view::ENTRY,
            #[cfg(feature = "daily")]
            Self::Optimization => super::optimization::ENTRY,
            Self::Settings => SETTINGS,
        }
    }

    fn title(self, l: Locale) -> &'static str {
        match self {
            Self::Accounts => l.text(["Accounts", "Comptes", "\u{ACC4}\u{C815}"]),
            Self::Search => search_view::title(l),
            Self::Watchlist => watchlist_view::label(l),
            Self::Live => live_view::label(l),
            #[cfg(feature = "daily")]
            Self::Optimization => super::optimization::title(l),
            Self::Settings => l.text(["Settings", "Param\u{E8}tres", "\u{C124}\u{C815}"]),
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Accounts => Glyph::Accounts,
            Self::Search => Glyph::Search,
            Self::Watchlist => Glyph::Players,
            Self::Live => Glyph::Live,
            #[cfg(feature = "daily")]
            Self::Optimization => Glyph::Optimization,
            Self::Settings => Glyph::Settings,
        }
    }
}

fn palette_routes(s: &ReadSurface) -> impl Iterator<Item=Route> + '_ {
    Route::START.into_iter().chain([Route::Settings]).filter(|route| {
        s.reader.workspace_nav_available(route.intent())
            && {
                #[cfg(feature = "daily")]
                { !s.reader.aliases() || !matches!(route, Route::Search | Route::Watchlist) }
                #[cfg(not(feature = "daily"))]
                { true }
            }
            && (route.title(s.locale).to_lowercase().contains(&s.palette.query.text.trim().to_lowercase()))
    })
}

fn palette_key(route: Route) -> &'static str {
    match route {
        Route::Accounts => "product-command-accounts",
        Route::Search => "product-command-search",
        Route::Watchlist => "product-command-watchlist",
        Route::Live => "product-command-live",
        #[cfg(feature = "daily")]
        Route::Optimization => "product-command-optimization",
        Route::Settings => "product-command-settings",
    }
}

fn search_title(s: &ReadSurface) -> &'static str {
    #[cfg(feature = "daily")]
    if s.reader.is_dev_read_only() {
        return s.locale.text(["Search accounts and commands", "Rechercher un compte ou une commande", "계정 및 명령 검색"]);
    }
    s.locale.text(["Search commands", "Rechercher une commande", "명령 검색"])
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Route(Route),
    #[cfg(feature = "daily")]
    Account(usize),
    #[cfg(feature = "daily")]
    Add,
    #[cfg(feature = "daily")]
    Lock,
}

struct Entry {
    command: Command,
    key: String,
    title: String,
    glyph: Glyph,
    group: &'static str,
}

fn commands(s: &ReadSurface) -> Vec<Entry> {
    let l = s.locale;
    let routes = palette_routes(s).map(|route| Entry {
        command: Command::Route(route),
        key: palette_key(route).into(),
        title: route.title(l).into(),
        glyph: route.glyph(),
        group: l.text(["Go to", "Aller à", "이동"]),
    }).collect::<Vec<_>>();
    #[cfg(feature = "daily")]
    if s.reader.is_dev_read_only() {
        let mut entries = routes;
        let needle = s.palette.query.text.trim().to_lowercase();
        for (index,title) in s.reader.command_accounts(|i|super::private_account_name(l,i)) {
            if title.to_lowercase().contains(&needle) {
                entries.push(Entry {
                    command: Command::Account(index),
                    key: format!("product-command-account-{index}"),
                    title,
                    glyph: Glyph::User,
                    group: l.text(["Your accounts","Tes comptes","내 계정"]),
                });
            }
        }
        let actions = [
            (Command::Add, "product-command-add", Glyph::Plus, l.text(["Add account","Ajouter un compte","계정 추가"])),
            (Command::Lock, "product-command-lock", Glyph::Lock, l.text(["Lock Peaks","Verrouiller Peaks","Peaks 잠금"])),
        ];
        for (command,key,glyph,title) in actions {
            if title.to_lowercase().contains(&needle) && s.reader.can_lock()
                && !(command == Command::Add && s.reader.aliases()) {
                entries.push(Entry {command,key:key.into(),glyph,title:title.into(),
                    group:l.text(["Actions","Actions","작업"])});
            }
        }
        return entries;
    }
    routes
}

fn choose(s: &mut ReadSurface, tx: &mut Tx, command: Command) {
    if !s.palette.open || !can_open_palette(s)
        || !commands(s).iter().any(|entry| entry.command == command) {
        return;
    }
    close_palette(s,tx);
    match command {
        Command::Route(route) => navigate(s,tx,route),
        #[cfg(feature = "daily")]
        Command::Account(index) => {
            navigate(s,tx,Route::Accounts);
            if s.reader.page() == Page::Accounts && s.reader.dev_account(Some(index)).is_some() {
                s.perform(tx,Intent::OpenAccount(index));
            }
        }
        #[cfg(feature = "daily")]
        Command::Add => {
            navigate(s,tx,Route::Accounts);
            if s.reader.page() == Page::Accounts { super::dev_panel::sign_in(s, None); }
        }
        #[cfg(feature = "daily")]
        Command::Lock => s.perform(tx,Intent::LockVault),
    }
}

fn move_focus(s: &mut ReadSurface, e: &KeyEvent, tx: &mut Tx, row: Option<usize>) -> bool {
    if !s.palette.open || e.mods.ctrl || e.mods.cmd || e.mods.alt || e.mods.shift { return false; }
    let next = match e.key {
        rune::Key::Down => Some(row.map_or(0, |i| i + 1)),
        rune::Key::Up => row.and_then(|i|i.checked_sub(1)),
        _ => return false,
    };
    let entries = commands(s);
    if entries.is_empty() { return false; }
    let target = match (row, next) {
        (None,None) => entries.last().unwrap().key.as_str(),
        (_,Some(i)) => entries.get(i).map_or(PALETTE_INPUT, |entry|entry.key.as_str()),
        _ => PALETTE_INPUT,
    };
    tx.focus_when_shown_in(ROOT, target.to_owned(), true);
    true
}

pub(super) fn palette_overlay(s: &ReadSurface) -> Option<El> {
    if !s.palette.open || !can_open_palette(s) { return None; }
    let l = s.locale;
    let search_label = search_title(s);
    let mut list=col().key("product-command-list").w_full().gap(4.)
        .min_h(0.).max_h(400.).scroll(rune::ScrollSpec {stick_bottom:false});
    let entries = commands(s);
    if entries.is_empty() {
        let empty = l.text(["No matching commands.", "Aucune commande correspondante.", "일치하는 명령 없음."]);
        #[cfg(feature = "daily")]
        let empty = if s.reader.is_dev_read_only() {
            l.text(["No matching accounts or commands.", "Aucun compte ou commande trouvé.", "일치하는 계정이나 명령이 없습니다."])
        } else { empty };
        list=list.child(col().w_full().min_h(56.).center().child(palette_copy(empty,13.,true).wrap()));
    }
    let mut group = "";
    for (i, entry) in entries.into_iter().enumerate() {
        if entry.group != group {
            group = entry.group;
            list = list.child(row().h(24.).center_y().px(10.).shrink_by(0.)
                .child(palette_copy(group,11.,true)));
        }
        let command = entry.command;
        list=list.child(row().key(entry.key).role("button").label(entry.title.clone())
            .focusable(true).press_on_return().focus_border(t::accent())
            .w_full().h(38.).shrink_by(0.).center_y().px(10.).gap(10.).radius(9.)
            .hover_fill(t::muted()).child(icon(entry.glyph,18.,t::secondary()))
            .child(palette_copy(entry.title,13.,false).min_w(0.).truncate())
            .on_key_preview(move |s:&mut ReadSurface,e:&KeyEvent,tx:&mut Tx| move_focus(s,e,tx,Some(i)))
            .on_press(move |s:&mut ReadSurface,tx:&mut Tx| choose(s,tx,command)));
    }
    let dialog=col().key(PALETTE_DIALOG).role("dialog").label(palette_title(l))
        .w_full().max_w(560.).max_h_full().min_h(0.).radius(18.).clip_rounded(18.)
        .fill(t::surface()).border(1.,t::edge()).px(16.).py(14.).gap(12.)
        .modal_tx(false,close_palette).on_key(palette_shortcut)
        .child(row().w_full().center_y().h(40.).gap(10.)
            .child(icon(Glyph::Search,20.,t::secondary()))
            .child(text_input(&s.palette.query,TextStyle::new(15.,500.))
                .key(PALETTE_INPUT).label(search_label).single_line().max_len(72)
                .placeholder(search_label,t::secondary()).color(t::primary()).h(36.).grow(1.).min_w(0.)
                .on_key_preview(|s:&mut ReadSurface,e:&KeyEvent,tx:&mut Tx| move_focus(s,e,tx,None))
                .on_edit(|s:&mut ReadSurface| &mut s.palette.query)
                .on_submit(|s:&mut ReadSurface,tx:&mut Tx| {
                    if let Some(first) = commands(s).first() { choose(s,tx,first.command); }
                }))
            .child(row().key("product-command-close").role("button")
                .label(l.text(["Close","Fermer","닫기"]))
                .size(38.,32.).center().radius(8.).focusable(true).press_on_return()
                .hover_fill(t::muted()).child(palette_copy("Esc",11.,true)).on_press(close_palette)))
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(list);
    Some(col().key("product-command-overlay").absolute(0.,0.).w_full().h_full()
        .center().px(16.).py(12.).fill(Color::srgba(0x00000080)).child(dialog))
}

#[cfg(feature="dev-vault")]
pub(super) fn active_profile(s: &mut ReadSurface, tx: &mut Tx) {
    if s.reader.loading() || s.reader.dev_busy() || !s.transport_available { return; }
    navigate(s, tx, Route::Accounts);
    if s.reader.page() == Page::Accounts && let Some((index, _, true)) = s.reader.dev_account(None) {
        s.perform(tx, Intent::OpenAccount(index));
    }
}

fn navigate(s: &mut ReadSurface, tx: &mut Tx, route: Route) {
    // Deeper pages already own the return path (detail -> list -> accounts).
    // Operate on it rather than changing pages directly; if a privacy or
    // cancellation transition prevents a return, stop immediately.
    if !s.transport_available
        || s.reader.page() == route.destination()
        || !s.reader.workspace_nav_available(route.intent())
    {
        return;
    }
    for _ in 0..2 {
        let previous = s.reader.page();
        if previous == Page::Accounts {
            break;
        }
        if !mounted(previous) || !s.reader.workspace_nav_available(route.intent()) {
            return;
        }
        s.perform(tx, Intent::Back);
        if s.reader.page() == previous {
            return;
        }
    }
    if route == Route::Accounts {
        return;
    }
    if s.reader.page() == Page::Accounts && s.reader.workspace_nav_available(route.intent()) {
        s.perform(tx, route.intent());
    }
}

fn nav(s: &ReadSurface, route: Route, compact: bool) -> El {
    let l = s.locale;
    let active = route.active(s.reader.page());
    let enabled = s.transport_available
        && s.reader.page() != route.destination()
        && s.reader.workspace_nav_available(route.intent());
    // Unavailable search remains a visibly disabled label (its existing
    // actionable key remains absent; the DEV smoke test also asserts this).
    let search_visible =
        s.reader.workspace_nav_available(Intent::OpenSearch) || s.reader.page() == Page::Search;
    let title = route.title(l);
    let symbol = icon(route.glyph(),20.,if active { t::primary() } else { t::secondary() });
    #[cfg(feature = "daily")]
    let symbol = if route == Route::Live && s.reader.is_dev_read_only() && s.reader.has_live_board() {
        let label = l.text(["Live match detected", "Partie en cours détectée", "진행 중인 경기 감지"]);
        row().size(20.,20.).shrink_by(0.).help(label)
            .child(symbol)
            .child(el().key("workspace-live-indicator").role("img").label(label)
                .absolute(14.,-3.).size(10.,10.).radius(5.)
                .border(2.,if active {t::muted()} else {t::body()}).fill(t::valorant()))
    } else {symbol};
    let mut button = workspace_nav_chrome(active,compact)
        .key(route.key(search_visible))
        .role("button")
        .label(title)
        .focusable(enabled)
        .press_on_return()
        .aria_disabled(!enabled)
        .child(symbol);
    if !compact {
        button = button.child(workspace_nav_label(title,active));
    }
    if enabled {
        button = button
            .hover_fill(t::muted())
            .on_press(move |s: &mut ReadSurface, tx: &mut Tx| navigate(s, tx, route));
    }
    button
}

fn rail_width(s: &ReadSurface) -> f32 {
    if s.workspace_collapsed { 56. } else { 224. }
}

fn top(s: &ReadSurface, width: f32) -> El {
    let l = s.locale;
    let mut top = row()
        .key("product-workspace-top")
        .h(64.)
        .w_full()
        .center_y()
        .gap(10.);
    #[cfg(feature = "dev-vault")]
    if s.reader.is_dev_read_only() {
        top = if width > 832. { top.pr(20.).gap(20.) } else { top.pr(8.).gap(8.) };
    }
    let mark = workspace_brand()
        .key(HEADING)
        .role("heading")
        .focusable(true)
        .tab_index(-1);
    if wide(width) {
        let collapsed = s.workspace_collapsed;
        let toggle_label = if collapsed {
            l.text([
                "Show sidebar",
                "Afficher la barre lat\u{E9}rale",
                "\u{C0AC}\u{C774}\u{B4DC}\u{BC14} \u{D45C}\u{C2DC}",
            ])
        } else {
            l.text([
                "Hide sidebar",
                "Masquer la barre lat\u{E9}rale",
                "\u{C0AC}\u{C774}\u{B4DC}\u{BC14} \u{C228}\u{AE30}\u{AE30}",
            ])
        };
        let toggle = row()
            .key("product-sidebar-toggle")
            .role("button")
            .label(toggle_label)
            .size(34., 34.)
            .radius(10.)
            .center()
            .focusable(true)
            .press_on_return()
            .hover_fill(t::muted())
            .child(icon(Glyph::PanelLeft, 16., t::primary()))
            .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                s.toggle_sidebar(tx);
            });
        let rail = row().w(rail_width(s)).pl(8.).center_y().justify_between();
        top = top.child(if collapsed {
            rail.center().child(toggle)
        } else {
            rail.child(mark).child(toggle)
        });
    } else {
        top = top.child(row().px(8.).child(mark));
    }
    top = top.child(el().grow(1.));
    #[cfg(feature="dev-vault")]
    if !wide(width) {
        if let Some(button) = super::collections::compact_filter(s) {
            top = top.child(button);
        }
    }
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only(){top=top.child(super::dev_panel::tools(s, width));}
    // Keep an inactive trigger mounted behind menus and during refreshes.
    // Otherwise its neighbours slide into its space and back on every click.
    #[cfg(feature = "dev-vault")]
    let show_palette = s.reader.is_dev_read_only() || can_open_palette(s);
    #[cfg(not(feature = "dev-vault"))]
    let show_palette = can_open_palette(s);
    if show_palette {
        top = top.child(palette_trigger(s, width));
    }
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() && width > 576. && s.reader.aliases() {
        let label = l.text(["Streamer Mode enabled", "Mode streamer activé", "스트리머 모드 사용 중"]);
        top = top.child(row().role("img").label(label).help(label)
            .child(crate::native_lucide::icon(crate::native_lucide::Glyph::EyeOff, 18., t::secondary())));
    }
    if s.reader.page() == Page::Accounts {
        #[cfg(feature="dev-vault")]
        let normal=!s.reader.is_dev_read_only();
        #[cfg(not(feature="dev-vault"))]
        let normal=true;
        if normal {top = top.child(button(
            "product-refresh",
            l.text(["Refresh", "Actualiser", "\u{C0C8}\u{B85C}\u{ACE0}\u{CE68}"]),
            Intent::Refresh,
        ));}
    }
    if !wide(width) && s.reader.can_lock() {
        #[cfg(feature="dev-vault")]
        if s.reader.is_dev_read_only() {
            return top.child(super::dev_panel::account_menu(s, true));
        }
        top = top.child(button(
            "product-lock-vault",
            l.text(["Lock vault", "Verrouiller le coffre", "\u{C7A0}\u{AE08}"]),
            Intent::LockVault,
        ));
    }
    top
}

fn lock(s: &ReadSurface) -> El {
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only(){return super::dev_panel::account_menu(s, false);}
    let name = s
        .locale
        .text(["Lock vault", "Verrouiller le coffre", "\u{C7A0}\u{AE08}"]);
    let mut node = row()
        .key("product-lock-vault")
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .h(60.)
        .w_full()
        .radius(18.)
        .px(12.)
        .gap(12.)
        .center_y()
        .fill(t::surface())
        .border(1., t::edge())
        .hover_fill(t::muted())
        .child(icon(Glyph::Lock, 20., t::secondary()))
        .on_press(|s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, Intent::LockVault));
    if s.workspace_collapsed {
        node = node.center();
    } else {
        node = node.child(
            workspace_nav_label(name,true),
        );
    }
    node
}

pub(super) fn view(s: &ReadSurface, width: f32, chrome: Option<El>, content: El) -> El {
    let mut root = col()
        .key(ROOT)
        .w_full()
        .h_full()
        .fill(t::body())
        .px(12.)
        .py(12.)
        .on_key(|s:&mut ReadSurface,event:&rune::KeyEvent,tx:&mut Tx| {
            #[cfg(feature="dev-vault")]
            if super::collections::modal_open(s) { return false; }
            if palette_shortcut(s,event,tx) { true }
            else if !s.palette.open && event.is_command('b') && (event.mods.cmd || event.mods.ctrl)
                && !event.mods.shift && !event.mods.alt {
                s.toggle_sidebar(tx)
            } else {false}
        })
        .child(top(s, width));
    if let Some(extra) = chrome {
        root = root.child(extra);
    }
    if wide(width) {
        #[cfg(feature="dev-vault")]
        let space = super::collections::sidebar(s).unwrap_or_else(||el().grow(1.));
        #[cfg(not(feature="dev-vault"))]
        let space = el().grow(1.);
        let sidebar = Route::START
            .into_iter()
            .fold(
                col()
                    .key("product-workspace-nav")
                    .role("navigation")
                    .w(rail_width(s))
                    .gap(4.)
                    .py(0.)
                    .child(el().h(16.)),
                |rail, route| rail.child(nav(s, route, s.workspace_collapsed).w_full()),
            )
            .child(space)
            .child(nav(s, Route::Settings, s.workspace_collapsed).w_full());
        let sidebar = if s.reader.can_lock() {
            sidebar.child(el().h(4.)).child(lock(s)).child(el().h(12.))
        } else {
            sidebar.child(el().h(12.))
        };
        root.child(
            row()
                .key(WORKSPACE)
                .w_full()
                .grow(1.)
                .min_h(0.)
                .gap(12.)
                .child(sidebar)
                .child(col().grow(1.).min_w(0.).min_h(0.).gap(8.).child(content)),
        )
    } else {
        let nav = Route::START.into_iter().chain([Route::Settings]).fold(
            row()
                .key("product-workspace-nav")
                .role("navigation")
                .w_full()
                .gap(4.),
            |rail, route| rail.child(self::nav(s, route, true).grow(1.).min_w(0.)),
        );
        root.child(
            col()
                .grow(1.)
                .min_h(0.)
                .gap(8.)
                .child(nav)
                .child(col().key(WORKSPACE).grow(1.).min_h(0.).child(content)),
        )
    }
}
