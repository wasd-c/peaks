//! Search is mounted only when the isolated host has an explicit, current
//! capability. The freeze/installed host cannot get it by opening this view.
use super::{BACK, Locale, ROOT, ReadSurface, status, watchlist_view};
use crate::{
    native_ui::{body, panel, subdued},
    native_lucide::{Glyph, icon},
    product_reader::{Intent, SearchState},
    theme as t,
};
use rune::{
    Color, El, ScrollSpec, Tx, col, el, row, text, text_input,
    tok::{TextStyle, type_},
};

pub(super) const ENTRY: &str = "product-open-search";
pub(super) const INPUT: &str = "product-search-input";

fn glyph(kind: Glyph, color: Color) -> El {
    icon(kind, 16., color)
}

fn rule() -> El {
    el().w_full().h(1.).fill(t::edge())
}

pub(super) fn title(l: Locale) -> &'static str {
    l.text([
        "Player search",
        "Recherche de joueurs",
        "\u{D50C}\u{B808}\u{C774}\u{C5B4} \u{AC80}\u{C0C9}",
    ])
}

fn heading(l: Locale, selected: Option<(u64, usize)>) -> El {
    let gold = Color::srgb(0xdfb66f);
    let badge = l.text([
        "Experimental",
        "Exp\u{E9}rimental",
        "\u{C2E4}\u{D5D8}\u{C801}",
    ]);
    row()
        .key("product-search-heading")
        .w_full()
        .h(64.)
        .px(24.)
        .gap(12.)
        .center_y()
        .child(
            text(title(l))
                .role("heading")
                .level(1)
                .font(TextStyle::new(23., 600.))
                .color(t::primary())
                .min_w(0.)
                .truncate_fade(),
        )
        .child(
            row()
                .h(22.)
                .px(8.)
                .gap(4.)
                .center_y()
                .radius(9.)
                .fill(Color::srgb(0x2d2517))
                .child(glyph(Glyph::FlaskConical, gold))
                .child(text(badge).font(type_::LABEL).color(gold)),
        )
        .child(el().grow(1.))
        .child(
            row()
                .key(BACK)
                .role("button")
                .label(if selected.is_some() {
                    l.text(["Back to results", "Retour aux résultats", "결과로 돌아가기"])
                } else {
                    l.text(["Back", "Retour", "\u{B4A4}\u{B85C}"])
                })
                .size(32., 32.)
                .radius(8.)
                .center()
                .hover_fill(t::muted())
                .focusable(true)
                .press_on_return()
                .focus_border(t::accent())
                .child(glyph(Glyph::ArrowLeft, t::secondary()))
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                    if let Some((revision, index)) = selected {
                        close_result(s, tx, revision, index);
                    } else {
                        s.perform(tx, Intent::Back);
                    }
                }),
        )
}

