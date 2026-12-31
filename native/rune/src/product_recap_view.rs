//! Receipt-scoped match recap. Closing dismisses an automatic recap in place.
//! A recap opened inside a report returns to that report.
use super::{Locale, ROOT, ReadSurface, recap_landscape::Landscape, report_view, score};
use crate::{
    native_lucide::{Glyph, icon},
    native_match_view::{CombatMetric, LiveFormat, kda, report_copy as copy},
    native_ui::action,
    product_bridge::{
        AnonymousPlayer, MatchDetail, MatchField, MatchGame, MatchResult, MatchSlot, PlayerStats,
    },
    theme as t,
};
use rune::{
    Color, El, SurfaceFit, Tx, col, el, row,
    tok::{Family, TextStyle},
};

#[path = "product_recap_timeline.rs"]
mod timeline;

pub(super) const ENTRY: &str = "product-recap-open";
pub(super) const CLOSE: &str = "product-recap-close";
fn known<T: Copy>(f: MatchField<T>) -> Option<T> {
    if let MatchField::Value(v) = f {
        Some(v)
    } else {
        None
    }
}
fn label(f: &MatchField<String>) -> Option<&str> {
    if let MatchField::Value(s) = f {
        if !s.trim().is_empty() {
            return Some(s);
        }
    }
    None
}
pub(super) fn visible_owner(detail: &MatchDetail) -> Option<&AnonymousPlayer> {
    let MatchField::Value(teams) = &detail.details.teams else {
        return None;
    };
    let mut owners = teams
        .iter()
        .flat_map(|team| match &team.players {
            MatchField::Value(players) => players.as_slice(),
            _ => &[],
        })
        .filter(|p| p.is_self && !p.hidden);
    let owner = owners.next()?;
    if owners.next().is_some() {
        None
    } else {
        Some(owner)
    }
}
pub(super) fn verdict(l: Locale, result: MatchField<MatchResult>) -> (&'static str, Color) {
    let (label, ink) = match result {
        MatchField::Value(MatchResult::Win) => (
            l.text(["Victory", "Victoire", "\u{c2b9}\u{b9ac}"]),
            0x9befdf,
        ),
        MatchField::Value(MatchResult::Defeat) => (
            l.text(["Defeat", "D\u{e9}faite", "\u{d328}\u{bc30}"]),
            0xe88795,
        ),
        MatchField::Value(MatchResult::Draw) => (
            l.text(["Draw", "\u{c9}galit\u{e9}", "\u{bb34}\u{c2b9}\u{bd80}"]),
            0xf0f1f3,
        ),
        MatchField::Value(MatchResult::TopFour) => ("Top 4", 0x9befdf),
        MatchField::Value(MatchResult::TopTwo) => ("Top 2", 0xe9c575),
        MatchField::Value(MatchResult::Placement) => (
            l.text(["Placement", "Classement", "\u{c21c}\u{c704}"]),
            0xe9c575,
        ),
        _ => (
            l.text([
                "Recorded match",
                "Partie enregistr\u{e9}e",
                "\u{ae30}\u{b85d}\u{b41c} \u{acbd}\u{ae30}",
            ]),
            0xf0f1f3,
        ),
    };
    (label, Color::srgb(ink))
}
pub(super) fn game_name(l: Locale, detail: &MatchDetail) -> &'static str {
    match detail.game {
        MatchField::Value(MatchGame::Valorant) => "VALORANT",
        MatchField::Value(MatchGame::League) => "League of Legends",
        MatchField::Value(MatchGame::Tft) => "Teamfight Tactics",
        _ => l.text(["Match", "Partie", "\u{acbd}\u{ae30}"]),
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Summary {
    Recap,
    Share,
}

pub(super) fn performance(
    summary: Summary,
    l: Locale,
    owner: Option<&AnonymousPlayer>,
) -> Vec<(&'static str, String)> {
    let Some(owner) = owner else {
        return Vec::new();
    };
    let french = l == Locale::Fr;
    let mut out = Vec::new();
    let mut append = |key, text: Option<String>| {
        if let Some(text) = text {
            out.push((key, text));
        }
    };
    match &owner.stats {
        MatchField::Value(PlayerStats::Valorant(v)) => {
            let stats = report_view::valorant_metrics(v);
            let use_performance = cfg!(feature = "daily") && summary == Summary::Share;
            if summary == Summary::Share
                || [stats.kills, stats.deaths, stats.assists]
                    .iter()
                    .all(|n| n.is_some_and(|v| v.fract() == 0.))
            {
                append("K/D/A", stats.kda(" / "));
            }
            if use_performance {
                append(
                    "Performance",
                    v.performance_score.map(|n| format!("{n}/500")),
                );
            } else {
                append("ACS", stats.display(CombatMetric::CombatPerRound, french));
            }
            append("ADR", stats.display(CombatMetric::DamagePerRound, french));
            append("HS%", stats.display(CombatMetric::HeadshotPercent, french));
            if summary == Summary::Recap && stats.rounds.unwrap_or_default() == 0. {
                append(
                    l.text(["Score", "Score", "점수"]),
                    stats.combat_score.map(|n| n.round().to_string()),
                );
            }
        }
        MatchField::Value(PlayerStats::League(v)) => {
            append("K/D/A", kda(report_view::triple(&v.kda), " / "));
            for (key, value) in [
                ("CS", v.minions),
                (l.text(["Gold", "Or", "\u{ace8}\u{b4dc}"]), v.gold),
                (
                    l.text(["Damage", "D\u{e9}g\u{e2}ts", "\u{d53c}\u{d574}"]),
                    v.damage,
                ),
                (l.text(["Vision", "Vision", "\u{c2dc}\u{c57c}"]), v.vision),
            ] {
                append(key, known(value).map(|v| v.to_string()));
            }
        }
        MatchField::Value(PlayerStats::Tft(v)) => {
            append(
                l.text(["Level", "Niveau", "\u{b808}\u{bca8}"]),
                known(v.level).map(|v| v.to_string()),
            );
            append(
                l.text(["Eliminations", "\u{c9}liminations", "\u{cc98}\u{ce58}"]),
                known(v.eliminations).map(|v| v.to_string()),
            );
            append(
                l.text(["Gold", "Or", "\u{ace8}\u{b4dc}"]),
                known(v.gold).map(|v| v.to_string()),
            );
            append(
                l.text(["Damage", "D\u{e9}g\u{e2}ts", "\u{d53c}\u{d574}"]),
                known(v.damage).map(|v| v.to_string()),
            );
        }
        _ => {}
    }
    out
}

fn dismiss(s: &mut ReadSurface, tx: &mut Tx) {
    #[cfg(feature = "daily")]
    if s.reader.automatic_recap() {
        s.reader.finish_automatic_recap(false);
        s.report_art.clear();
        s.recap_open = false;
        s.share_open = false;
        s.share_wait = None;
        s.share_preview = None;
        s.dev.last_poll = None;
        tx.focus_when_shown_in(ROOT, super::HEADING, tx.focus_visible());
        return;
    }
    show_report(s, tx);
}
fn show_report(s: &mut ReadSurface, tx: &mut Tx) {
    #[cfg(feature = "daily")]
    if s.reader.automatic_recap() {
        s.reader.finish_automatic_recap(true);
        s.timeline_expanded = false;
    }
    s.recap_open = false;
    if s.reader.page() == crate::product_reader::Page::Report {
        tx.focus_when_shown_in(ROOT, ENTRY, tx.focus_visible());
    }
}
pub(super) fn available(s: &ReadSurface) -> bool {
    s.reader
        .with_report_slot(|slot| matches!(slot, MatchSlot::Found(_)))
        == Some(true)
}
pub(super) fn entry(s: &ReadSurface) -> Option<El> {
    if !available(s) {
        return None;
    }
    let label = s.locale.text([
        "Match recap",
        "R\u{e9}capitulatif",
        "\u{acbd}\u{ae30} \u{c694}\u{c57d}",
    ]);
    Some(
        action(ENTRY, label)
            .h(32.)
            .child(copy(label, 12., 600., false))
            .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                if available(s) {
                    s.recap_open = true;
                    tx.focus_when_shown_in(ROOT, CLOSE, tx.focus_visible());
                }
            }),
    )
}
pub(super) fn overlay(s: &ReadSurface, width: f32, height: f32) -> Option<El> {
    if !s.recap_open {
        return None;
    }
    s.reader
        .with_report_slot(|slot| match slot {
            MatchSlot::Found(detail) => Some(modal(s, detail, width, height)),
            _ => None,
        })
        .flatten()
}
fn display(value: &str, size: f32, ink: Color) -> El {
    rune::text(value.to_owned())
        .font(
            TextStyle::new(size, 800.)
                .family(Family::Named("Barlow Condensed"))
                .lh(size),
        )
        .color(ink)
}

