//! Search rendering and input events; request ownership stays in Shell.
use crate::preview_widgets::search_status;
use crate::{
    PLAYERS, Route, SearchPhase, Shell, action, body, labels, panel, player_line, player_preview,
    preview_follow, theme as t, watchlist_view,
};
use peaks_rune::{bridge_client::BridgeError, native_watchlist as ui};
use rune::{Color, El, Tx, col, el, row, text_input, tok::TextStyle};

pub(crate) const SCOPE: &str = "preview-search-surface";
const INPUT: &str = "riot-id";

fn result_button_key(row: usize) -> String {
    if row == 0 {
        "search-open-player".into()
    } else {
        format!("search-open-player-{row}")
    }
}

/// The position is meaningful only in the same acknowledgement and text.
/// No Riot ID or profile lookup result is copied into the focus target.
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    query: u64,
    row: usize,
}

impl Origin {
    fn matching_button(self, ready: Option<(u64, &str, usize)>, input: &str) -> Option<String> {
        let (query, text, rows) = ready?;
        (query == self.query && text == input.trim() && self.row < rows)
            .then(|| result_button_key(self.row))
    }

    pub(crate) fn focus_key(self, s: &Shell) -> String {
        let ready = match &s.search {
            SearchPhase::Ready(job, hits) if s.route == Route::Search => {
                Some((job.id, job.text.as_str(), hits.len()))
            }
            _ => None,
        };
        self.matching_button(ready, &s.query.text)
            .unwrap_or_else(|| INPUT.into())
    }
}

const SEARCH_LOADING: [&str; 3] = ["Searching…", "Recherche en cours…", "검색 중…"];
const SEARCH_UNAVAILABLE: [&str; 3] = [
    "Unable to search right now. Try again in a moment.",
    "Recherche indisponible pour le moment. Réessaie dans un instant.",
    "지금은 검색할 수 없습니다. 잠시 후 다시 시도하세요.",
];
const SEARCH_INPUT_ERROR: [&str; 3] = [
    "Enter a shorter player name without line breaks.",
    "Saisis un nom de joueur plus court, sans saut de ligne.",
    "줄 바꿈 없이 더 짧은 플레이어 이름을 입력하세요.",
];

const PRIVATE_SEARCH: [&str; 3] = [
    "Search is hidden while preview Streamer Mode is on.",
    "La recherche est masquée pendant le mode streamer de la démo.",
    "미리보기 스트리머 모드에서는 검색이 숨겨집니다.",
];