/// Match the original outlined query pill. The only interactive elements are
/// the existing bounded TextEdit, local clear, and explicit search intent.
fn search_form(s: &ReadSurface, pending: bool) -> El {
    let l = s.locale;
    let valid = s.search_editor.text.trim().contains('#') && !pending;
    let mut field = row()
        .key("product-search-field")
        .role("group")
        .label("Riot ID")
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
        .focus_within_ring_except("product-search-clear")
        .child(glyph(Glyph::Search, t::secondary()))
        .child(
            text_input(&s.search_editor, type_::BODY)
                .key(INPUT)
                .no_focus_ring()
                .label("Riot ID")
                .single_line()
                .read_only(pending)
                .max_len(129)
                .placeholder("GameName#TAG", t::secondary())
                .color(t::primary())
                .grow(1.)
                .min_w(0.)
                .h(40.)
                .py(10.)
                .on_edit(|s: &mut ReadSurface| &mut s.search_editor)
                .on_input_change(|s: &mut ReadSurface, _| s.reader.edit_search())
                .on_submit(|s: &mut ReadSurface, tx: &mut Tx| s.submit_search(tx)),
        );
    if !s.search_editor.text.is_empty() && !pending {
        field = field.child(
            row()
                .key("product-search-clear")
                .role("button")
                .label(l.text([
                    "Clear search",
                    "Effacer la recherche",
                    "\u{AC80}\u{C0C9} \u{C9C0}\u{C6B0}\u{AE30}",
                ]))
                .size(24., 24.)
                .radius(6.)
                .center()
                .hover_fill(t::muted())
                .focusable(true)
                .press_on_return()
                .focus_border(t::accent())
                .child(glyph(Glyph::X, t::secondary()))
                .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                    s.search_editor.replace_text("");
                    s.reader.edit_search();
                    tx.focus_when_shown_in(ROOT, INPUT, tx.focus_visible());
                }),
        );
    }
    let submit = row()
        .key("product-search-submit")
        .role("button")
        .label(l.text(["Search", "Rechercher", "\u{AC80}\u{C0C9}"]))
        .aria_disabled(!valid)
        .size(42., 42.)
        .radius(21.)
        .center()
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .hover_fill(if valid { t::selected_hover(true) } else { Color::srgb(0x242527) })
        .press_fill(if valid { t::selected_press(true) } else { Color::srgb(0x242527) })
        .fill(if valid {
            t::accent()
        } else {
            Color::srgb(0x242527)
        })
        .border(
            1.,
            if valid {
                t::accent()
            } else {
                Color::srgb(0x31405a)
            },
        )
        .child(glyph(
            Glyph::ArrowRight,
            if valid {
                t::body()
            } else {
                t::secondary()
            },
        ));
    let submit = if valid {
        submit.on_press(|s: &mut ReadSurface, tx: &mut Tx| s.submit_search(tx))
    } else {
        submit
    };
    let form = panel()
        .key("product-search-form")
        .role("group")
        .label("Riot ID")
        .radius(18.)
        .px(24.)
        .py(24.)
        .gap(8.)
        .child(row().gap(8.).center_y().child(field).child(submit));
    // Keep the existing status messages and keys, including Enter validation
    // for an incomplete query, and never leak a raw provider error.
    match s.reader.search_state() {
        SearchState::Pending => form.child(status(
            "product-search-pending",
            l.text(["Searching.", "Recherche en cours.", "\u{AC80}\u{C0C9} \u{C911}\u{C785}\u{B2C8}\u{B2E4}."]),
        )),
        SearchState::Invalid => form.child(status(
            "product-search-invalid",
            l.text(["Enter a complete Riot ID: Player#TAG.",
                "Saisis un Riot ID complet : Joueur#TAG.",
                "\u{C804}\u{CCB4} Riot ID\u{B97C} \u{C785}\u{B825}\u{D558}\u{C138}\u{C694}: \u{D50C}\u{B808}\u{C774}\u{C5B4}#TAG."]),
        )),
        SearchState::Error => form.child(status(
            "product-search-error",
            l.text(["Search unavailable. Try again.", "Recherche indisponible. R\u{E9}essaie.",
                "\u{AC80}\u{C0C9}\u{C744} \u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}. \u{B2E4}\u{C2DC} \u{C2DC}\u{B3C4}\u{D558}\u{C138}\u{C694}."]),
        )),
        _ => form,
    }
}

fn section_heading(name: &'static str, path: Glyph, key: &'static str) -> El {
    row()
        .key(key)
        .w_full()
        .h(40.)
        .px(12.)
        .gap(8.)
        .center_y()
        .child(glyph(path, t::primary()))
        .child(
            text(name)
                .role("heading")
                .level(2)
                .font(TextStyle::new(14., 600.))
                .color(t::primary()),
        )
}

fn results(s: &ReadSurface, width:f32) -> Option<El> {
    let l = s.locale;
    s.reader.with_search_results(|revision, rows, selected| {
    if let Some(index) = selected {
        return rows.get(index).map(|hit| detail(s, revision, index, &hit.0, width));
    }
    if rows.is_empty() {
        let message = l.text(["No matching players.", "Aucun joueur correspondant.",
            "\u{C77C}\u{CE58}\u{D558}\u{B294} \u{D50C}\u{B808}\u{C774}\u{C5B4}\u{AC00} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."]);
        return Some(
            col()
                .w_full()
                .gap(12.)
                .py(24.)
                .center()
                .child(
                    icon(Glyph::Search,40.,t::secondary()),
                )
                .child(status("product-search-empty", message)),
        );
    }
    let heading = l.text([
        "Search results",
        "R\u{E9}sultats de recherche",
        "\u{AC80}\u{C0C9} \u{ACB0}\u{ACFC}",
    ]);
    let mut list = panel()
        .key("product-search-results")
        .role("region")
        .label(heading)
        .radius(18.)
        .child(section_heading(
            heading,
            Glyph::Search,
            "product-search-results-heading",
        ))
        .child(rule());
    for (n, hit) in rows.iter().enumerate() {
        let player = &hit.0;
        let mut metadata = col()
            .grow(1.)
            .min_w(0.)
            .gap(3.)
            .child(body(player.label.as_str()).truncate_fade());
        if let Some(region) = &player.region {
            metadata = metadata.child(subdued(region.as_str()));
        }
        // Render only the projection's existing rank and region fields;
        // only the locally available summary is actionable.
        for rank in &player.ranks {
            metadata = metadata.child(subdued(format!(
                "{} \u{B7} {}",
                watchlist_view::game_title(rank.game),
                watchlist_view::rank_label(l, rank)
            )));
        }
        list = list.child(
            row()
                .key(format!("product-search-result-{n}"))
                .role("button")
                .label(player.label.clone())
                .focusable(true).press_on_return().focus_ring(2.,0.,t::accent())
                .radius(8.).hover_fill(t::muted())
                .min_h(64.)
                .w_full()
                .px(16.)
                .py(12.)
                .gap(12.)
                .center_y()
                .child(
                    row()
                        .size(44., 44.)
                        .radius(22.)
                        .center()
                        .fill(t::muted())
                        .child(
                            text(player.label.chars().next().unwrap_or('?').to_string())
                                .font(TextStyle::new(18., 600.))
                                .color(t::primary()),
                        )
                        .a11y_hidden(),
                )
                .child(metadata).child(glyph(Glyph::ChevronRight, t::secondary()))
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                    if s.reader.open_search_result(revision, n) {
                        // TextEdit remembers focus across unmount. Clearing it
                        // prevents the old query stealing return focus.
                        s.search_editor.focused = false;
                        tx.focus_when_shown_in(ROOT, "product-search-detail-heading", tx.focus_visible());
                    }
                }),
        );
    }
    Some(list)
    }).flatten()
}

