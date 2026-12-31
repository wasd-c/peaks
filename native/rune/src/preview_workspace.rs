//! Window composition, shared chrome and overlay precedence. Never owns an IPC
//! transport or changes the lifecycle: handlers delegate to the current Shell.
use crate::labels::PREVIEW_TITLE;
use crate::preview_live_surface::current_view;
use crate::preview_search_view::search_view;
use crate::preview_settings_view::settings_view;
use crate::{
    AccountPhase, AccountResult, Operation, Route, Shell, account_view, action, body, labels,
    live_preview, panel, player_preview, preview_abyss_report, preview_pin, preview_poster_flow,
    preview_profile_shell, preview_report_flow, preview_riot_profile, preview_updates_flow,
    rune_lol_profile, rune_tft_profile, rune_val_profile, subdued, theme as t, watchlist_view,
};
use peaks_rune::locked_session::{LockedStatus, RiotSession};
use peaks_rune::native_ui::{workspace_row, workspace_brand, workspace_nav_chrome, workspace_nav_label, workspace_heading, WORKSPACE_BODY};
use peaks_rune::native_shell_glyphs::{Glyph,icon};
use rune::{Cx, El, col, el, row, text};

const LANGUAGE_IDS: [&str; 3] = ["EN", "FR", "KO"];
const LOCK_DEMO: [&str; 3] = ["Lock preview", "Verrouiller la démo", "미리보기 잠금"];
const LOCKED_PENDING: [&str; 3] = [
    "Checking demo session…",
    "Vérification de la session fictive…",
    "가상 세션 확인 중…",
];
const LOCKED_ACTIVE: [&str; 3] = [
    "Synthetic session available",
    "Session fictive disponible",
    "가상 세션 사용 가능",
];
const LOCKED_NO_SESSION: [&str; 3] = [
    "No demo session",
    "Aucune session fictive",
    "가상 세션 없음",
];
const LOCKED_TRY_LAUNCH: [&str; 3] = [
    "Simulate VALORANT launch",
    "Simuler le lancement de VALORANT",
    "발로란트 실행 시뮬레이션",
];
const LOCKED_TRY_CLOSE: [&str; 3] = [
    "Simulate closing VALORANT",
    "Simuler la fermeture de VALORANT",
    "발로란트 종료 시뮬레이션",
];
const LOCKED_NO_LAUNCH: [&str; 3] = [
    "Preview only. No game launched.",
    "Aucun jeu n’a été lancé.",
    "게임이 실행되지 않았습니다.",
];
const LOCKED_NO_CLOSE: [&str; 3] = [
    "No game was running in the preview.",
    "Aucun jeu n’était lancé dans la démo.",
    "미리보기에서 실행 중인 게임이 없습니다.",
];
const LOCKED_RETRY: [&str; 3] = ["Check again", "Vérifier à nouveau", "다시 확인"];
const LOCKED_ERROR: [&str; 3] = [
    "Could not read the demo session.",
    "Session fictive indisponible.",
    "가상 세션을 확인할 수 없습니다.",
];
fn nav_button(state: &Shell, location: Route) -> El {
    let title = labels::NAV_LABELS[state.language][location.index()];
    // Owned profile tabs have their own selection indicator in the page.
    // Electron leaves the primary sidebar unselected in these views.
    let highlighted = state.route == location;
    let glyph=match location {Route::Accounts=>Glyph::Accounts,Route::Search=>Glyph::Search,
        Route::Watchlist=>Glyph::Players,Route::Current=>Glyph::Live,Route::Settings=>Glyph::Settings,_=>Glyph::Accounts};
    let ink=if highlighted {t::primary()} else {t::secondary()};
    let mut button = workspace_nav_chrome(highlighted,state.collapsed).w_full()
        .key(location.key())
        .role("button")
        .label(title)
        .focusable(true)
        .press_on_return()
        .hover_fill(t::muted())
        .on_press(move |s: &mut Shell| s.navigate(location))
        .child(icon(glyph,20.,ink));
    if !state.collapsed {
        button = button.child(workspace_nav_label(title,highlighted));
    }
    button
}

