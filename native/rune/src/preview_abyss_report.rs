//! A complete, immutable projection of Electron's synthetic Abyss report.
//! The roster never scans user data. All art is bundled and decoded only after opening this report.
use crate::preview_abyss_fixture::{Member, dataset};
use crate::preview_rating_tags::Tags;
use crate::profile_art::Batch;
use crate::{Route, Shell, action, body, subdued, theme as t};
use peaks_rune::native_match_view::{
    self as shared, CardTone, CombatMetric, metric_row, report_copy as copy,
};
use rune::{Color, El, Image, ScrollSpec, SurfaceFit, Tx, col, el, row, text};
use std::sync::Arc;

const FALLBACK: &str = "—";
const PLAYER_KEYS: [[&str; 5]; 2] = [
    [
        "player-history-team-0-0",
        "player-history-team-0-1",
        "player-history-team-0-2",
        "player-history-team-0-3",
        "player-history-team-0-4",
    ],
    [
        "player-history-team-1-0",
        "player-history-team-1-1",
        "player-history-team-1-2",
        "player-history-team-1-3",
        "player-history-team-1-4",
    ],
];
const PORTRAITS: [(&str, peaks_rune::native_preview_art::PreviewArt); 10] = [
    (
        "Jett",
        peaks_rune::native_preview_art::PreviewArt::ValJettPosterPortrait,
    ),
    (
        "Raze",
        peaks_rune::native_preview_art::PreviewArt::ValRazePosterPortrait,
    ),
    (
        "Sova",
        peaks_rune::native_preview_art::PreviewArt::ValSovaPosterPortrait,
    ),
    (
        "Omen",
        peaks_rune::native_preview_art::PreviewArt::ValOmenPosterPortrait,
    ),
    (
        "Sage",
        peaks_rune::native_preview_art::PreviewArt::ValSagePosterPortrait,
    ),
    (
        "Reyna",
        peaks_rune::native_preview_art::PreviewArt::ValReynaPosterPortrait,
    ),
    (
        "Breach",
        peaks_rune::native_preview_art::PreviewArt::ValBreachPosterPortrait,
    ),
    (
        "Fade",
        peaks_rune::native_preview_art::PreviewArt::ValFadePosterPortrait,
    ),
    (
        "Viper",
        peaks_rune::native_preview_art::PreviewArt::ValViperPosterPortrait,
    ),
    (
        "Cypher",
        peaks_rune::native_preview_art::PreviewArt::ValCypherPosterPortrait,
    ),
];
const RANKS: [(&str, peaks_rune::native_rank_art::RankArt); 7] = [
    (
        "Diamond 2",
        peaks_rune::native_rank_art::RankArt::ValDiamond2,
    ),
    (
        "Diamond 3",
        peaks_rune::native_rank_art::RankArt::ValDiamond3,
    ),
    (
        "Ascendant 1",
        peaks_rune::native_rank_art::RankArt::ValAscendant1,
    ),
    (
        "Ascendant 2",
        peaks_rune::native_rank_art::RankArt::ValAscendant2,
    ),
    (
        "Ascendant 3",
        peaks_rune::native_rank_art::RankArt::ValAscendant3,
    ),
    (
        "Immortal 1",
        peaks_rune::native_rank_art::RankArt::ValImmortal1,
    ),
    (
        "Immortal 2",
        peaks_rune::native_rank_art::RankArt::ValImmortal2,
    ),
];
const MARK: peaks_rune::native_preview_art::PreviewArt =
    peaks_rune::native_preview_art::PreviewArt::ValGameMark;

