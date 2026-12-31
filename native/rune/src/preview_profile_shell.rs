//! Game profile chrome shared only by the synthetic account's profile pages.
use crate::{
    AccountPhase, Operation, Route, Shell, account_view, action, body, subdued, theme as t,
};
use rune::{Color, El, Tx, col, el, row};
use peaks_rune::native_profile_visuals::{Glyph, glyph};
pub(crate) fn shown(s: &Shell) -> bool {
    s.player_profile.is_none()
        && !(s.route == Route::ValorantProfile && s.valorant_profile.has_detail())
        && matches!(
            s.route,
            Route::RiotProfile | Route::ValorantProfile | Route::LeagueProfile | Route::TftProfile
        )
}
pub(crate) fn surface(route: Route) -> Color {
    Color::srgb(match route {
        Route::RiotProfile => 0x101113,
        Route::ValorantProfile => 0x0e141e,
        Route::LeagueProfile => 0x0c1820,
        Route::TftProfile => 0x161221,
        _ => 0x101113,
    })
}
fn focus_keys(route: Route) -> Option<(&'static str, &'static str)> {
    match route {
        Route::RiotProfile => Some(("profile-game-account", "open-riot-profile")),
        Route::ValorantProfile => Some(("profile-game-valorant", "open-valorant-profile")),
        Route::LeagueProfile => Some(("profile-game-league", "open-league-profile")),
        Route::TftProfile => Some(("profile-game-tft", "open-tft-profile")),
        _ => None,
    }
}

/// Preserve focus modality across the mounted view. A pointer activation can
/// move focus without a ring; keyboard activation keeps the current cue.
pub(crate) fn enter(s: &mut Shell, tx: &mut Tx, route: Route) {
    let Some((tab, _)) = focus_keys(route) else {
        return;
    };
    if s.route == route {
        return;
    }
    let ring = tx.focus_visible();
    s.navigate(route);
    if s.route == route && shown(s) {
        tx.focus_when_shown_in("profile-game-switch", tab, ring);
    }
}

fn manage_account(s: &mut Shell, tx: &mut Tx) {
    let Some((_, shortcut)) = focus_keys(s.route) else {
        return;
    };
    let ring = tx.focus_visible();
    account_view::open_profile_account(s);
    if s.route == Route::Accounts {
        tx.focus_when_shown_in("account-detail-owned", shortcut, ring);
    }
}

fn game_icon(s: &Shell, game: Option<usize>, size: f32, active:bool) -> El {
    let art=account_view::profile_icon(s,game,size);
    if active { art } else {art.pixels_tint(Color::srgb(0x656567))}
}

pub(crate) fn heading(s: &Shell) -> El {
    let l = s.language;
    let group = ["Game profiles", "Profils de jeu", "게임 프로필"][l];
    let riot = ["Riot profile", "Profil Riot", "라이엇 프로필"][l];
    let riot_active = s.route == Route::RiotProfile;
    let manage = ["Manage account", "Gérer le compte", "계정 관리"][l];
    let refresh = [
        "Refresh demo data",
        "Rafraîchir les données fictives",
        "데모 데이터 새로고침",
    ][l];
    let mut rail = row()
        .key("profile-game-switch")
        .role("group")
        .label(group)
        .h(42.)
        .px(2.)
        .gap(0.)
        .radius(20.)
        .fill(Color::srgb(0x151619))
        .center_y()
        .child(
            action("profile-game-account", riot)
                .size(44., 38.)
                .px(0.)
                .radius(11.)
                .checked(riot_active)
                .fill(Color::srgb(if riot_active { 0x2a2a2d } else { 0x151619 }))
                .child(
                    game_icon(s,None,17.,riot_active),
                )
                .on_press(|s: &mut Shell, tx: &mut Tx| enter(s, tx, Route::RiotProfile)),
        );
    for (route, key, name, id) in [
        (
            Route::ValorantProfile,
            "profile-game-valorant",
            "VALORANT",
            1,
        ),
        (
            Route::LeagueProfile,
            "profile-game-league",
            "League of Legends",
            0,
        ),
        (
            Route::TftProfile,
            "profile-game-tft",
            "Teamfight Tactics",
            2,
        ),
    ] {
        let active = s.route == route;
        let mut ch = action(key, name)
            .size(44., 38.)
            .px(0.)
            .radius(11.)
            .checked(active)
            .fill(Color::srgb(if active { 0x2a2a2d } else { 0x151619 }))
            .child(
                game_icon(s,Some(id),22.,active),
            );
        if !active {
            ch = ch.on_press(move |s: &mut Shell, tx: &mut Tx| enter(s, tx, route));
        }
        rail = rail.child(ch);
    }
    let busy = matches!(s.account_phase,AccountPhase::Pending(job) if job.operation==Operation::Activity("account-a"));
    let failed = matches!(s.account_phase,AccountPhase::Failed(job) if job.operation==Operation::Activity("account-a"));
    let status = if failed {
        col().child(
            subdued(
                [
                    "Demo data could not be refreshed",
                    "Données fictives non rafraîchies",
                    "데모 데이터를 새로고칠 수 없음",
                ][l],
            )
            .role("status"),
        )
    } else {
        el()
    };
    row()
        .key("page-title")
        .h(68.)
        .w_full()
        .min_w(0.)
        .px(24.)
        .gap(8.)
        .center_y()
        .child(rail)
        .child(el().grow(1.0))
        .child(status)
        .child(
            action("profile-manage-account", manage)
                .size(34., 34.)
                .px(0.)
                .fill(surface(s.route))
                .child(glyph(Glyph::Sliders,16.,t::primary()))
                .help(manage)
                .on_press(manage_account),
        )
        .child(
            action("profile-refresh-demo", refresh)
                .size(34., 34.)
                .px(0.)
                .radius(13.)
                .disabled(busy)
                .border(1., t::edge())
                .child(if busy { body("…") } else { glyph(Glyph::Refresh,20.,t::primary()) })
                .help(refresh)
                .on_press(|s: &mut Shell| {
                    if s.route == Route::RiotProfile {
                        s.request_riot_profile();
                    } else {
                        s.request_account(Operation::Activity("account-a"));
                    }
                }),
        )
}
