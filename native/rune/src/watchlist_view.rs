//! Offline preview of followed players. A production adapter must supply the
//! Electron state projection before this view can read or mutate real follows.

use crate::{PLAYERS, Shell, action, body, panel, subdued, theme as t};
use peaks_rune::{
    native_preview_art::PreviewArt, native_rank_art::RankArt, native_watchlist as ui,
};
use rune::{Color, El, Image, SurfaceFit, TextEdit, Tx, col, el, row};
use std::sync::OnceLock;

const BACK: [&str; 3] = [
    "Back to watchlist",
    "Retour aux joueurs suivis",
    "관심 플레이어로 돌아가기",
];
const DETAILS: [&str; 3] = ["Player overview", "Aperçu du joueur", "플레이어 개요"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlayerId {
    First,
    Second,
    Third,
}

impl PlayerId {
    const ALL: [Self; PLAYERS.len()] = [Self::First, Self::Second, Self::Third];

    const fn index(self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => 1,
            Self::Third => 2,
        }
    }

    fn key(self) -> &'static str {
        ["watch-player-1", "watch-player-2", "watch-player-3"][self.index()]
    }

    fn name(self, language: usize, hide_ids: bool) -> &'static str {
        const ALIASES: [[&str; 3]; 3] = [
            ["Player 1", "Joueur 1", "플레이어 1"],
            ["Player 2", "Joueur 2", "플레이어 2"],
            ["Player 3", "Joueur 3", "플레이어 3"],
        ];
        if hide_ids {
            ALIASES[self.index()][language]
        } else {
            PLAYERS[self.index()].name
        }
    }
}

pub(crate) struct State {
    filter: TextEdit,
    followed: Vec<PlayerId>,
    selected: Option<PlayerId>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            filter: TextEdit::new(""),
            followed: PlayerId::ALL.to_vec(),
            selected: None,
        }
    }
}

impl State {
    pub(crate) fn reset_editors(&mut self) {
        // Reset the model, not just its visible text: the prior query must not
        // survive in input selection, IME composition or undo history.
        self.filter = TextEdit::new("");
        self.selected = None;
    }

    pub(crate) fn total(&self) -> usize {
        self.followed.len()
    }

    pub(crate) fn follows(&self, id: usize) -> bool {
        self.followed.iter().any(|p| p.index() == id)
    }

    pub(crate) fn replace_followed(&mut self, ids: &[usize]) {
        self.followed = ids
            .iter()
            .filter_map(|&j| PlayerId::ALL.get(j).copied())
            .collect();
        if self.selected.is_some_and(|id| !self.followed.contains(&id)) {
            self.selected = None;
        }
    }

    fn visible(&self, language: usize, hide_ids: bool) -> Vec<PlayerId> {
        let term = self.filter.text.trim().to_lowercase();
        self.followed
            .iter()
            .copied()
            .filter(|&id| {
                id.name(language, hide_ids)
                    .to_lowercase()
                    .contains(term.as_str())
            })
            .collect()
    }
}