#[derive(Default)]
pub(crate) struct Art {
    portraits: [Option<Image>; 10],
    ranks: [Option<Image>; 7],
    mark: Option<Image>,
}
impl Art {
    fn load() -> Self {
        if dataset().is_none() {
            return Self::default();
        }
        let cache = rune::ImageCache::new(Arc::new(|| {}));
        // 1× card boxes are only ~190×232. Cap decoded images at 348px
        // for typical 150% scaling; no source-resolution portrait in RAM.
        let portraits = PORTRAITS.map(|(_, art)| cache.load_scaled(art.bytes(), 348., 1.));
        let ranks = RANKS.map(|(_, rank)| cache.load_scaled(rank.bytes(), 40., 1.));
        let mark = cache.load_scaled(MARK.bytes(), 42., 1.);
        let load = |image: Image| image.wait().is_ok().then_some(image);
        Self {
            portraits: portraits.map(load),
            ranks: ranks.map(load),
            mark: load(mark),
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    art: Batch<Art>,
    pub(crate) return_focus: Option<&'static str>,
    pub(crate) tag_dialog: Option<(usize, usize, bool)>,
}
pub(crate) fn start_art(s: &mut Shell) {
    Batch::request(s, |s| &mut s.abyss_report.art, Art::load);
}

fn chip(s: &str, fill: Color, ink: Color) -> El {
    row()
        .h(22.)
        .px(8.)
        .radius(6.)
        .fill(fill)
        .center()
        .child(copy(s, 11.5, 450., false).color(ink))
}
const BACK_ICON: rune::Icon = rune::Icon {
    name: "peaks-report-back",
    view: 24.0,
    body: r#"<path d="m12 19-7-7 7-7m-7 7h14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const SCOREBOARD_ICON: rune::Icon = rune::Icon {
    name: "peaks-report-scoreboard",
    view: 24.0,
    body: r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2m20 0v-2a4 4 0 0 0-3-3.9M16 3.1a4 4 0 0 1 0 7.8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="9" cy="7" r="4" fill="none" stroke="currentColor" stroke-width="2"/>"#,
};
const PERFORMANCE_ICON: rune::Icon = rune::Icon {
    name: "peaks-report-performance",
    view: 24.0,
    body: r#"<path d="M3 3v18h18M8 16v-3m5 3V8m5 8v-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const SHARE_ICON: rune::Icon = rune::Icon {
    name: "peaks-report-share",
    view: 24.0,
    body: r#"<path d="m8.6 10.4 6.8-3.8m-6.8 7 6.8 3.8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><g fill="none" stroke="currentColor" stroke-width="2"><circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/></g>"#,
};
const CLOCK_ICON: rune::Icon = rune::Icon {
    name: "peaks-report-clock",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M12 7v5l3 2" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
const CALENDAR_ICON: rune::Icon = rune::Icon {
    name: "peaks-report-calendar",
    view: 24.0,
    body: r#"<rect x="3" y="5" width="18" height="16" rx="2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M8 3v4m8-4v4M3 10h18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

fn icon_button(key: &'static str, label: &'static str, glyph: &'static rune::Icon) -> El {
    action(key, label)
        .size(34., 32.)
        .px(0.)
        .child(rune::icon(glyph, 16.).color(t::secondary()).a11y_hidden())
        .help(label)
}

fn report_timestamp(key: &'static str, symbol: &'static rune::Icon, caption: &'static str) -> El {
    row()
        .key(key)
        .gap(6.)
        .center_y()
        .child(rune::icon(symbol, 14.).color(t::secondary()).a11y_hidden())
        .child(copy(caption, 12.5, 500., true))
}
pub(crate) fn heading(s: &Shell) -> El {
    let l = s.language;
    let back = [
        "Back to history",
        "Retour à l’historique",
        "기록으로 돌아가기",
    ][l];
    let score = ["Scoreboard", "Tableau des scores", "점수판"][l];
    let analysis = ["Performance", "Performances", "성과"][l];
    let share = ["Share match", "Partager la partie", "경기 공유"][l];
    let mut logo = row().size(24., 24.);
    if let Some(img) = &s.abyss_report.art.images.mark {
        logo = logo.pixels_fit(img.pixels(), SurfaceFit::Fit);
    }
    let mut heading = row()
        .key("page-title")
        .role("group")
        .w_full()
        .h(64.)
        .px(24.)
        .gap(10.)
        .center_y()
        .child(
            icon_button("val-back", back, &BACK_ICON)
                .fill(t::surface())
                .on_press(crate::rune_val_profile::return_from_abyss),
        )
        .child(logo.a11y_hidden())
        .child(
            copy("Abyss", 24., 650., false)
                .font(
                    rune::tok::TextStyle::new(24., 650.)
                        .family(rune::tok::Family::Named(
                            "Segoe UI Variable Display, Segoe UI",
                        ))
                        .tracking(-0.35),
                )
                .role("heading")
                .level(1),
        )
        .child(chip(
            ["Competitive", "Compétition", "경쟁전"][l],
            t::muted(),
            t::primary(),
        ))
        .child(chip(
            ["Victory", "Victoire", "승리"][l],
            Color::srgb(0x1c2422),
            Color::srgb(0x8db3a2),
        ))
        .child(el().grow(1.0))
        .child(copy("13 — 8", 20., 700., false))
        .child(report_timestamp(
            "report-header-duration",
            &CLOCK_ICON,
            "34:12",
        ))
        .child(report_timestamp(
            "report-header-played",
            &CALENDAR_ICON,
            ["42 min ago", "il y a 42 minutes", "42분 전"][l],
        ))
        .child(
            row()
                .gap(4.)
                .radius(7.)
                .fill(Color::srgb(0x151619))
                .child(
                    icon_button("val-report-scoreboard", score, &SCOREBOARD_ICON)
                        .fill(if s.valorant_profile.performance() {
                            t::surface()
                        } else {
                            t::muted()
                        })
                        .on_press(|s: &mut Shell| {
                            s.valorant_profile.show_report_performance(false)
                        }),
                )
                .child(
                    icon_button("val-report-performance", analysis, &PERFORMANCE_ICON)
                        .fill(if s.valorant_profile.performance() {
                            t::muted()
                        } else {
                            t::surface()
                        })
                        .on_press(|s: &mut Shell| s.valorant_profile.show_report_performance(true)),
                ),
        );
    if s.recap.review.is_none() {
        heading = heading.child(
            icon_button("preview-poster-open", share, &SHARE_ICON)
                .border(1., t::edge())
                .radius(12.)
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    s.prepare_demo_poster();
                    tx.focus_when_shown("preview-poster-close", tx.focus_visible());
                }),
        );
    }
    heading
}
fn rank(art: &Art, value: &str, caption: &str, l: usize) -> El {
    let mut icon = el().size(21., 21.).shrink_by(0.).a11y_hidden();
    if let Some(image) = RANKS
        .iter()
        .position(|(name, _)| *name == value)
        .and_then(|i| art.ranks[i].as_ref())
    {
        icon = icon.pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    // Preserve tier and number as declared; only translate tier words.
    let translated = if l == 1 {
        value
            .replace("Diamond", "Diamant")
            .replace("Immortal", "Immortel")
    } else {
        value.to_string()
    };
    row()
        .grow(1.0)
        .min_w(0.)
        .gap(4.0)
        .center_y()
        .child(icon)
        .child(
            col()
                .grow(1.0)
                .min_w(0.)
                .gap(2.)
                .child(
                    copy(translated, 9.5, 450., true)
                        .font(
                            rune::tok::TextStyle::new(9.5, 400.)
                                .family(rune::tok::Family::Named("Segoe UI, Arial")),
                        )
                        .truncate(),
                )
                .child(
                    copy(caption, 10., 600., false)
                        .font(
                            rune::tok::TextStyle::new(10., 600.)
                                .family(rune::tok::Family::Named("Cascadia Mono, Consolas")),
                        )
                        .truncate(),
                ),
        )
}
fn card(s: &Shell, team: usize, i: usize, p: Member) -> El {
    let l = s.language;
    let key = PLAYER_KEYS[team][i];
    let art = &s.abyss_report.art.images;
    let name = p
        .nick
        .unwrap_or(["Hidden player", "Joueur masqué", "숨겨진 플레이어"][l]);
    let party = if p.party {
        format!(", {} {}", ["Party", "Groupe", "그룹"][l], team + 1)
    } else {
        String::new()
    };
    let tone = if p.own {
        ["You", "Vous", "나"][l]
    } else if team == 0 {
        ["Ally", "Allié", "아군"][l]
    } else {
        ["Opponent", "Adversaire", "상대"][l]
    };
    let palette = if p.own {
        CardTone::Own
    } else if team == 0 {
        CardTone::Ally
    } else {
        CardTone::Opponent
    };
    let mut tile = shared::player_card(key, format!("{name}, {tone}{party}"), palette);
    if let Some(img) = PORTRAITS
        .iter()
        .position(|(agent, _)| *agent == p.agent)
        .and_then(|n| art.portraits[n].as_ref())
    {
        tile = tile
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .pixels_fit(img.pixels(), SurfaceFit::Fill)
                    .a11y_hidden(),
            )
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .linear_gradient(
                        180_f32.to_radians(),
                        [
                            (0., Color::srgba(0x090b0db3)),
                            (0.22, Color::srgba(0x090b0d00)),
                            (0.45, Color::srgba(0x090b0d33)),
                            (1., Color::srgba(0x0b0c0de6)),
                        ],
                    )
                    .a11y_hidden(),
            );
        for x in [40., 80., 120.] {
            tile = tile.child(
                el().absolute(x, 0.)
                    .w(1.)
                    .h_full()
                    .fill(Color::srgba(0xffffff07))
                    .a11y_hidden(),
            );
        }
    }
    if p.party {
        tile = tile.child(
            el().absolute(0., 0.)
                .w_full()
                .h(2.)
                .a11y_hidden()
                .fill(Color::srgb(if team == 0 { 0xf3cf63 } else { 0xc487ef })),
        );
    }
    let player_key = match (team, i) {
        (0, 0) => "report-player-0-0",
        (0, 1) => "report-player-0-1",
        (0, 2) => "report-player-0-2",
        (0, 3) => "report-player-0-3",
        (0, 4) => "report-player-0-4",
        (1, 0) => "report-player-1-0",
        (1, 1) => "report-player-1-1",
        (1, 2) => "report-player-1-2",
        (1, 3) => "report-player-1-3",
        _ => "report-player-1-4",
    };
    let mut id = shared::player_identity(player_key, name);
    if let Some(nick) = p.nick {
        id = id
            .role("button")
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut Shell| {
                s.abyss_report.return_focus = Some(player_key);
                s.open_player_preview(nick);
            });
    }
    let detail_text = |value: String| copy(value,9.8,460.,true)
        .font(rune::tok::TextStyle::new(9.8,400.).family(rune::tok::Family::Named("Segoe UI, Arial")))
        .color(Color::srgb(0xc7c8cb)).min_w(0.).truncate_fade();
    let details = row().w_full().min_w(0.).gap(5.).center_y()
        .child(detail_text(p.agent.to_string()));
    let details = if let Some(n)=p.level {
        details.child(detail_text(format!("{} {n}",["Level","Niveau","레벨"][l])).grow(1.))
    } else {details};
    let mut marks = row().h(22.).w_full().gap(4.0).center_y();
    // Tags are intentionally sourced separately for recent history vs this match.
    marks = tags_row(s, team, i, p.tags, marks);
    let mut stats = shared::valorant_stats(
        &p.stats.kda(),
        ["Overall", "Global", "\u{c804}\u{ccb4}"][l],
        ["Match", "Partie", "\u{acbd}\u{ae30}"][l],
        None,
    );
    for (metric, name) in CombatMetric::COLUMNS {
        stats = stats.child(metric_row(
            name,
            &p.recent.display(metric, l),
            &p.stats.display(metric, l),
            false,
        ));
    }
    let hs = format!(
        "HS%: {} / {}",
        p.recent.display(CombatMetric::HeadshotPercent, l),
        p.stats.display(CombatMetric::HeadshotPercent, l)
    );
    stats = stats.role("group").label(hs);
    tile.child(
        shared::player_body()
            .child(id)
            .child(details)
            .child(
                row()
                    .w_full()
                    .h(32.)
                    .gap(6.)
                    .center_y()
                    .child(rank(art, p.current, ["Current", "Actuel", "현재"][l], l))
                    .child(rank(art, p.peak, p.season, l)),
            )
            .child(marks)
            .child(stats),
    )
}

