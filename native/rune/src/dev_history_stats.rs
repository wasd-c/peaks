//! Account totals come from the authorized activity index. Detailed averages use a fixed recent sample.
use super::{
    ArchiveSummary, MatchField::Value, MatchGame, MatchResult, copy, field_text, game_ink, t,
};
use rune::{El, LineCap, Shape, col, el, row};
use std::fmt::Write;

fn metric(value: String, label: &str) -> El {
    col()
        .min_w(0.)
        .grow(1.)
        .gap(5.)
        .child(copy(value, 17., 650., false).truncate_fade())
        .child(copy(label, 11., 450., true).truncate_fade())
}

// A chart never joins point totals across promotion, demotion or season boundaries.
fn recent_division(
    points: &[(u64, crate::product_watchlist::Rank)],
) -> &[(u64, crate::product_watchlist::Rank)] {
    let Some((_, last)) = points.last() else {
        return points;
    };
    let offset = points
        .iter()
        .rposition(|(_, r)| (r.tier, r.division) != (last.tier, last.division))
        .map_or(0, |i| i + 1);
    &points[offset..]
}

fn gain(text: &str, unit: &str) -> Option<i64> {
    let points = text.strip_suffix(unit)?.trim_end().parse::<i64>().ok()?;
    (points.unsigned_abs() <= 1_000_000).then_some(points)
}