// These ages are the literal static values of the original Electron
// fixture (renderer/bridge.ts), not an inferred cache age or fresh lookup.
const FIXTURE_CACHE_AGES: [[&str; 3]; 3] = [
    ["Live cache", "Live cache", "Live cache"],
    ["12 min ago", "Il y a 12 minutes", "12분 전"],
    ["1h ago", "Il y a 1 heure", "1시간 전"],
];
// Only game/rank associations proved by the bundled Electron fixture. The
// first fixture's primary game is LoL, but its RR/Immortal/Radiant ranks are
// VALORANT: show the known rank art and the stated associated-game icons,
// never construct a second game's rank from those labels.
#[derive(Clone, Copy)]
enum Game {
    League,
    Valorant,
    Tft,
}
impl Game {
    fn name(self) -> &'static str {
        match self {
            Self::League => "League of Legends",
            Self::Valorant => "VALORANT",
            Self::Tft => "Teamfight Tactics",
        }
    }
    fn slot(self) -> usize {
        match self {
            Self::League => 6,
            Self::Valorant => 7,
            Self::Tft => 8,
        }
    }
}
struct FixtureArt([Option<Image>; 9]);
fn fixture_art() -> &'static FixtureArt {
    static ART: OnceLock<FixtureArt> = OnceLock::new();
    ART.get_or_init(|| {
        FixtureArt(crate::profile_art::decode([
            (RankArt::ValImmortal2.bytes(), 56.),
            (RankArt::ValRadiant.bytes(), 56.),
            (RankArt::LeagueMaster.bytes(), 56.),
            (RankArt::LeagueGrandmaster.bytes(), 56.),
            (RankArt::ValAscendant1.bytes(), 56.),
            (RankArt::ValImmortal1.bytes(), 56.),
            (PreviewArt::LeagueGameMark.bytes(), 16.),
            (PreviewArt::ValGameMark.bytes(), 16.),
            (PreviewArt::TftGameMark.bytes(), 16.),
        ]))
    })
}
fn badge(slot: usize, side: f32, label: &str) -> El {
    let tile = el()
        .size(side, side)
        .shrink_by(0.)
        .role("img")
        .label(label.to_owned());
    match fixture_art().0[slot].as_ref() {
        Some(image) => tile.pixels_fit(image.pixels(), SurfaceFit::Fit),
        // Missing artwork never removes the actual localized rank name.
        None => tile,
    }
}
fn game_mark(game: Game, side: f32) -> El {
    badge(game.slot(), side, game.name())
}
fn games(id: PlayerId) -> &'static [Game] {
    match id {
        PlayerId::First => &[Game::League, Game::Valorant],
        PlayerId::Second => &[Game::League, Game::Tft],
        PlayerId::Third => &[Game::Valorant],
    }
}
fn rank_game(id: PlayerId) -> Game {
    match id {
        PlayerId::Second => Game::League,
        _ => Game::Valorant,
    }
}
fn rank_parts(label: &str) -> (&str, Option<&str>) {
    if let Some((rank, rating)) = label.split_once(" · ") {
        return (rank, Some(rating));
    }
    if let Some((rank, rating)) = label.rsplit_once(' ').filter(|(_, r)| r.starts_with('#')) {
        return (rank, Some(rating));
    }
    (label, None)
}
fn rank_block(id: PlayerId, peak: bool, l: usize, compact: bool) -> El {
    let [current, best] = PLAYERS[id.index()].rank_labels[l];
    let (rank, rating) = rank_parts(if peak { best } else { current });
    let title = ui::LABELS[l][if peak { 2 } else { 1 }];
    let game = rank_game(id);
    let slot = id.index() * 2 + usize::from(peak);
    let mut ink = col()
        .min_w(0.)
        .grow(1.)
        .gap(3.)
        .child(
            row()
                .center_y()
                .gap(5.)
                .child(game_mark(game, 14.))
                .child(ui::copy(title, 10., 500., t::secondary()).truncate_fade()),
        )
        .child(ui::copy(rank, 11.5, 600., t::primary()).truncate_fade());
    if let Some(value) = rating {
        ink = ink.child(ui::copy(value, 12.5, 650., t::primary()).truncate_fade());
    }
    row()
        .key(format!(
            "watch-rank-{}-{}",
            id.index() + 1,
            if peak { "peak" } else { "current" }
        ))
        .role("group")
        .label(format!(
            "{title}, {}, {rank}{}",
            game.name(),
            rating.map(|v| format!(", {v}")).unwrap_or_default()
        ))
        .min_w(0.)
        .grow(1.)
        .max_w(if compact { 160. } else { 195. })
        .center_y()
        .gap(if compact { 5. } else { 9. })
        .child(badge(slot, if compact { 44. } else { 56. }, rank))
        .child(ink)
}
fn avatar(name: &str, hidden: bool) -> El {
    let initials = if hidden {
        name.chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .collect::<String>()
    } else {
        name.split('#')
            .next()
            .unwrap_or(name)
            .chars()
            .take(2)
            .flat_map(char::to_uppercase)
            .collect::<String>()
    };
    row()
        .size(48., 48.)
        .shrink_by(0.)
        .radius(24.)
        .center()
        .fill(Color::srgb(0x4c4c4e))
        .child(ui::copy(initials, 16., 500., t::primary()))
        .a11y_hidden()
}
fn player_summary(id: PlayerId, l: usize, hide_ids: bool, width: f32) -> El {
    let name = id.name(l, hide_ids);
    let player = &PLAYERS[id.index()];
    let compact = width < 620.;
    let mut game_marks = row().gap(5.).center_y();
    for &game in games(id) {
        game_marks = game_marks.child(game_mark(game, 14.));
    }
    // Separate actual metadata instead of generating punctuation-delimited strings.
    let mut meta = row()
        .gap(8.)
        .center_y()
        .min_w(0.)
        .child(ui::copy(player.region, 10.5, 500., t::secondary()))
        .child(
            ui::copy(
                FIXTURE_CACHE_AGES[id.index()][l],
                10.5,
                400.,
                t::secondary(),
            )
            .min_w(0.)
            .truncate_fade(),
        );
    meta = meta.child(game_marks);
    let ranks = row()
        .w_full()
        .min_w(0.)
        .center_y()
        .gap(if compact { 8. } else { 12. })
        .child(rank_block(id, false, l, compact))
        .child(rank_block(id, true, l, compact));
    row()
        .w_full()
        .min_w(0.)
        .min_h(126.)
        .px(if compact { 10. } else { 12. })
        .py(14.)
        .gap(12.)
        .center_y()
        .child(avatar(name, hide_ids))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(7.)
                .child(ui::copy(name, 14., 600., t::primary()).truncate_fade())
                .child(meta)
                .child(ranks),
        )
}
fn player_label(id: PlayerId, l: usize, hide_ids: bool) -> String {
    let player = &PLAYERS[id.index()];
    let [current, peak] = player.rank_labels[l].map(rank_parts);
    let fmt = |(rank, rating): (&str, Option<&str>)| {
        rating
            .map(|r| format!("{rank}, {r}"))
            .unwrap_or_else(|| rank.to_owned())
    };
    format!(
        "{}, {}, {}, {}, {}, {}, {}",
        id.name(l, hide_ids),
        player.region,
        FIXTURE_CACHE_AGES[id.index()][l],
        ui::LABELS[l][1],
        fmt(current),
        ui::LABELS[l][2],
        fmt(peak)
    )
}
fn list_row(s: &Shell, id: PlayerId, language: usize, hide_ids: bool, width: f32) -> El {
    use crate::preview_follow::Intent;
    let name = id.name(language, hide_ids);
    let open = move |s: &mut Shell, tx: &mut Tx| {
        s.watchlist.selected = Some(id);
        tx.focus("watch-back", true);
    };
    let main = ui::player_button(
        id.key(),
        player_label(id, language, hide_ids),
        player_summary(id, language, hide_ids, width),
    )
    .grow(1.)
    .on_press(open);
    let label = if s.follow_failed {
        ["Retry", "Réessayer", "다시 시도"][language].to_owned()
    } else {
        format!(
            "{} {name}",
            ["Unwatch", "Ne plus suivre", "관찰 해제"][language]
        )
    };
    let mut star = ui::saved_star();
    if hide_ids {
        star = star.a11y_hidden();
    } else if s.follow_pending.is_some() {
        star = star
            .role("status")
            .label(["Updating.", "Mise à jour.", "업데이트 중"][language]);
    } else {
        let intent = if s.follow_failed {
            Intent::Read
        } else {
            Intent::Toggle(id.index())
        };
        star = star
            .key(format!("watch-unwatch-{}", id.index() + 1))
            .role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
            .focus_border(t::accent())
            .hover_fill(t::muted())
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                // The row may disappear after acknowledgement. Restore a
                // stable focus point immediately rather than indexing a
                // stale list. Request ownership stays in the existing Shell.
                s.request_follow(intent);
                tx.focus("preview-watchlist-heading", tx.focus_visible());
            });
    }
    // Main row and star are separate hit regions; no nested button or
    // click propagation can accidentally toggle while opening a profile.
    row()
        .w_full()
        .min_w(0.)
        .center_y()
        .gap(4.)
        .pr(5.)
        .child(main)
        .child(star)
        .child(
            row()
                .size(32., 32.)
                .center()
                .role("button")
                .label(format!(
                    "{} {name}",
                    ["Profile", "Profil", "프로필"][language]
                ))
                .tab_index(-1)
                .focusable(true)
                .press_on_return()
                .focus_border(t::accent())
                .on_press(open)
                .child(ui::icon(ui::Glyph::ChevronRight, 14., t::secondary())),
        )
}