pub(crate) fn search_view(s: &Shell) -> El {
    if s.accounts.private_mode() {
        return panel().child(search_status(PRIVATE_SEARCH[s.language]));
    }
    let l = labels::SEARCH_LABELS[s.language];
    let mut field = row()
        .key("search-field")
        .grow(1.)
        .min_w(0.)
        .h(44.)
        .px(12.)
        .gap(6.)
        .center_y()
        .radius(18.)
        .fill(t::card())
        .border(1., t::edge())
        .focus_within_ring(2., 0., t::accent())
        .focus_within_ring_except("search-clear")
        .child(ui::icon(ui::Glyph::Search, 16., t::secondary()))
        .child(
            text_input(&s.query, TextStyle::new(14., 400.))
                .key(INPUT)
                .label(l[0])
                .placeholder("GameName#TAG", t::secondary())
                .color(t::primary())
                .grow(1.)
                .min_w(0.)
                .h(40.)
                .py(10.)
                .single_line()
                .no_focus_ring()
                .on_edit(|s: &mut Shell| &mut s.query)
                .on_input_change(|s: &mut Shell, _| s.search = SearchPhase::Idle)
                .on_submit(|s: &mut Shell, _| s.submit_search()),
        );
    if !s.query.text.is_empty() {
        field = field.child(ui::clear_button("search-clear", s.language).on_press(
            |s: &mut Shell, tx: &mut Tx| {
                s.query.replace_text("");
                s.search = SearchPhase::Idle;
                tx.focus_when_shown_in(SCOPE, INPUT, tx.focus_visible());
            },
        ));
    }
    // Preserve the existing submit and validation path. Only an empty
    // input is visually muted (the existing handler is already a no-op).
    let entered = !s.query.text.trim().is_empty();
    let filters = panel().radius(18.).px(24.).py(24.).child(
        row().gap(8.).center_y().child(field).child(
            action("search-local", l[1])
                .size(42., 42.)
                .radius(21.)
                .px(0.)
                .hover_fill(if entered { t::selected_hover(true) } else { Color::srgb(0x242527) })
                .press_fill(if entered { t::selected_press(true) } else { Color::srgb(0x242527) })
                .fill(if entered {
                    t::accent()
                } else {
                    Color::srgb(0x242527)
                })
                .border(
                    1.,
                    if entered {
                        t::accent()
                    } else {
                        Color::srgb(0x31405a)
                    },
                )
                .child(ui::icon(
                    ui::Glyph::ArrowRight,
                    16.,
                    if entered {
                        t::body()
                    } else {
                        t::secondary()
                    },
                ))
                .on_press(|s: &mut Shell| s.submit_search()),
        ),
    );
    let current = s.query.text.trim();
    let phase = if s.search.query().is_some_and(|job| job.text == current) {
        &s.search
    } else {
        &SearchPhase::Idle
    };
    let group = panel()
        .radius(18.)
        .py(5.)
        .child(
            row()
                .h(35.)
                .gap(8.)
                .center_y()
                .px(12.)
                .child(ui::icon(ui::Glyph::Clock3, 16., t::secondary()))
                .child(ui::copy(
                    if matches!(phase, SearchPhase::Idle) {
                        l[2]
                    } else {
                        l[3]
                    },
                    13.,
                    650.,
                    t::primary(),
                )),
        )
        .child(el().w_full().h(1.0).fill(t::edge()));
    let group = match phase {
        SearchPhase::Idle => {
            const IDS: [&str; 2] = ["search-recent-1", "search-recent-2"];
            PLAYERS.iter().zip(IDS).fold(group, |group, (player, key)| {
                group.child(
                    row()
                        .key(key)
                        .role("button")
                        .label(player.name)
                        .radius(8.)
                        .hover_fill(t::muted())
                        .focus_border(t::accent())
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut Shell, tx: &mut Tx| {
                            let ring = tx.focus_visible();
                            s.query.replace_text(player.name);
                            s.submit_search();
                            // Recent buttons unmount during the request. The input
                            // persists through pending, no-result and ready states.
                            tx.focus_when_shown_in(SCOPE, INPUT, ring);
                        })
                        .child(
                            row()
                                .w_full()
                                .h(65.0)
                                .center_y()
                                .px(16.0)
                                .child(ui::copy(player.name, 13., 500., t::primary()))
                                .child(el().grow(1.0))
                                .child(ui::icon(ui::Glyph::ChevronRight, 14., t::secondary())),
                        ),
                )
            })
        }
        SearchPhase::Loading(_) => group.child(search_status(SEARCH_LOADING[s.language])),
        SearchPhase::Ready(_, hits) if hits.is_empty() => group.child(search_status(l[4])),
        SearchPhase::Failed(_, error) => {
            let message = if matches!(error, BridgeError::InvalidRequest) {
                SEARCH_INPUT_ERROR[s.language]
            } else {
                SEARCH_UNAVAILABLE[s.language]
            };
            group.child(search_status(message))
        }
        SearchPhase::Ready(job, hits) => {
            let rows = hits.iter().enumerate().fold(
                col().key("search-hits").w_full(),
                |rows, (index, p)| {
                    let mut result =
                        row()
                            .w_full()
                            .center_y()
                            .child(col().grow(1.0).child(player_line(
                                &p.name,
                                &p.region,
                                Some((&p.current, &p.peak, s.language)),
                            )));
                    let name = p.name.clone();
                    let label = ["Profile", "Profil", "\u{D504}\u{B85C}\u{D544}"][s.language];
                    let origin = Origin {
                        query: job.id,
                        row: index,
                    };
                    result = result.child(
                        action("search-open-player", label)
                            .key(result_button_key(index))
                            .label(format!("{label} • {name}"))
                            .child(body(label))
                            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                                player_preview::open_from_search(s, tx, &name, origin);
                            }),
                    );
                    if let Some(id) = preview_follow::player_index(&p.name) {
                        result = result.child(watchlist_view::follow_control(
                            s,
                            id,
                            "search-toggle-follow",
                        ));
                    }
                    rows.child(result)
                },
            );
            group.child(rows)
        }
    };
    col()
        .key(SCOPE)
        .px(1.)
        .gap(t::step(4.0))
        .child(filters)
        .child(group)
}