fn close_result(s: &mut ReadSurface, tx: &mut Tx, revision: u64, index: usize) {
    if s.reader.close_search_result(revision, index) {
        s.search_editor.focused = false;
        tx.focus_when_shown_in(
            ROOT,
            format!("product-search-result-{index}"),
            tx.focus_visible(),
        );
    }
}

fn detail(
    s: &ReadSurface,
    revision: u64,
    index: usize,
    player: &crate::product_watchlist::FollowedPlayer,
    _width: f32,
) -> El {
    let l = s.locale;
    let region = l.text(["Region", "Région", "지역"]);
    let current = l.text(["Current rank", "Rang actuel", "현재 랭크"]);
    let peak = l.text(["Peak rank", "Meilleur rang", "최고 랭크"]);
    let unavailable = l.text(["Unavailable", "Indisponible", "사용할 수 없음"]);
    let heading = l.text(["Player summary", "Résumé du joueur", "플레이어 요약"]);
    let close = move |s: &mut ReadSurface, tx: &mut Tx| close_result(s, tx, revision, index);
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() {
        let saved=s.reader.desktop().is_some_and(|d|d.saved.contains(&player.label));
        return watchlist_view::player_profile(s,player,(_width-48.).max(260.),saved,"product-search-detail-heading")
            .key("product-search-detail").role("region").label(heading).on_escape(close);
    }
    let mut groups = col().w_full().gap(10.);
    for game in &player.games {
        let rank = player
            .ranks
            .iter()
            .find(|r| r.game == *game)
            .or_else(|| player.primary_rank.as_ref().filter(|r| r.game == *game));
        let best = player.peak_rank.as_ref().filter(|r| r.game == *game);
        let rank_text = |r: Option<&crate::product_watchlist::Rank>| {
            r.map(|r| watchlist_view::rank_label(l, r))
                .unwrap_or_else(|| unavailable.into())
        };
        groups = groups.child(
            panel()
                .radius(12.)
                .px(14.)
                .py(12.)
                .gap(6.)
                .child(
                    text(watchlist_view::game_title(*game))
                        .font(TextStyle::new(15., 600.))
                        .color(t::primary()),
                )
                .child(
                    row()
                        .w_full()
                        .gap(12.)
                        .child(
                            col()
                                .grow(1.)
                                .min_w(0.)
                                .gap(4.)
                                .child(subdued(current))
                                .child(body(rank_text(rank)).wrap()),
                        )
                        .child(
                            col()
                                .grow(1.)
                                .min_w(0.)
                                .gap(4.)
                                .child(subdued(peak))
                                .child(body(rank_text(best)).wrap()),
                        ),
                ),
        );
    }
    if player.games.is_empty() {
        groups = groups.child(subdued(unavailable));
    }
    let footer=status("product-search-detail-offline",
                l.text(["Summary from this result. Match history and following are unavailable here.",
                    "Résumé issu de ce résultat. L'historique et le suivi ne sont pas disponibles ici.",
                    "현재 결과 요약. 경기 기록과 팔로우는 사용할 수 없습니다."]));
    #[cfg(feature="dev-vault")]
    let footer=if s.reader.is_dev_read_only(){
        let saved=s.reader.desktop().is_some_and(|d|d.saved.contains(&player.label));
        watchlist_view::profile_actions(s,player,560.,saved)
    }else{footer};
    panel().key("product-search-detail").role("region").label(heading).radius(18.)
        .on_escape(close)
        .child(row().h(44.).px(14.).center_y().child(body(heading)))
        .child(rule())
        .child(col().w_full().px(14.).py(16.).gap(16.)
            .child(row().gap(12.).center_y()
                .child(row().size(48.,48.).radius(24.).center().fill(t::muted())
                    .child(text(player.label.chars().next().unwrap_or('?').to_string())
                        .font(TextStyle::new(22.,600.)).color(t::primary())).a11y_hidden())
                .child(col().grow(1.).min_w(0.).gap(4.)
                    .child(text(player.label.as_str()).key("product-search-detail-heading")
                        .role("heading").level(2).focusable(true).tab_index(-1)
                        .font(TextStyle::new(22.,600.)).color(t::primary()).wrap())
                    .child(subdued(format!("{region} : {}", player.region.as_deref().unwrap_or(unavailable))))))
            .child(groups)
            .child(footer))
}