pub(crate) fn follow_control(s: &Shell, index: usize, key: &'static str) -> El {
    use crate::preview_follow::Intent;
    let l = s.language;
    let label = if s.follow_failed {
        ["Retry", "Réessayer", "다시 시도"][l]
    } else if s.watchlist.follows(index) {
        ["Unfollow", "Ne plus suivre", "팔로우 취소"][l]
    } else {
        ["Follow", "Suivre", "팔로우"][l]
    };
    if s.follow_pending.is_some() {
        return row()
            .role("status")
            .px(8.0)
            .child(subdued(["Updating…", "Mise à jour…", "업데이트 중"][l]));
    }
    let intent = if s.follow_failed {
        Intent::Read
    } else {
        Intent::Toggle(index)
    };
    action(key, label)
        .child(body(label))
        .on_press(move |s: &mut Shell| s.request_follow(intent))
}

fn details(s: &Shell, id: PlayerId, language: usize, hide_ids: bool, width: f32) -> El {
    let mut group = col()
        .key("watch-details")
        .w_full()
        .gap(t::step(3.0))
        .child(
            row().child(
                action("watch-back", BACK[language])
                    .focus_border(t::accent())
                    .gap(6.)
                    .child(ui::icon(ui::Glyph::ChevronLeft, 14., t::secondary()))
                    .child(body(BACK[language]))
                    .on_press(move |s: &mut Shell, tx: &mut Tx| {
                        s.watchlist.selected = None;
                        tx.focus(id.key(), true);
                    }),
            ),
        )
        .child(
            panel()
                .px(t::step(4.0))
                .py(t::step(3.0))
                .child(
                    ui::copy(DETAILS[language], 12., 500., t::secondary())
                        .role("heading")
                        .level(2),
                )
                .child(player_summary(id, language, hide_ids, width)),
        );
    if !hide_ids {
        let profile = ["Profile", "Profil", "\u{D504}\u{B85C}\u{D544}"][language];
        group = group.child(
            row()
                .gap(8.0)
                .child(follow_control(s, id.index(), "watch-toggle-follow"))
                .child(
                    action("watch-open-player", profile)
                        .child(body(profile))
                        .on_press(move |s: &mut Shell| {
                            s.open_player_preview(PLAYERS[id.index()].name)
                        }),
                ),
        );
    }
    group
}