fn navigation(state: &Shell) -> El {
    let toggle = labels::SHELL_LABELS[state.language][usize::from(!state.collapsed)];
    let toggle_button = action("sidebar", toggle)
        .size(32.0, 32.0)
        .px(0.0)
        .fill(t::body())
        .on_press(|s: &mut Shell| s.collapsed = !s.collapsed)
        .child(icon(Glyph::PanelLeft,16.,t::primary()));
    let header = row().w_full().h(64.0).center_y();
    let header = if state.collapsed {
        header.center().child(toggle_button)
    } else {
        header
            .child(
                action("wordmark", "Peaks")
                    .h(32.0)
                    .px(8.0)
                    .fill(t::body())
                    .on_press(|s: &mut Shell| s.navigate(Route::Accounts))
                    .child(workspace_brand()),
            )
            .child(el().grow(1.0))
            .child(toggle_button)
    };
    let mut rail = col()
        .key("preview-workspace-navigation").role("navigation")
        .w(if state.collapsed {56.}else{224.})
        .h_full()
        .gap(t::step(1.0))
        .child(header)
        .child(el().h(12.0));
    for location in Route::PRIMARY {
        rail = rail.child(nav_button(state, location));
    }
    rail = rail
        .child(el().grow(1.0))
        .child(nav_button(state, Route::Settings));
    if let Some(summary) = account_view::sidebar_account(state) {
        rail = rail.child(el().h(4.)).child(summary);
    }
    rail.child(el().h(12.0))
}

fn locked_view(s: &Shell) -> El {
    let l = s.language;
    let message = match s.account_phase {
        AccountPhase::Idle | AccountPhase::Pending(_) => LOCKED_PENDING[l],
        AccountPhase::Failed(_) => LOCKED_ERROR[l],
        AccountPhase::Ready(
            _,
            AccountResult::LockedStatus(LockedStatus {
                session: RiotSession::Active,
                ..
            }),
        ) => LOCKED_ACTIVE[l],
        AccountPhase::Ready(
            _,
            AccountResult::LockedStatus(LockedStatus {
                session: RiotSession::Unavailable,
                ..
            }),
        ) => LOCKED_ERROR[l],
        AccountPhase::Ready(_, AccountResult::LockedStatus(_)) => LOCKED_NO_SESSION[l],
        AccountPhase::Ready(_, AccountResult::LaunchUnavailable) => LOCKED_NO_LAUNCH[l],
        AccountPhase::Ready(_, AccountResult::Closed { .. }) => LOCKED_NO_CLOSE[l],
        AccountPhase::Ready(
            _,
            AccountResult::Activity { .. }
            | AccountResult::Snapshot(_)
            | AccountResult::Live(_)
            | AccountResult::DemoActivity(_)
            | AccountResult::DemoLaunch(_)
            | AccountResult::DemoSignedOut(_),
        ) => LOCKED_ERROR[l],
    };
    let mut group = col().gap(4.);
    let active=matches!(s.account_phase,AccountPhase::Ready(_,AccountResult::LockedStatus(LockedStatus {session:RiotSession::Active,..})));
    let badge=row().key("locked-service-status").role("status").h(60.).w(224.)
        .px(12.).gap(10.).center_y().border(1.,t::edge()).radius(18.).fill(t::surface())
        .child(row().size(28.,28.).center().radius(14.).fill(t::muted())
            .child(icon(Glyph::Status,17.,if active {rune::Color::srgb(0x7ca48e)} else {t::secondary()})))
        .child(col().grow(1.).min_w(0.).gap(2.)
            .child(text(["Preview session","Session fictive","\u{B370}\u{BAA8} \u{C138}\u{C158}"][l]).font(rune::tok::TextStyle::new(10.,500.)).color(t::secondary()))
            .child(text(message).font(rune::tok::TextStyle::new(11.,650.)).color(t::primary()).wrap()));
    group=group.child(badge);
    if matches!(
        s.account_phase,
        AccountPhase::Ready(
            _,
            AccountResult::LockedStatus(LockedStatus {
                session: RiotSession::Active,
                ..
            })
        )
    ) {
        group = row().gap(20.).center_y().child(group).child(row().gap(12.).center_y()
            .child(action("locked-launch",LOCKED_TRY_LAUNCH[l]).h(55.).radius(12.).px(10.)
                .gap(8.).fill(t::body()).border(1.,t::edge())
                .child(account_view::profile_icon(s,Some(1),26.))
                .child(col().gap(3.).child(icon(Glyph::Play,13.,t::primary()))
                    .child(text(LOCKED_TRY_LAUNCH[l]).font(rune::tok::TextStyle::new(10.,500.)).color(t::secondary()).wrap()))
                .on_press(|s:&mut Shell|s.request_account(Operation::PreviewLaunch)))
            .child(action("locked-close",LOCKED_TRY_CLOSE[l]).h(55.).radius(12.).px(10.)
                .gap(8.).fill(t::body()).border(1.,t::edge())
                .child(account_view::profile_icon(s,Some(1),26.))
                .child(col().gap(3.).child(icon(Glyph::SignOut,13.,rune::Color::srgb(0xff7081)))
                    .child(text(LOCKED_TRY_CLOSE[l]).font(rune::tok::TextStyle::new(10.,500.)).color(t::secondary()).wrap()))
                .on_press(|s:&mut Shell|s.request_account(Operation::PreviewClose))));
    } else if !matches!(s.account_phase, AccountPhase::Pending(_)) {
        group = row().gap(20.).center_y().child(group).child(
            action("locked-refresh", LOCKED_RETRY[l])
                .child(body(LOCKED_RETRY[l]))
                .on_press(|s: &mut Shell| s.request_account(Operation::LockedStatus)),
        );
    }
    preview_pin::view(s, group)
}