#[cfg(test)]
#[path = "../qa/shared_watchlist_capture.rs"]
mod search_capture;

#[cfg(test)]
#[path = "../qa/button_contrast.rs"]
mod search_contrast;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_reference_capture_and_clear_focus() {
        use rune::{Env, rune_a11y::Action};
        let mut rt = crate::preview_app().headless_runtime(
            (1080., 680.),
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.update(|s, tx| {
            s.language = 1;
            s.route = Route::Search;
            s.collapsed = false;
            tx.focus_when_shown_in(SCOPE, INPUT, true);
        });
        rt.step_headless(0.017);
        super::search_capture::capture_in(
            &mut rt,
            SCOPE,
            "preview-search-idle.rgba",
            "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
        );
        super::search_capture::capture_in(
            &mut rt,
            "preview-workspace-capture",
            "14-search.rgba",
            "PEAKS_QA_PREVIEW_SEARCH_WATCHLIST_VISUAL_DIR",
        );
        rt.update(|s, _| s.query.replace_text("quietly#EUW"));
        rt.step_headless(0.017);
        assert!(rt.accessibility_action("search-clear", Action::Click, None));
        rt.step_headless(0.017);
        assert!(rt.state.query.text.is_empty());
        assert!(rt.find("search-clear").is_none());
        assert!(rt.find("search-recent-1").is_some());
        fn focused(node: &serde_json::Value) -> bool {
            if node["key"] == INPUT
                && node["states"]
                    .as_array()
                    .is_some_and(|states| states.iter().any(|s| s == "focused"))
            {
                return true;
            }
            node["children"]
                .as_array()
                .is_some_and(|nodes| nodes.iter().any(focused))
        }
        assert!(focused(&rt.accessibility_json()));
    }
    #[test]
    fn search_submit_contrast_survives_hover_and_press_at_both_widths() {
        use rune::Env;
        for (width, height) in [(1072., 700.), (1440., 900.)] {
            let mut rt = crate::preview_app().headless_runtime((width, height), Env::new(true, 1.));
            rt.set_system_reduced_motion(true);
            rt.update(|s, _| { s.route = Route::Search; s.language = 1; s.collapsed = false; });
            rt.frame(0.);
            for entered in [false, true] {
                rt.update(|s, _| s.query.replace_text(if entered { "quietly#EUW" } else { "" }));
                rt.step_headless(0.017);
                let key = "search-local";
                super::search_contrast::assert_button(&mut rt, key, entered);
                let (x, y) = rt.find(key).expect("Search button");
                rt.pointer_move(x, y);
                for _ in 0..24 { rt.step_headless(0.017); }
                super::search_contrast::assert_button(&mut rt, key, entered);
                rt.pointer_down(x, y);
                for _ in 0..24 { rt.step_headless(0.017); }
                super::search_contrast::assert_button(&mut rt, key, entered);
                rt.cancel_pointer();
                rt.pointer_move(1., 1.);
                rt.step_headless(0.017);
            }
        }
    }

    #[test]
    fn search_origin_restores_only_the_matching_result_window() {
        let first = Origin { query: 18, row: 0 };
        let second = Origin { query: 18, row: 1 };
        assert_eq!(
            first
                .matching_button(Some((18, "fixture", 2)), "fixture")
                .as_deref(),
            Some("search-open-player")
        );
        assert_eq!(
            second
                .matching_button(Some((18, "fixture", 2)), " fixture ")
                .as_deref(),
            Some("search-open-player-1")
        );
        assert_eq!(
            second.matching_button(Some((19, "fixture", 2)), "fixture"),
            None
        );
        assert_eq!(
            second.matching_button(Some((18, "fixture", 2)), "changed"),
            None
        );
        assert_eq!(
            second.matching_button(Some((18, "fixture", 1)), "fixture"),
            None
        );
        assert_eq!(second.matching_button(None, "fixture"), None);
    }
}