pub(super) fn view(s: &ReadSurface, width:f32) -> El {
    let l = s.locale;
    // A selected local summary owns Back just as Electron's player route
    // returns to its origin. Sidebar navigation remains explicitly direct.
    if let Some((revision, index)) = s
        .reader
        .with_search_results(|revision, _, selected| selected.map(|index| (revision, index)))
        .flatten()
    {
        if let Some(detail) = results(s,width) {
            return panel()
                .key("product-search")
                .role("region")
                .label(title(l))
                .radius(18.)
                .grow(1.)
                .min_w(0.)
                .min_h(0.)
                .fill(t::surface())
                .child(heading(l, Some((revision, index))))
                .child(rule())
                .child(
                    col()
                        .grow(1.)
                        .min_h(0.)
                        .px(24.)
                        .py(24.)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(detail),
                );
        }
    }
    let pending = matches!(s.reader.search_state(), SearchState::Pending);
    let content = col()
        .grow(1.)
        .min_h(0.)
        .gap(16.)
        .px(24.)
        .py(24.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(search_form(s, pending));
    let content = if let Some(results) = results(s,width) {
        content.child(results)
    } else {
        content
    };
    let content = s.reader.with_recent_searches(|receipt, names| {
        let title = l.text(["Recent searches", "Recherches r\u{E9}centes",
            "\u{CD5C}\u{ADFC} \u{AC80}\u{C0C9}"]);
        let Some(names) = names else {
            return content.child(status("product-search-history-unavailable",
                l.text(["Recent searches unavailable.", "Recherches r\u{E9}centes indisponibles.",
                    "\u{CD5C}\u{ADFC} \u{AC80}\u{C0C9}\u{C744} \u{BCFC} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."])));
        };
        if names.is_empty() { return content; }
        let mut rows = col().w_full().px(4.).py(4.);
        for (index, name) in names.iter().enumerate() {
            let item = row().key(format!("product-search-recent-{index}"))
                .role("button").label(name.clone()).aria_disabled(pending)
                .focusable(true).press_on_return().focus_border(t::accent())
                .w_full().h(64.).px(12.).gap(8.).center_y().radius(8.)
                .child(body(name.as_str()).truncate_fade())
                .child(el().grow(1.))
                .child(glyph(Glyph::ChevronRight, t::secondary()));
            let item = if pending { item } else {
                let scope = receipt.clone();
                item.hover_fill(t::muted())
                    .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                        s.submit_recent_search(tx, &scope, index);
                    })
            };
            rows = rows.child(item);
        }
        content.child(panel().key("product-search-history")
            .role("region").label(title).radius(18.)
            .child(section_heading(title, Glyph::Clock3, "product-search-history-heading"))
            .child(rule()).child(rows))
    }).unwrap_or_else(|| {
        // Preserve the previous fail-closed behavior if the receipt disappears.
        col().grow(1.).min_h(0.).px(24.).py(24.)
            .child(status("product-search-history-unavailable",
                l.text(["Search unavailable.", "Recherche indisponible.",
                    "\u{AC80}\u{C0C9}\u{C744} \u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."])))
    });
    panel()
        .key("product-search")
        .role("region")
        .label(title(l))
        .radius(18.)
        .grow(1.)
        .min_w(0.)
        .min_h(0.)
        .fill(t::surface())
        .child(heading(l, None))
        .child(rule())
        .child(content)
}