fn toolbar(s: &Shell) -> Option<El> {
    let l = s.language;
    let state = &s.watchlist;
    if state.selected.is_some() || state.followed.is_empty() {
        return None;
    }
    let input = ui::filter_box(&state.filter, "watch-filter", l)
        .on_edit(|s: &mut Shell| &mut s.watchlist.filter)
        .on_input_change(|s: &mut Shell, _| s.watchlist.selected = None);
    let clear = (!state.filter.text.is_empty()).then(|| {
        ui::clear_button("watch-clear", l).on_press(|s: &mut Shell, tx: &mut Tx| {
            s.watchlist.reset_editors();
            tx.focus("watch-filter", true);
        })
    });
    Some(ui::filter_bar(input, clear))
}

pub(crate) fn view(s: &Shell, hide_ids: bool, width: f32) -> El {
    let l = s.language;
    let state = &s.watchlist;
    let ids = state.visible(l, hide_ids);
    if let Some(id) = state.selected.filter(|id| ids.contains(id)) {
        return details(s, id, l, hide_ids, width);
    }
    let results = if ids.is_empty() {
        let empty = state.followed.is_empty();
        let card = ui::status_card(
            "watch-status",
            if empty {
                ui::EMPTY[l]
            } else {
                ui::LABELS[l][3]
            },
            empty,
        );
        if empty {
            card
        } else {
            card.child(
                action("watch-clear-empty", ui::CLEAR[l])
                    .child(body(ui::CLEAR[l]))
                    .on_press(|s: &mut Shell, tx: &mut Tx| {
                        s.watchlist.reset_editors();
                        tx.focus("watch-filter", true);
                    }),
            )
        }
    } else {
        let mut results = col()
            .w_full()
            .min_w(0.)
            .key("watch-results")
            .role("list")
            .label(ui::TITLES[l])
            .radius(16.)
            .border(1., t::edge())
            .px(6.)
            .py(3.);
        for (i, id) in ids.into_iter().enumerate() {
            if i > 0 {
                results = results.child(el().w_full().h(1.).fill(t::edge()).a11y_hidden());
            }
            results = results.child(
                row()
                    .w_full()
                    .role("listitem")
                    .child(list_row(s, id, l, hide_ids, width)),
            );
        }
        results
    };
    col().w_full().child(results)
}