fn tags_row(s: &Shell, team: usize, i: usize, tags: Tags, mut marks: El) -> El {
    debug_assert!(tags.len() <= 6);
    let max_frac = if tags.card_tags().count() > 1 {
        0.5
    } else {
        1.0
    };
    for tag in tags.card_tags() {
        let l = s.language;
        let label = tag.label(l);
        let from_match = tag.from_match();
        let k = format!("report-tag-{team}-{i}-{}", usize::from(from_match));
        let base = if from_match {
            Color::srgb(0x161618)
        } else {
            Color::srgb(0xfafafa)
        };
        let ink = if from_match { t::primary() } else { t::body() };
        marks = marks.child(
            row()
                .key(k)
                .role("button")
                .label(label)
                .focusable(true)
                .press_on_return()
                .w((12. + label.chars().count() as f32 * 4.05).min(162.0))
                .max_w_frac(max_frac)
                .shrink()
                .min_w(0.)
                .h(22.)
                .px(5.)
                .radius(0.)
                .center_y()
                .fill(base)
                .border(1., Color::srgba(0xece8e13b))
                .child(
                    text(label)
                        .w_full()
                        .truncate()
                        .font(
                            rune::tok::TextStyle::new(8.6, 400.)
                                .family(rune::tok::Family::Named("Segoe UI, Arial")),
                        )
                        .color(ink),
                )
                .on_press(move |s: &mut Shell, tx: &mut Tx| {
                    s.abyss_report.tag_dialog = Some((team, i, from_match));
                    tx.focus_when_shown("report-tag-close", tx.focus_visible());
                }),
        );
    }
    marks
}
fn close_tag(s: &mut Shell, tx: &mut Tx) {
    if let Some((team, i, matched)) = s.abyss_report.tag_dialog.take() {
        tx.focus_when_shown(
            format!("report-tag-{team}-{i}-{}", usize::from(matched)),
            tx.focus_visible(),
        );
    }
}
pub(crate) fn tag_overlay(s: &Shell) -> Option<El> {
    if s.route != Route::ValorantProfile
        || s.is_locked()
        || s.accounts.private_mode()
        || !s.valorant_profile.abyss_selected()
        || s.valorant_profile.performance()
        || s.player_profile.is_some()
    {
        return None;
    }
    let (team, i, matched) = s.abyss_report.tag_dialog?;
    let tag = dataset()?
        .get(team)?
        .roster
        .get(i)?
        .tags
        .card_tags()
        .find(|t| t.from_match() == matched)?;
    let l = s.language;
    let label = tag.label(l);
    let source = if matched {
        ["This match", "Cette partie", "이번 경기"][l]
    } else {
        ["Past games", "Parties précédentes", "이전 경기"][l]
    };
    let done = ["Close", "Fermer", "닫기"][l];
    Some(
        col()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .px(20.)
            .fill(Color::srgba(0x00000068))
            .child(
                col()
                    .key("report-tag-dialog")
                    .role("dialog")
                    .label(label)
                    .w_full()
                    .max_w(440.)
                    .radius(14.)
                    .border(1., t::edge())
                    .fill(t::card())
                    .px(19.)
                    .py(16.)
                    .gap(12.)
                    .modal_tx(false, close_tag)
                    .child(body(label))
                    .child(subdued(source))
                    .child(body(tag.detail(l)).wrap())
                    .child(
                        row().justify_end().child(
                            action("report-tag-close", done)
                                .child(body(done))
                                .on_press(close_tag),
                        ),
                    ),
            ),
    )
}