#[cfg(feature = "daily")]
pub(super) fn overview(
    s: &super::ReadSurface,
    game: Option<MatchGame>,
    count: usize,
    width: f32,
) -> El {
    let l = s.locale;
    let m = s.reader.history_metrics().unwrap_or_default();
    let sample: Vec<_> = if game.is_some() {
        (0..count.min(20))
            .filter_map(|i| s.reader.archive_row(i))
            .collect()
    } else {
        vec![]
    };
    let mut line = row()
        .key("dev-game-stats")
        .w_full()
        .h(if game.is_some() { 92. } else { 68. })
        .fill(t::card())
        .clip_rounded(10.)
        .center_y()
        .shrink_by(0.)
        .gap(if width >= 900. { 22. } else { 12. })
        .pr(16.);
    if let Some(game) = game {
        line = line.child(
            hero(s, game, &sample)
                .w((width * 0.28).clamp(188., 400.))
                .grow(0.)
                .flex_basis((width * 0.28).clamp(188., 400.))
                .h(92.),
        );
    } else {
        line = line.pl(20.);
    }
    line = line.child(
        metric(count.to_string(), l.text(["Matches", "Parties", "경기"]))
            .key("product-history-summary-count"),
    );
    if m.outcomes > 0 {
        let title = if game == Some(MatchGame::Tft) {
            "Top 4"
        } else {
            l.text(["Win rate", "Victoires", "승률"])
        };
        line = line.child(
            metric(
                format!("{:.0} %", m.wins as f64 * 100. / m.outcomes as f64),
                title,
            )
            .help(format!("{title}   {} / {}", m.wins, m.outcomes)),
        );
    }
    if m.seconds > 0 && (width > 780. || game.is_none()) {
        line = line.child(metric(
            format!("{} h {:02}", m.seconds / 3600, m.seconds % 3600 / 60),
            l.text(["Time played", "Temps de jeu", "플레이 시간"]),
        ));
    }
    if let Some(points) = m.delta {
        let unit = if game == Some(MatchGame::Valorant) {
            "RR"
        } else {
            "LP"
        };
        line = line.child(metric(
            format!("{points:+} {unit}"),
            l.text(["Net change", "Variation", "변동"]),
        ));
    }
    if let Some(game) = game
        && width >= 840.
    {
        let ranks = s.reader.rank_history(game);
        let recent = recent_division(&ranks);
        if recent.len() > 1 {
            let ratings: Vec<_> = recent
                .iter()
                .filter_map(|(_, r)| r.rating.map(f64::from))
                .collect();
            let low = ratings.iter().copied().fold(f64::INFINITY, f64::min);
            let high = ratings.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mut path = String::new();
            for (i, v) in ratings.iter().enumerate() {
                let x = 2. + 296. * i as f32 / (ratings.len() - 1) as f32;
                let y = if high == low {
                    20.
                } else {
                    37. - 34. * (v - low) / (high - low)
                };
                let _ = write!(path, "{} {x:.2} {y:.2} ", if i == 0 { "M" } else { "L" });
            }
            let shape = Shape::new()
                .stroke_svg(&path, 2., LineCap::Round, game_ink(Value(game)))
                .view_box(300., 40.);
            let date = |ms| {
                super::local_date(ms)
                    .map(|(t, _)| t[..10].to_owned())
                    .unwrap_or_default()
            };
            line = line.child(
                col()
                    .w((width * 0.24).min(370.))
                    .gap(6.)
                    .child(el().w_full().h(38.).shape(shape).a11y_hidden())
                    .child(
                        copy(
                            format!(
                                "{}   {} – {}",
                                l.text(["Trend", "Progression", "추이"]),
                                date(recent[0].0),
                                date(recent.last().unwrap().0)
                            ),
                            11.,
                            490.,
                            true,
                        )
                        .truncate_fade(),
                    ),
            );
        }
    }
    let mut block = col().w_full().shrink_by(0.).py(8.).child(line);
    if sample.is_empty() || width < 650. {
        return block;
    }
    let mut strip = row()
        .key("daily-recent-stats")
        .w_full()
        .h(40.)
        .px(16.)
        .center_y()
        .gap(18.)
        .fill(t::surface());
    let title = if count > 20 {
        l.text(["Last 20", "20 dernières", "최근 20경기"])
    } else {
        l.text(["Averages", "Moyennes", "평균"])
    };
    strip = strip.child(copy(title, 12., 620., true));
    let entry = |name: &str, v: String| {
        row()
            .center_y()
            .gap(8.)
            .child(copy(name, 11., 510., true).truncate_fade())
            .child(copy(v, 13., 660., false).truncate_fade())
    };
    let mut used = false;
    let mut extra = |label: &str, data: Vec<f64>, precision: usize| {
        if !data.is_empty() {
            let avg = data.iter().sum::<f64>() / data.len() as f64;
            let mut value = format!("{avg:.precision$}");
            if label == "HS" {
                value.push_str(" %");
            }
            used = true;
            Some(entry(label, value))
        } else {
            None
        }
    };
    let stats = || sample.iter().map(|r| &r.personal);
    let values = match game {
        Some(MatchGame::Valorant) => vec![
            extra(
                l.text(["Performance", "Performance", "퍼포먼스"]),
                stats()
                    .filter_map(|p| p.performance.map(f64::from))
                    .collect(),
                0,
            ),
            extra(
                "HS",
                stats()
                    .filter_map(|p| p.shots.filter(|(_, n)| *n > 0.).map(|(h, n)| 100. * h / n))
                    .collect(),
                1,
            ),
        ],
        Some(MatchGame::League) => vec![
            extra(
                l.text(["Damage", "Dégâts", "피해량"]),
                stats().filter_map(|p| p.damage).collect(),
                0,
            ),
            extra(
                l.text(["Vision", "Vision", "시야"]),
                stats().filter_map(|p| p.vision).collect(),
                1,
            ),
        ],
        _ => vec![
            extra(
                l.text(["Avg. place", "Place moyenne", "평균 순위"]),
                stats().filter_map(|p| p.placement.map(f64::from)).collect(),
                1,
            ),
            extra(
                l.text(["Level", "Niveau", "레벨"]),
                stats().filter_map(|p| p.level).collect(),
                1,
            ),
            extra(
                l.text(["Eliminations", "Éliminations", "처치"]),
                stats().filter_map(|p| p.eliminations).collect(),
                1,
            ),
        ],
    };
    let scores: Vec<_> = stats().filter_map(|p| p.kda).collect();
    if game != Some(MatchGame::Tft) && !scores.is_empty() {
        let [k, d, a] =
            [0, 1, 2].map(|i| scores.iter().map(|v| v[i]).sum::<f64>() / scores.len() as f64);
        strip = strip.child(entry("K/D/A", format!("{k:.1} / {d:.1} / {a:.1}")));
        used = true;
    }
    for value in values.into_iter().flatten() {
        strip = strip.child(value);
    }
    if used {
        block = block.child(strip);
    }
    block
}