fn outcome(value: &str, game: Option<MatchGame>, large: bool, score_size: f32, ink: Color) -> El {
    let mut line = row()
        .key("product-recap-result")
        .role("heading")
        .level(2)
        .label(value.to_owned())
        .center_y()
        .gap(8.)
        .min_w(0.);
    if game == Some(MatchGame::Valorant)
        && let Some((a, b)) = value.split_once('-')
        && let (Ok(a), Ok(b)) = (a.trim().parse::<u8>(), b.trim().parse::<u8>())
        && a < 100
        && b < 100
    {
        let size = score_size;
        line = line
            .gap(size * 0.06)
            .child(display(&a.to_string(), size, ink))
            .child(display(":", size * 0.44, ink.alpha(0.8)))
            .child(display(&b.to_string(), size, Color::WHITE));
    } else if value.len() <= 14
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || b"# /-".contains(&c))
    {
        let size = match (large, value.len() > 5) {
            (true, false) => 144.,
            (true, true) => 100.,
            (false, false) => 94.,
            (false, true) => 56.,
        };
        line = line.child(display(value, size, ink));
    } else {
        line = line.child(
            copy(value, if large { 58. } else { 34. }, 750., false)
                .color(ink)
                .truncate(),
        );
    }
    line
}

fn modal(s: &ReadSurface, detail: &MatchDetail, width: f32, height: f32) -> El {
    let l = s.locale;
    let art = &s.report_art;
    let large = width >= 820. && height >= 580.;
    let valorant = known(detail.game) == Some(MatchGame::Valorant);
    let score_size = (width * 0.15).min(height * 0.24).clamp(92., 172.);
    let pad = if valorant {
        (width * 0.04).clamp(t::step(5.), t::step(12.))
    } else if large {
        48.
    } else {
        20.
    };
    let title = l.text([
        "Match recap",
        "R\u{e9}capitulatif de la partie",
        "\u{acbd}\u{ae30} \u{c694}\u{c57d}",
    ]);
    let close = l.text(["Close", "Fermer", "\u{b2eb}\u{ae30}"]);
    let full = l.text([
        "Full report",
        "Rapport complet",
        "\u{c804}\u{ccb4} \u{bcf4}\u{ace0}\u{c11c}",
    ]);
    let owner = visible_owner(detail);
    let game = game_name(l, detail);
    let (result, ink) = verdict(l, detail.result);
    let numeric = if detail.game == MatchField::Value(MatchGame::Tft) {
        owner.and_then(|owner| match &owner.stats {
            MatchField::Value(PlayerStats::Tft(v)) => known(v.placement).map(|p| format!("#{p}")),
            _ => None,
        })
    } else if detail.game == MatchField::Value(MatchGame::Valorant) {
        score(&detail.score)
    } else if detail.game == MatchField::Value(MatchGame::League) {
        owner.and_then(|owner| match &owner.stats {
            MatchField::Value(PlayerStats::League(v)) => kda(report_view::triple(&v.kda), "/"),
            _ => None,
        })
    } else {
        None
    };
    let mode = label(&detail.mode);
    #[cfg(feature = "daily")]
    let mode = mode.map(|name| super::live_view::game_mode(l, name));
    let mark = known(detail.game).and_then(|kind| s.portraits.mark(kind));
    let (map, landscape) = if valorant {
        let map = label(&detail.map);
        match map.and_then(Landscape::valorant_map) {
            Some((name, art)) => (Some(name), Some(art)),
            None => (map, None),
        }
    } else {
        (label(&detail.map), Landscape::from_detail(detail))
    };
    let caption = [
        (!valorant && (mark.is_none() || map.is_none())).then_some(game),
        map,
        mode,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" / ");
    let mut hero = col()
        .key("recap-scene")
        .w_full()
        .h(if valorant {
            score_size + if large { 110. } else { 96. }
        } else if large {
            282.
        } else {
            188.
        })
        .shrink_by(0.)
        .clip_rounded(0.)
        .pl(pad)
        .pr(20.)
        .py(if large { 20. } else { 12. })
        .gap(if valorant && large {
            3.
        } else if large {
            10.
        } else {
            6.
        })
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [(0., t::body()), (1., ink.alpha(0.17))],
        );
    if let Some(map) = landscape.and_then(|key| art.landscape(key)) {
        hero = hero
            .child(
                el().absolute(0., 0.)
                    .key("recap-landscape")
                    .w_full()
                    .h_full()
                    .pixels_fit(map.pixels(), SurfaceFit::Fill)
                    .a11y_hidden(),
            )
            .child(
                el().absolute(0., 0.)
                    .key("recap-landscape-shade")
                    .w_full()
                    .h_full()
                    .linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [
                            (0., t::body().alpha(0.9)),
                            (0.43, t::body().alpha(0.48)),
                            (0.8, t::body().alpha(0.0)),
                            (1., t::body().alpha(0.0)),
                        ],
                    )
                    .a11y_hidden(),
            )
            .child(
                el().absolute(0., 0.)
                    .key("recap-landscape-fade")
                    .w_full()
                    .h_full()
                    .linear_gradient(
                        0.,
                        [
                            (0., t::body()),
                            (0.28, t::body().alpha(0.0)),
                            (0.82, t::body().alpha(0.0)),
                            (1., t::body().alpha(0.55)),
                        ],
                    )
                    .a11y_hidden(),
            );
    }
    #[cfg(feature = "dev-vault")]
    if let Some(id) = owner.and_then(|p| p.character)
        && known(detail.game) == Some(MatchGame::League)
        && width >= 640.
        && let Some(portrait) = art.champion(id)
    {
        hero = hero.child(
            el().absolute(
                (width - 32.).min(1008.) * 0.68,
                if large { 52. } else { 44. },
            )
            .size(
                if large { 166. } else { 104. },
                if large { 166. } else { 104. },
            )
            .radius(14.)
            .clip_rounded(14.)
            .pixels_fit(portrait.pixels(), SurfaceFit::Fill)
            .a11y_hidden(),
        );
    }
    if let Some(portrait) = owner
        .and_then(|p| p.valorant.as_ref())
        .and_then(|v| v.agent)
        .and_then(|id| art.get(id))
        && width >= 540.
    {
        hero = hero.child(
            el().key("recap-agent")
                .pin_frac(Some(0.33), Some(0.), Some(-0.11), Some(-0.62))
                .pixels_fit(portrait.pixels(), SurfaceFit::Fit)
                .a11y_hidden(),
        );
    }
    let mut heading = row().w_full().h(34.).center_y().gap(12.);
    if valorant {
        heading = heading.child(super::live_view::mark(LiveFormat::Valorant, t::step(6.)));
    } else if let Some(mark) = mark {
        heading = heading.child(
            crate::native_account_grid::artwork(Some(mark), 24., game)
                .role("img")
                .label(game)
                .shrink_by(0.),
        );
    }
    hero = hero
        .child(
            heading
                .child(
                    copy(caption, 14., 650., false)
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                )
                .child(
                    action(CLOSE, close)
                        .size(34., 34.)
                        .px(0.)
                        .shrink_by(0.)
                        .radius(17.)
                        .help(close)
                        .fill(t::body().alpha(0.9))
                        .hover_fill(t::muted())
                        .child(icon(Glyph::X, 16., t::primary()))
                        .on_press(dismiss),
                ),
        )
        .child(el().grow(1.))
        .child(outcome(
            numeric.as_deref().unwrap_or(result),
            known(detail.game),
            large,
            score_size,
            ink,
        ))
        .child(el().grow(1.));
    let mut context = row().w_full().min_w(0.).h(22.).center_y().gap(10.);
    if let Some(_owner) = owner {
        let name = l.text(["You", "Vous", "나"]);
        #[cfg(feature = "dev-vault")]
        let name = _owner.display.as_deref().unwrap_or(name);
        context = context.child(
            copy(name, 14., 650., false)
                .max_w(width.min(1008.) * 0.33)
                .min_w(0.)
                .truncate(),
        );
    }
    let duration = known(detail.duration_seconds)
        .map(|seconds| format!("{}:{:02}", seconds / 60, seconds % 60))
        .or_else(|| label(&detail.duration).map(str::to_owned));
    if let Some(duration) = duration {
        context = context.child(
            row()
                .gap(4.)
                .center_y()
                .child(icon(Glyph::Clock3, 14., t::secondary()))
                .child(copy(duration, 13., 500., true)),
        );
    }
    if numeric.is_some()
        && (known(detail.game) != Some(MatchGame::Valorant)
            || !numeric.as_deref().is_some_and(|score| score.contains('-')))
    {
        context = context.child(copy(result, 14., 650., false).color(ink).truncate());
    }
    hero = hero.child(context);
    let mut content = col().w_full();
    let mut details = col().w_full().gap(t::step(4.)).px(pad).py(t::step(4.));
    let values = performance(Summary::Recap, l, owner);
    let has_stats = !values.is_empty();
    let mut metrics = row()
        .key("product-recap-metrics")
        .w_full()
        .center_y()
        .gap(if valorant {
            (width * 0.03).clamp(t::step(4.), t::step(10.))
        } else if large {
            36.
        } else {
            18.
        })
        .flex_wrap();
    for (label, value) in values {
        metrics = metrics.child(
            col()
                .gap(if valorant { 2. } else { 4. })
                .shrink_by(0.)
                .role("group")
                .label(format!("{label} {value}"))
                .child(if valorant {
                    rune::text(label)
                        .color(t::secondary())
                        .font(TextStyle::new(14., 500.).family(crate::native_ui::WORKSPACE_BODY))
                } else {
                    copy(label, 12., 500., true)
                })
                .child(display(
                    &value,
                    if valorant { 25. } else { 23. },
                    t::primary(),
                )),
        );
    }
    let mut rating = row()
        .key("recap-rating")
        .gap(t::step(2.))
        .center_y()
        .shrink_by(0.);
    let mut has_rating = false;
    if known(detail.game) == Some(MatchGame::Valorant)
        && let Some(tier) =
            owner.and_then(|p| known(p.rank_tier).or_else(|| p.valorant.as_ref()?.current_tier))
        && let Some(badge) = art.rank(tier)
        && let Some(rank) = crate::product_watchlist::Rank::valorant(tier)
    {
        let name = super::watchlist_view::rank_label(l, &rank);
        rating = rating.child(
            crate::native_account_grid::artwork(Some(badge), t::step(11.), "")
                .role("img")
                .label(name.clone())
                .help(name),
        );
        has_rating = true;
    }
    if let Some(delta) = label(&detail.delta) {
        rating = if valorant && let Some(number) = delta.strip_suffix(" RR") {
            let color = match number.chars().next() {
                Some('+') => t::success(),
                Some('-' | '−') => t::error(),
                _ => t::primary(),
            };
            rating.child(
                row()
                    .gap(t::step(1.))
                    .items_end()
                    .child(display(number, 25., color))
                    .child(copy("RR", 11., 600., false).color(color)),
            )
        } else {
            rating.child(display(delta, 23., ink))
        };
        has_rating = true;
    }
    if has_rating {
        metrics = metrics.child(el().grow(1.)).child(rating);
    }
    details = details.child(metrics);
    #[cfg(feature = "dev-vault")]
    if let Some(owner) = owner
        && let MatchField::Value(board) = &owner.tft_board
        && let Some(strip) =
            crate::daily_art::strip(l, board, |id| art.board(id), Some(410.), "recap")
    {
        details = details.child(strip);
    }
    if !valorant || has_stats || has_rating {
        content = content.child(details);
    }
    if let Some(track) = timeline::view(l, detail, pad) {
        content = content.child(track);
    }
    let dialog = col()
        .key("product-match-recap")
        .role("dialog")
        .label(title)
        .w_full()
        .max_w(1008.)
        .max_h((height - 24.).clamp(280., if valorant { 680. } else { 600. }))
        .radius(18.)
        .clip_rounded(18.)
        .border(
            1.,
            if valorant {
                t::edge_emphasized()
            } else {
                t::edge()
            },
        )
        .fill(t::surface())
        .modal_tx(false, dismiss)
        .child(hero)
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(
            col()
                .min_h(0.)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        )
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(
            row()
                .w_full()
                .h(62.)
                .px(pad)
                .shrink_by(0.)
                .center_y()
                .justify_end()
                .gap(8.)
                .child(super::share_view::entry(l))
                .child(
                    crate::native_ui::selected_action("product-recap-full-report", full, true)
                        .h(if valorant { 34. } else { 36. })
                        .radius(10.)
                        .fill(t::accent())
                        .gap(6.)
                        .child(copy(full, 13., 600., false).color(t::body()))
                        .child(icon(Glyph::ArrowUpRight, 14., t::body()))
                        .on_press(show_report),
                ),
        );
    col()
        .key("product-recap-overlay")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .px(16.)
        .py(12.)
        .fill(Color::srgba(0x00000080))
        .child(dialog)
}