pub(crate) fn content(s: &Shell) -> El {
    let l = s.language;
    let mut report = shared::report_board("completed-match-scoreboard");
    if let Some(teams) = dataset() {
        for (index, team) in teams.iter().enumerate() {
            let name = if index == 0 {
                ["Your team", "Ton équipe", "아군"][l]
            } else {
                ["Opponents", "Adversaires", "상대 팀"][l]
            };
            let verdict = if team.won {
                ["Victory", "Victoire", "승리"][l]
            } else {
                ["Defeat", "Défaite", "패배"][l]
            };
            let mut cards = shared::team_roster(format!("abyss-cards-{index}"));
            for (i, p) in team.roster.iter().copied().enumerate() {
                cards = cards.child(card(s, index, i, p));
            }
            report = report.child(shared::team_section(
                format!("abyss-team-{index}"),
                name,
                name,
                Some(format!(
                    "5 {} ({verdict})",
                    ["players", "joueurs", "플레이어"][l]
                )),
                Some(team.score.to_string()),
                [cards],
            ));
        }
    } else {
        report = report.child(
            subdued(
                [
                    "Report not available",
                    "Rapport indisponible",
                    "리포트를 사용할 수 없음",
                ][l],
            )
            .role("status"),
        );
    }
    let content = if s.valorant_profile.performance() {
        let perf = crate::player_history::completed_abyss()
            .map(|report| crate::player_history::performance(report, l))
            .unwrap_or_else(el);
        col().w_full().child(perf)
    } else {
        report
    };
    col()
        .key("valorant-match-report-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content)
}

#[cfg(test)]
#[path = "../qa/shared_watchlist_capture.rs"]
mod report_capture;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_report_contract_preview_uses_two_five_card_rows() {
        let mut rt = crate::preview_boot::preview_app_in_population(
            None,
            crate::preview_updates_flow::Startup::default(),
            crate::preview_accounts::Population::Empty,
        )
        .headless_runtime((1280., 900.), rune::Env::new(true, 1.));
        rt.update(|s, tx| {
            tx.instant();
            s.accounts = crate::account_view::State::default();
            s.language = 1;
            s.route = crate::Route::ValorantProfile;
            s.valorant_profile.open_abyss_report();
        });
        rt.frame(0.);
        assert!(rt.find("completed-match-scoreboard").is_some());
        for roster in PLAYER_KEYS {
            for card in roster {
                assert!(rt.find(card).is_some(), "{card}");
            }
        }
        report_capture::capture_in(
            &mut rt,
            "completed-match-scoreboard",
            "preview-report.rgba",
            "PEAKS_QA_SHARED_REPORT_DIR",
        );
    }
    #[test]
    fn report_preserves_electron_role_pairing_and_exact_team_boundaries() {
        let r = dataset().unwrap();
        assert_eq!(r.map(|t| (t.score, t.won)), [(13, true), (8, false)]);
        assert_eq!(
            r[0].roster.map(|p| p.agent),
            ["Jett", "Raze", "Sova", "Omen", "Sage"]
        );
        assert_eq!(
            r[1].roster.map(|p| p.agent),
            ["Reyna", "Breach", "Fade", "Viper", "Cypher"]
        );
        let owner = r[0].roster[3];
        assert!(owner.own && owner.party);
        assert_eq!(owner.level, Some(284));
        assert_eq!(owner.stats.kda(), "24 / 13 / 6");
        assert_eq!(owner.stats.display(CombatMetric::KillDeath, 1), "1,85");
        assert_eq!(owner.stats.display(CombatMetric::CombatPerRound, 1), "318");
        assert_eq!(owner.stats.display(CombatMetric::DamagePerRound, 1), "237");
        assert_eq!(owner.stats.display(CombatMetric::HeadshotPercent, 1), "31%");
        assert_eq!(owner.recent.display(CombatMetric::CombatPerRound, 1), "256");
        assert_eq!(
            r[0].roster[0]
                .stats
                .display(CombatMetric::CombatPerRound, 1),
            FALLBACK
        );
        assert_eq!(r[1].roster[4].stats.kda(), "4 / 19 / 2");
    }
}