fn hero(s: &super::ReadSurface, game: MatchGame, page: &[ArchiveSummary]) -> El {
    use crate::native_account_grid::artwork;
    let rank = s
        .reader
        .with_focused_account_card(|_, card, _, _| {
            card?.ranks.iter().find(|r| r.game == game).copied()
        })
        .flatten();
    let mut banner = row()
        .h(108.)
        .min_w(0.)
        .grow(1.)
        .flex_basis(0.)
        .clip_rounded(12.)
        .fill(t::surface());
    #[cfg(feature="daily")]
    let splash = if game==MatchGame::League {
        let ids:Vec<_>=page.iter().filter_map(|m|m.personal.character).collect();
        ids.iter().max_by_key(|id|ids.iter().filter(|other|*other==*id).count()).copied()
            .and_then(crate::daily_art::Asset::splash).and_then(|id|s.portraits.board(id))
    } else {None};
    #[cfg(not(feature="daily"))]
    let splash:Option<&rune::Image>=None;
    if let Some(image)=splash {
        banner=banner.pixels_fit(image.pixels(),rune::SurfaceFit::Fill);
    } else if let Some(scene) = page
        .iter()
        .find_map(super::landscape)
        .and_then(|id| s.portraits.landscape(id))
    {
        banner = banner.pixels_fit(scene.pixels(), rune::SurfaceFit::Fill);
    }
    let mut details = row()
        .w_full()
        .h_full()
        .center_y()
        .gap(10.)
        .px(12.)
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [
                (0., t::surface()),
                (0.65, t::surface().alpha(0.84)),
                (1., t::surface().alpha(0.35)),
            ],
        );
    let mut title = col().min_w(0.).grow(1.).gap(5.);
    if let Some(rank) = rank {
        let tier = s.locale.text(crate::product_watchlist::TIERS[rank.tier]);
        let name = format!("{tier} {}", rank.division.unwrap_or(""));
        details = details.child(
            artwork(s.portraits.rank(rank), 52., "")
                .role("image")
                .label(name.clone()),
        );
        title = title.child(copy(name, 19., 700., false).truncate_fade());
        if let Some(points) = rank.rating {
            let unit = if game == MatchGame::Valorant {
                "RR"
            } else {
                "LP"
            };
            title = title.child(copy(format!("{points} {unit}"), 13., 650., false));
        }
    } else {
        title = title
            .child(
                copy(
                    super::super::watchlist_view::game_title(game),
                    15.,
                    650.,
                    false,
                )
                .truncate_fade(),
            )
            .child(
                copy(
                    s.locale.text([
                        "Rank unavailable",
                        "Classement indisponible",
                        "등급 정보 없음",
                    ]),
                    11.,
                    500.,
                    true,
                )
                .truncate_fade(),
            );
    }
    if cfg!(feature = "daily") && game != MatchGame::League {
        return banner.child(details.child(title));
    }
    let characters: Vec<_> = page.iter().filter_map(|r| r.personal.character).collect();
    if let Some((count, id)) = characters
        .iter()
        .map(|id| (characters.iter().filter(|x| *x == id).count(), *id))
        .max_by_key(|(n, _)| *n)
    {
        title = title.child(
            copy(
                format!("{} × {count}", s.locale.text(id.entry().names)),
                12.,
                500.,
                false,
            )
            .truncate_fade(),
        );
        details = details.child(title);
        if splash.is_none() {
            details=details.child(artwork(s.portraits.get(id), if cfg!(feature="daily") {52.} else {78.}, "")
                .clip_rounded(7.).help(s.locale.text(id.entry().names)));
        }
    } else {
        details = details.child(title);
    }
    banner.child(details)
}