fn surface(s: &Shell, window_width: f32) -> El {
    let mut toolbar = row()
        .w_full()
        .h(t::step(13.0))
        .center_y()
        .gap(t::step(3.0))
        .child(text(PREVIEW_TITLE[s.language]).font(rune::tok::TextStyle::new(11.,500.).family(WORKSPACE_BODY)).color(t::secondary()).truncate_fade())
        .child(el().grow(1.0))
        .child(
            action("locale", "Langue / Language / 언어").h(34.).radius(12.)
                .child(body(LANGUAGE_IDS[s.language]))
                .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                    tx.instant();
                    s.update_preview_language((s.language + 1) % LANGUAGE_IDS.len());
                }),
        );
    if s.is_locked() {
        return locked_view(s);
    }
    let lock_label = LOCK_DEMO[s.language];
    toolbar = toolbar.child(
        action("preview-lock", lock_label).h(34.).radius(12.)
            .child(body(lock_label))
            .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                tx.instant();
                s.set_preview_locked(true);
            }),
    );
    if s.route == Route::Accounts
        && s.player_profile.is_none()
        && let Some(page) =
            account_view::zero_account_page(s).or_else(|| account_view::owned_detail_page(s))
    {
        return col()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .gap(t::step(3.0))
            .child(toolbar)
            .child(panel().grow(1.0).min_w(0.0).fill(t::surface()).child(page));
    }
    if s.route == Route::Accounts && s.player_profile.is_none()
        && let Some(page)=account_view::collection_page(s,(window_width-if s.collapsed {92.}else{260.}).max(0.))
    {
        return col().grow(1.).min_w(0.).h_full().gap(t::step(3.))
            .child(toolbar).child(page);
    }
    if s.route == Route::Watchlist && s.player_profile.is_none() {
        return col().grow(1.0).min_w(0.0).h_full().gap(t::step(3.0))
            .child(toolbar).child(watchlist_view::page(s,(window_width-if s.collapsed {92.} else {260.}).max(0.)));
    }
    let is_report = s.player_profile.is_none()
        && s.route == Route::ValorantProfile
        && s.valorant_profile.abyss_selected();
    let profile_frame = preview_profile_shell::shown(s);
    let content = if let Some(p) = &s.player_profile {
        player_preview::view(s, p)
    } else {
        match s.route {
            Route::Accounts => account_view::view(s),
            Route::Search => search_view(s),
            Route::Watchlist => unreachable!("watchlist owns its shared frame"),
            Route::Current => current_view(s),
            Route::Settings => settings_view(s, (window_width - if s.collapsed {92.} else {260.} - 48.).max(0.)),
            Route::RiotProfile => preview_riot_profile::view(s),
            Route::LeagueProfile => rune_lol_profile::view(s),
            Route::ValorantProfile => rune_val_profile::view(s, window_width),
            Route::TftProfile => rune_tft_profile::view(s),
        }
    };
    let title = if s.player_profile.is_some() {
        player_preview::TITLE[s.language]
    } else {
        match s.route {
            Route::Current => s
                .live
                .as_deref()
                .map(live_preview::Live::title)
                .unwrap_or(labels::NAV_LABELS[s.language][s.route.index()]),
            Route::RiotProfile => "Riot",
            Route::LeagueProfile => "League of Legends",
            Route::ValorantProfile => "VALORANT",
            Route::TftProfile => "Teamfight Tactics",
            _ => labels::NAV_LABELS[s.language][s.route.index()],
        }
    };
    let caption = workspace_heading(title,if s.route==Route::Search && s.player_profile.is_none(){22.}else{24.},600.)
        .role("heading").level(1);
    let mut heading = row().key("page-title").w_full().h(64.0).px(24.0).center_y();
    if let Some(game) = s
        .live
        .as_ref()
        .filter(|_| s.route == Route::Current && s.player_profile.is_none())
    {
        if let Some(game_mark) = live_preview::game_icon(s, game) {
            heading = heading.child(game_mark).child(el().w(12.0));
        }
        heading = heading.h(81.).child(
            col().min_w(0.)
                .child(caption.truncate())
                .child(subdued(game.short_mode(s.language))),
        );
        if let Some(score)=live_preview::score_header(game) { heading=heading.child(el().grow(1.)).child(score); }
    } else {
        heading = heading.child(caption);
    }
    if s.player_profile.is_none() && s.route == Route::Search {
        heading = heading.child(el().w(12.)).child(peaks_rune::native_watchlist::experimental_badge(s.language));
    }
    if s.player_profile.is_none() && s.route == Route::Current {
        let private = s.accounts.private_mode();
        let label = labels::PRIVACY_LABELS[s.language][1];
        heading = heading.child(el().grow(1.0));
        if let Some(recap) = preview_report_flow::button(s) {
            heading = heading.child(recap).child(el().w(8.0));
        }
        if let Some(game)=s.live.as_ref() {heading=heading.child(live_preview::telemetry(game,s.language)).child(el().w(12.));}
        heading = heading
            .child(live_preview::controls(s))
            .child(el().w(8.0))
            .child(
                action("live-preview-streamer", label)
                    .size(30.0, 18.0)
                    .px(0.0)
                    .radius(9.0)
                    .child(el().absolute(if private {14.} else {2.},2.).size(14.,14.).radius(7.).fill(rune::Color::srgb(0xfafafa)))
                    .fill(if private { rune::Color::srgb(0xc9c6c0) } else { rune::Color::srgb(0x505054) })
                    .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                        tx.instant();
                        s.set_preview_private(!s.accounts.private_mode());
                    }),
            );
    }
    let content = if profile_frame {
        col()
            .grow(1.0)
            .min_h(0.0)
            .pl(25.0)
            .pr(35.0)
            .pt(24.0)
            .child(content)
    } else {
        col()
            .grow(1.0)
            .min_h(0.0)
            .px(if is_report { 16.0 } else { 24.0 })
            .py(if is_report { 16.0 } else { 24.0 })
            .child(content)
    };
    let page = if s.route==Route::Search && s.player_profile.is_none(){panel().key("preview-search-page")}else{panel()};
    let page = page.grow(1.0)
        .min_w(0.0)
        .fill(if profile_frame {
            preview_profile_shell::surface(s.route)
        } else {
            t::surface()
        })
        .child(if is_report {
            preview_abyss_report::heading(s)
        } else if profile_frame {
            preview_profile_shell::heading(s)
        } else {
            heading
        })
        .child(el().w_full().h(1.0).fill(t::edge()))
        .child(content);
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(t::step(3.0))
        .child(toolbar)
        .child(page)
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>) -> El {
    // Never force motion on when the system has requested reduced motion.
    if s.app_preferences.reduce_motion {
        cx.reduced_motion(true);
    }
    let root = workspace_row()
        .key("preview-workspace-capture")
        .px(t::step(3.0))
        .py(t::step(3.0))
        .gap(t::step(3.0));
    if s.is_locked() {
        workspace_row().child(locked_view(s))
    } else {
        let base = root
            .child(navigation(s))
            .child(surface(s, cx.window_width()));
        if s.route == Route::Accounts
            && let Some(overlay) = account_view::game_choice(s)
        {
            return base.child(overlay);
        }
        if s.route == Route::Accounts
            && let Some(overlay) = account_view::enrollment_overlay(s)
        {
            return base.child(overlay);
        }
        if let Some(overlay) = account_view::context_overlay(s) {
            return base.child(overlay);
        }
        if let Some(overlay) = account_view::edit_overlay(s) {
            return base.child(overlay);
        }
        if let Some(overlay) = preview_poster_flow::overlay(s) {
            return base.child(overlay);
        }
        if let Some(overlay) = preview_report_flow::overlay(s) {
            return base.child(overlay);
        }
        if let Some(overlay) = preview_abyss_report::tag_overlay(s) {
            return base.child(overlay);
        }
        if let Some(overlay) = preview_updates_flow::overlay(s) {
            base.child(overlay)
        } else {
            base
        }
    }
}