pub(crate) fn page(s: &Shell, width: f32) -> El {
    ui::screen(
        "preview-watchlist-page",
        "preview-watchlist-heading",
        s.language,
        Some(s.watchlist.total()),
        toolbar(s),
        view(s, s.accounts.private_mode(), width),
        width,
    )
}
#[cfg(test)]
#[path = "../qa/shared_watchlist_capture.rs"]
mod shared_capture;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Route, preview_app};
    use rune::{Env, Key, KeyEvent, Mods, Runtime, rune_a11y::Action};

    fn preview(small: bool) -> Runtime<Shell> {
        let size = if small {
            (760.0, 480.0)
        } else {
            (1080.0, 680.0)
        };
        let mut rt = preview_app().headless_runtime(
            size,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        rt.update(|s, _| s.route = Route::Watchlist);
        rt.frame(0.0);
        rt
    }

    fn press(rt: &mut Runtime<Shell>, id: &str, time: f64) {
        let (x, y) = rt.find(id).expect("fixture control should be available");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(time);
    }

    #[test]
    fn watchlist_preview_reference_capture_and_filtered_state() {
        let mut rt = preview(false);
        rt.update(|s, _| {
            s.language = 1;
            s.collapsed = false;
        });
        rt.frame(0.017);
        let tree = rt.accessibility_json().to_string();
        for value in [
            "quietly#EUW",
            "lumen#soft",
            "nori#000",
            "Radiant",
            "#418",
            "Grand maître",
            "421 LP",
        ] {
            assert!(tree.contains(value), "missing {value}");
        }
        shared_capture::capture_in(
            &mut rt,
            "preview-watchlist-page",
            "preview-watchlist-all.rgba",
            "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
        );
        shared_capture::capture_in(
            &mut rt,
            "preview-workspace-capture",
            "15-watchlist.rgba",
            "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
        );
        rt.update(|s, _| {
            s.watchlist.filter.replace_text("nori");
        });
        rt.step_headless(0.017);
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("nori#000") && !tree.contains("quietly#EUW"));
        shared_capture::capture_in(
            &mut rt,
            "preview-watchlist-page",
            "preview-watchlist-filtered.rgba",
            "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
        );
        assert!(rt.accessibility_action("watch-player-3", Action::Click, None));
        rt.step_headless(0.017);
        shared_capture::capture_in(
            &mut rt,
            "preview-workspace-capture",
            "watchlist-saved-detail.rgba",
            "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
        );
    }

    #[test]
    fn star_uses_existing_fixture_toggle_without_opening_detail() {
        let mut rt = preview(false);
        assert!(rt.accessibility_action("watch-unwatch-1", Action::Click, None));
        rt.step_headless(0.017);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while rt.state.follow_pending.is_some() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
            rt.step_headless(0.017);
        }
        assert!(!rt.state.follow_failed);
        assert_eq!(rt.state.watchlist.total(), 2);
        assert!(!rt.state.watchlist.follows(0));
        assert!(rt.state.watchlist.selected.is_none());
        assert!(rt.find("watch-unwatch-1").is_none());
        rt.update(|s, _| s.set_preview_private(true));
        rt.step_headless(0.017);
        assert!(!rt.accessibility_action("watch-unwatch-2", Action::Click, None));
        assert_eq!(rt.state.watchlist.total(), 2);
    }

    #[test]
    fn filter_preserves_stable_order_and_only_matches_the_displayed_name() {
        let mut s = State::default();
        assert_eq!(s.visible(0, false), PlayerId::ALL);
        s.filter.replace_text("  QuIeTlY#EuW ");
        assert_eq!(s.visible(0, false), [PlayerId::First]);
        assert!(s.visible(0, true).is_empty());
        s.filter.replace_text(" 플레이어 2 ");
        assert_eq!(s.visible(2, true), [PlayerId::Second]);
        assert!(s.visible(2, false).is_empty());
    }

    #[test]
    fn keyboard_accessible_rows_open_and_return_without_losing_filter() {
        let mut rt = preview(true);
        rt.update(|s, _| s.watchlist.filter.replace_text("LUMEN"));
        rt.frame(1.0 / 60.0);
        assert!(rt.find("watch-player-1").is_none());
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("lumen#soft"));
        assert!(tree.contains("Actuel") && tree.contains("Maître") && tree.contains("184 LP"));
        assert!(rt.accessibility_action("watch-player-2", Action::Focus, None));
        rt.frame(2.0 / 60.0);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.watchlist.selected, Some(PlayerId::Second));
        assert!(rt.find("watch-back").is_some());
        assert!(rt.find("watch-filter").is_none());
        // The row moved focus to Back, so Enter returns without a click.
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(4.0 / 60.0);
        assert_eq!(rt.state.watchlist.selected, None);
        assert_eq!(rt.state.watchlist.filter.text.as_str(), "LUMEN");
        assert!(rt.find("watch-player-2").is_some());
        assert!(rt.find("watch-player-1").is_none());
    }

    #[test]
    fn empty_collection_and_no_match_surface_distinct_localized_status() {
        let mut rt = preview(false);
        for l in 0..3 {
            rt.update(|s, _| {
                s.language = l;
                s.watchlist.followed = PlayerId::ALL.to_vec();
                s.watchlist.filter.replace_text("unknown#DEMO");
            });
            rt.frame((1 + l * 3) as f64 / 60.0);
            let tree = rt.accessibility_json().to_string();
            assert!(tree.contains(ui::LABELS[l][3]));
            assert!(tree.contains("live-polite"));
            rt.update(|s, _| {
                s.watchlist.followed.clear();
                s.watchlist.reset_editors();
            });
            rt.frame((2 + l * 3) as f64 / 60.0);
            assert!(rt.accessibility_json().to_string().contains(ui::EMPTY[l]));
        }
    }

    #[test]
    fn clear_and_privacy_transitions_do_not_reveal_stale_ids() {
        let mut rt = preview(false);
        rt.update(|s, _| s.watchlist.filter.replace_text("quietly#EUW"));
        rt.frame(1.0 / 60.0);
        press(&mut rt, "watch-clear", 2.0 / 60.0);
        assert!(rt.state.watchlist.filter.text.is_empty());
        assert!(rt.find("watch-player-3").is_some());
        rt.update(|s, _| {
            s.watchlist.filter.replace_text("quietly#EUW");
            s.watchlist.selected = Some(PlayerId::First);
            s.set_preview_private(true);
        });
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.watchlist.selected, None);
        assert!(rt.find("watch-back").is_none());
        let tree = rt.accessibility_json().to_string();
        for player in &PLAYERS {
            assert!(!tree.contains(player.name));
        }
        assert!(tree.contains("Joueur 1"));
        press(&mut rt, "watch-player-1", 4.0 / 60.0);
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("Joueur 1"));
        assert!(!tree.contains("quietly#EUW"));
    }
    #[test]
    fn watchlist_ranks_have_exact_local_art_and_controls_at_both_widths() {
        assert!(fixture_art().0.iter().all(Option::is_some));
        for (width, height, capture) in [
            (1072., 700., "watchlist-redesign-1072.rgba"),
            (1440., 900., "watchlist-redesign-1440.rgba"),
        ] {
            let mut rt = preview_app().headless_runtime((width, height), Env::new(true, 1.));
            rt.update(|s, _| {
                s.route = Route::Watchlist;
                s.language = 1;
                s.collapsed = false;
            });
            rt.frame(0.0);
            rt.step_headless(0.017);
            let tree = rt.accessibility_json().to_string();
            assert!(
                tree.contains("VALORANT")
                    && tree.contains("League of Legends")
                    && tree.contains("Teamfight Tactics")
            );
            assert!(tree.contains("112 RR") && tree.contains("421 LP") && tree.contains("#418"));
            assert!(
                !tree.contains(" · "),
                "watchlist labels must not use middle dots"
            );
            for id in 1..=3 {
                assert!(rt.find(&format!("watch-rank-{id}-current")).is_some());
                assert!(rt.find(&format!("watch-rank-{id}-peak")).is_some());
                assert!(rt.find(&format!("watch-unwatch-{id}")).is_some());
            }
            shared_capture::capture_in(
                &mut rt,
                "preview-workspace-capture",
                capture,
                "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
            );
        }
    }
}