pub(super) fn view(s: &super::ReadSurface, game: MatchGame, page: &[ArchiveSummary]) -> El {
    let unit = if game == MatchGame::Valorant {
        "RR"
    } else {
        "LP"
    };
    let mut totals = vec![0];
    let mut wins = 0;
    let mut known = 0;
    let mut duration = 0;
    let mut timed = 0;
    let mut kda = [0.; 3];
    let mut scored = 0;
    let mut places = 0;
    let mut placed = 0;
    for record in page.iter().rev() {
        if let Some(points) = field_text(&record.delta).and_then(|v| gain(v, unit)) {
            totals.push(totals.last().unwrap() + points);
        }
        match record.result {
            Value(MatchResult::Win) => {
                wins += 1;
                known += 1;
            }
            Value(MatchResult::Defeat | MatchResult::Draw) => known += 1,
            _ => {}
        }
        if let Value(seconds) = record.duration_seconds
            && seconds > 0
        {
            duration += seconds;
            timed += 1;
        }
        if let Some(stats) = record.personal.kda {
            for i in 0..3 {
                kda[i] += stats[i];
            }
            scored += 1;
        }
        if let Some(p) = record.personal.placement {
            placed += 1;
            places += u32::from(p);
        }
    }
    let mut stats = row().w_full().h(52.).gap(16.).center_y().child(metric(
        s.reader
            .history_selection_count()
            .unwrap_or(page.len())
            .to_string(),
        s.locale.text(["Matches", "Parties", "경기"]),
    ));
    if game == MatchGame::Tft && placed > 0 {
        stats = stats.child(metric(
            format!("{:.1}", places as f64 / placed as f64),
            "Place moyenne",
        ));
    } else if known > 0 {
        stats = stats.child(metric(
            format!("{:.0} %", 100. * wins as f64 / known as f64),
            &format!("Victoires ({wins}/{known})"),
        ));
    }
    if scored > 0 {
        let [k, d, a] = kda.map(|v| v / scored as f64);
        stats = stats.child(metric(format!("{k:.1} / {d:.1} / {a:.1}"), "K/D/A moyen"));
    }
    let rate = |pairs: Vec<(f64, f64)>| {
        let (num, den) = pairs
            .into_iter()
            .fold((0., 0.), |(x, y), (a, b)| (x + a, y + b));
        (den > 0.).then(|| num / den)
    };
    if let Some(acs) = rate(page.iter().filter_map(|r| r.personal.combat).collect()) {
        stats = stats.child(metric(format!("{acs:.0}"), "ACS"));
    }
    if let Some(hs) = rate(page.iter().filter_map(|r| r.personal.shots).collect()) {
        stats = stats.child(metric(format!("{:.1} %", 100. * hs), "Tirs à la tête"));
    } else if timed > 0 {
        let secs = duration / timed;
        stats = stats.child(metric(
            format!("{}:{:02}", secs / 60, secs % 60),
            "Durée moyenne",
        ));
    }
    let mut block = col()
        .key("dev-game-stats")
        .transition(super::super::dev_panel::arrival())
        .w_full()
        .py(8.)
        .gap(8.)
        .shrink_by(0.);
    let count = totals.len() - 1;
    let mut top = row().w_full().gap(12.).child(hero(s, game, page));
    let ranks = s.reader.rank_history(game);
    let recent = recent_division(&ranks);
    let (caption, headline, scope, values) = if recent.len() >= 2 {
        let (first, rank) = recent[0];
        let (last, latest) = recent[recent.len() - 1];
        let date = |ms| {
            super::local_date(ms)
                .map(|(day, _)| day)
                .unwrap_or_default()
        };
        let rank_name = format!(
            "{} {}",
            s.locale.text(crate::product_watchlist::TIERS[rank.tier]),
            rank.division.unwrap_or("")
        );
        if count > 0 {
            stats = stats.child(metric(
                format!("{:+} {unit}", totals.last().unwrap()),
                "Variation",
            ));
        }
        (
            "Progression",
            format!("{} {unit}", latest.rating.unwrap_or_default()),
            format!("{}    {} – {}", rank_name.trim(), date(first), date(last)),
            recent
                .iter()
                .filter_map(|(_, r)| r.rating.map(f64::from))
                .collect::<Vec<_>>(),
        )
    } else if count > 0 {
        (
            "Variation cumulée",
            format!("{:+} {unit}", totals.last().unwrap()),
            format!("Gains et pertes connus ({count}/{})", page.len()),
            totals.into_iter().map(|n| n as f64).collect::<Vec<_>>(),
        )
    } else if game == MatchGame::Tft && placed > 1 {
        (
            "Classements",
            format!("#{:.1}", places as f64 / placed as f64),
            format!("Place moyenne sur {placed} parties"),
            page.iter()
                .rev()
                .filter_map(|r| r.personal.placement.map(|p| -(p as f64)))
                .collect(),
        )
    } else if scored > 1 {
        (
            "Éliminations",
            format!("{:.1}", kda[0] / scored as f64),
            format!("Moyenne sur {scored} parties"),
            page.iter()
                .rev()
                .filter_map(|r| r.personal.kda.map(|kda| kda[0]))
                .collect(),
        )
    } else {
        ("", String::new(), String::new(), vec![])
    };
    if values.len() > 1 {
        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
        let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut path = String::new();
        for (i, total) in values.iter().enumerate() {
            let x = 2. + 296. * i as f32 / (values.len() - 1) as f32;
            let y = if high == low {
                25.
            } else {
                46. - 42. * (total - low) as f32 / (high - low) as f32
            };
            let _ = write!(path, "{} {x:.2} {y:.2} ", if i == 0 { "M" } else { "L" });
        }
        let color = game_ink(Value(game));
        let shape = Shape::new()
            .stroke_svg(&path, 2., LineCap::Round, color)
            .view_box(300., 50.);
        top = top.child(
            col()
                .grow(1.)
                .flex_basis(0.)
                .min_w(0.)
                .h(108.)
                .radius(12.)
                .fill(t::card())
                .px(12.)
                .py(9.)
                .gap(3.)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .justify_between()
                        .child(copy(caption, 13., 600., false).truncate_fade())
                        .child(copy(headline, 17., 700., false).color(color)),
                )
                .child(el().w_full().h(48.).shape(shape).a11y_hidden())
                .child(copy(scope, 11., 450., true).truncate_fade()),
        );
    }
    block = block.child(top);
    block
        .child(stats.radius(10.).px(12.).fill(t::card()))
        .child(el().w_full().h(1.).fill(t::edge()))
}

#[test]
fn dev_workspace_points_require_the_right_unit() {
    assert_eq!(gain("-20 RR", "RR"), Some(-20));
    assert_eq!(gain("+12 LP", "RR"), None);
    assert_eq!(gain("0 LP", "LP"), Some(0));
    assert_eq!(gain("unknown", "LP"), None);
}

#[test]
fn daily_rank_history_keeps_only_current_division() {
    use crate::product_watchlist::Rank;
    let r = Rank {
        game: MatchGame::League,
        tier: 7,
        division: Some("II"),
        rating: Some(90),
        leaderboard: None,
    };
    let promoted = Rank {
        division: Some("I"),
        rating: Some(9),
        ..r
    };
    let samples = [
        (1, r),
        (2, promoted),
        (
            3,
            Rank {
                rating: Some(31),
                ..promoted
            },
        ),
    ];
    let result = recent_division(&samples);
    assert!(result == &samples[1..]);
    assert!(recent_division(&[]).is_empty());
}
