//! Layout-only presentation of the existing authorized history window.
//! Every visible row retains its existing reader index and action.
use super::{Locale, ReadSurface, archive_line, button, history_filter_key, score, status};
use crate::{
    native_match_view::report_copy as copy,
    native_ui::{action, body, panel},
    product_bridge::{
        ArchiveStatus, ArchiveSummary, HistoryFilter, MatchField, MatchGame, MatchResult,
    },
    product_reader::Intent,
    theme as t,
};
use rune::{Color, El, Tx, col, el, row};

pub(super) fn history_filters(l: Locale, selected: HistoryFilter, pending: bool, width: f32) -> El {
    let wide = width >= 620.;
    let mut filters = row()
        .key("product-history-filters")
        .role("group")
        .label(l.text([
            "Filter by game",
            "Filtrer par jeu",
            "\u{AC8C}\u{C784}\u{BCC4} \u{D544}\u{D130}",
        ]))
        .w_full()
        .min_w(0.)
        .h(44.)
        .px(if wide { 24. } else { 12. })
        .gap(if wide { 20. } else { 4. })
        .center_y();
    for (filter, label, caption, game) in [
        (
            HistoryFilter::All,
            l.text([
                "All games",
                "Tous les jeux",
                "\u{BAA8}\u{B4E0} \u{AC8C}\u{C784}",
            ]),
            l.text(["All", "Tous", "\u{C804}\u{CCB4}"]),
            None,
        ),
        (
            HistoryFilter::Valorant,
            "VALORANT",
            "VALORANT",
            Some(MatchGame::Valorant),
        ),
        (
            HistoryFilter::League,
            "League of Legends",
            "LoL",
            Some(MatchGame::League),
        ),
        (
            HistoryFilter::Tft,
            "Teamfight Tactics",
            "TFT",
            Some(MatchGame::Tft),
        ),
    ] {
        let is_selected = filter == selected;
        let mut content = row().min_w(0.).gap(7.).center();
        if let Some(game) = game {
            let game = MatchField::Value(game);
            content = content.child(game_mark(
                game,
                if is_selected {
                    game_ink(game)
                } else {
                    t::secondary()
                },
                17.,
            ));
        }
        if wide || game.is_none() {
            let text = if wide { label } else { caption };
            content = content.child(
                copy(
                    text,
                    12.,
                    if is_selected { 650. } else { 500. },
                    !is_selected,
                )
                .truncate_fade(),
            );
        }
        // Same sole existing filter intent and stable key. Pending hydration
        // cannot be redirected by a click, keyboard or accessibility action.
        let mut tab = action(history_filter_key(filter), label)
            .role("radio")
            .checked(is_selected)
            .aria_disabled(pending)
            .h(44.)
            .min_w(0.)
            .px(8.)
            .radius(0.)
            .gap(0.)
            .fill(t::surface())
            .hover_fill(t::card())
            .child(content);
        if !wide {
            tab = tab.grow(1.).flex_basis(0.);
        } else {
            tab = tab.min_w(if game.is_none() { 88. } else { 118. });
        }
        if is_selected {
            tab = tab.child(
                el().pin_frac(Some(0.), None, Some(0.), Some(0.))
                    .h(2.)
                    .fill(t::primary())
                    .a11y_hidden(),
            );
        }
        tab = tab.on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
            if !s.reader.loading() {
                s.perform(tx, Intent::FilterHistory(filter));
            }
        });
        filters = filters.child(tab);
    }
    filters
}

pub(super) fn selected_game(filter: HistoryFilter) -> Option<MatchGame> {
    match filter {
        HistoryFilter::All => None,
        HistoryFilter::Valorant => Some(MatchGame::Valorant),
        HistoryFilter::League => Some(MatchGame::League),
        HistoryFilter::Tft => Some(MatchGame::Tft),
    }
}

fn game_ink(game: MatchField<MatchGame>) -> Color {
    Color::srgb(match game {
        MatchField::Value(MatchGame::Valorant) => 0xff6879,
        MatchField::Value(MatchGame::League) => 0xd7bd75,
        MatchField::Value(MatchGame::Tft) => 0xcfb0f4,
        _ => 0xe7e6ea,
    })
}

fn game_mark(game: MatchField<MatchGame>, color: Color, size: f32) -> El {
    use MatchGame::*;
    use rune::Shape;
    // Existing canonical game logos use only fixed vector paths. League's
    // asset viewBox (29,7,52,56) has been normalized to zero origin.
    let shape=match game {
        MatchField::Value(Valorant)=>Shape::new().fill_svg("M2 3 L2 12 L11 21 L20 21 Z M22 3 L22 12 L13 12 Z",color).view_box(24.,24.),
        MatchField::Value(League)=>Shape::new().fill_svg("M 29.0046 3.581 C 40.8377 5.1048 50 15.4794 50 28.0508 C 50 32.6096 48.7882 36.8762 46.6862 40.5461 H 45.6971 H 40.3431 C 41.5796 39.0477 42.5811 37.3842 43.3354 35.5683 C 44.3122 33.1937 44.8068 30.654 44.8068 28.0508 C 44.8068 25.435 44.3122 22.908 43.3354 20.5334 C 42.3833 18.235 41.0355 16.1651 39.3045 14.3873 C 37.5734 12.6096 35.558 11.2127 33.3199 10.2477 C 31.9351 9.6381 30.4884 9.2191 29.0046 8.9778 V 3.581 Z M 10.6924 47.035 V 39.2762 C 9.8887 38.1207 9.2087 36.8762 8.6646 35.5683 C 7.6878 33.1937 7.1932 30.654 7.1932 28.0508 C 7.1932 25.435 7.6878 22.908 8.6646 20.5334 C 9.2087 19.2127 9.8887 17.9683 10.6924 16.8254 V 9.054 C 5.3756 13.5746 2 20.4064 2 28.0508 C 2 35.6953 5.3756 42.5143 10.6924 47.035 Z M 25.4189 1.3334 H 11.6569 L 14.2906 6.8572 V 49.2064 L 11.694 54.6667 H 42.8779 L 45.7218 44.2286 H 25.4189 V 1.3334 Z",color).view_box(52.,56.),
        MatchField::Value(Tft)=>Shape::new().fill_svg("M17.0475 11.8985C16.2079 11.3859 16.472 11.7449 16.8292 12.0813C18.3306 13.4946 19.321 14.8849 19.69 16.0851C19.9308 16.869 19.7166 17.3456 19.3566 16.6596C18.8098 15.6184 18.0911 14.8206 17.654 14.4698C17.2199 14.1215 17.2273 14.2883 17.4366 14.5678C18.2913 15.7086 18.7984 16.8588 18.2905 17.7484C17.4566 19.2088 14.09 18.8384 10.7861 16.9301C6.57906 14.4997 3.98243 11.1757 4.9318 9.47436C5.34627 8.73227 6.47339 8.42495 7.80488 8.5364C8.08789 8.56017 8.07232 8.47084 7.82126 8.40487C6.23216 7.98732 4.35964 8.377 3.69369 9.53419C2.47934 11.6449 5.30491 15.5561 10.0104 18.2745C11.0073 18.8502 12.308 19.4928 13.8459 20.007C14.7769 20.3184 14.6434 20.6934 13.0436 20.3832C11.3419 20.0533 9.22442 19.1695 7.2233 17.993C6.645 17.6529 6.56964 17.7881 6.99804 18.2081C7.39491 18.597 8.15096 19.192 9.06429 19.7362C13.7358 22.5197 19.5634 23.2454 21.2373 20.3389C22.7351 17.7381 20.0467 13.7298 17.0475 11.8985Z",color)
            .fill_svg("M1.80078 1.80078L4.30998 6.09811H9.51688V14.583C10.8278 15.6294 13.0053 16.7351 14.4843 16.8324V6.09811H19.6916L22.2008 1.80078H1.80078Z",color).view_box(24.,24.),
        _=>Shape::new().stroke_svg("M3 8h18v13H3z M6 4v5 M18 4v5 M3 12h18",1.3,rune::LineCap::Round,color).view_box(24.,24.),
    };
    el().size(size, size)
        .shape(shape)
        .a11y_hidden()
        .shrink_by(0.)
}

fn result_info(l: Locale, result: MatchField<MatchResult>) -> (&'static str, Color) {
    use MatchResult::*;
    let (label, color) = match result {
        MatchField::Value(Win) => (l.text(["Win", "Victoire", "승리"]), 0x9bd5b2),
        MatchField::Value(Defeat) => (l.text(["Defeat", "Défaite", "패배"]), 0xf2788c),
        MatchField::Value(Draw) => (l.text(["Draw", "Égalité", "무승부"]), 0xb1b1b8),
        MatchField::Value(TopFour) => ("Top 4", 0x9bd5b2),
        MatchField::Value(TopTwo) => ("Top 2", 0xe5ca89),
        MatchField::Value(Placement) => (l.text(["Placement", "Classement", "순위"]), 0xb1b1b8),
        _ => ("", 0x777981),
    };
    (label, Color::srgb(color))
}

fn field_text(value: &MatchField<String>) -> Option<&str> {
    match value {
        MatchField::Value(text) if !text.trim().is_empty() => Some(text),
        _ => None,
    }
}

/// Use Rune's native calendar and the OS timezone at the match time, as
/// Electron did. The offset is available to assistive technology; absent
/// timestamps remain absent.
fn local_date(ms: u64) -> Option<(String, String)> {
    if ms > 253_402_300_799_999 {
        return None;
    }
    Some(format_local_date(rune::time::LocalTime::at(ms as i64)))
}

fn format_local_date(t: rune::time::LocalTime) -> (String, String) {
    let date = format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        t.day, t.month, t.year, t.hour, t.minute
    );
    let minutes = t.offset.unsigned_abs() / 60;
    let zone = format!(
        "UTC{}{:02}:{:02}",
        if t.offset < 0 { '-' } else { '+' },
        minutes / 60,
        minutes % 60
    );
    (date, zone)
}

#[cfg(feature = "dev-vault")]
pub(super) fn landscape(record: &ArchiveSummary) -> Option<super::recap_landscape::Landscape> {
    use super::recap_landscape::Landscape;
    match record.game {
        MatchField::Value(MatchGame::Valorant) => Landscape::resolve_val(field_text(&record.map)?),
        MatchField::Value(MatchGame::League) => Landscape::resolve_league(&record.map),
        MatchField::Value(MatchGame::Tft) => Some(Landscape::Tft),
        _ => None,
    }
}

#[cfg(feature = "dev-vault")]
pub(super) fn primary_score(value: &ArchiveSummary) -> Option<String> {
    let personal = &value.personal;
    match value.game {
        MatchField::Value(MatchGame::Tft) => personal.placement.map(|p| format!("#{p}")),
        MatchField::Value(MatchGame::League) => {
            personal.kda.map(|[k, d, a]| format!("{k}/{d}/{a}"))
        }
        _ => None,
    }
    .or_else(|| score(&value.score))
}

#[cfg(feature = "dev-vault")]
fn daily_summary(
    mut line: El,
    s: &ReadSurface,
    v: &ArchiveSummary,
    width: f32,
    ink: Color,
    result: &str,
    title: &str,
) -> El {
    use MatchField::Value;
    let l = s.locale;
    let p = &v.personal;
    let tight = width < 780.;
    let board = p.board.as_ref().and_then(|b| {
        crate::daily_art::strip(
            l,
            b,
            |id| s.portraits.board(id),
            Some((width - 406.).max(120.)), "",
        )
    });
    if board.is_some() {
        line = line.py(10.);
    }
    let mut outcome = col().w(100.).shrink_by(0.).gap(3.);
    let score = primary_score(v).or_else(|| p.kda.map(|[k, d, a]| format!("{k}/{d}/{a}")));
    if let Some(score) = score {
        outcome = outcome.child(copy(score, 18., 720., false).truncate_fade());
    }
    if !result.is_empty() && !(p.placement.is_some() && v.result == Value(MatchResult::Placement)) {
        outcome = outcome.child(copy(result, 11., 630., false).color(ink).truncate_fade());
    }
    if let Some(delta) = field_text(&v.delta) {
        let color = match delta.trim_start().chars().next() {
            Some('-' | '−') => Color::srgb(0xf2788c),
            Some('+') => Color::srgb(0x9bd5b2),
            _ => t::secondary(),
        };
        outcome = outcome.child(copy(delta, 13., 670., false).color(color));
    }
    line = line.child(outcome);
    if let Some(board) = board {
        let mut info = col()
            .w(68.)
            .gap(5.)
            .child(game_mark(v.game, game_ink(v.game), 22.));
        if let Some(n) = p.level {
            info = info.child(copy(
                format!("{} {n}", l.text(["Lvl", "Niv.", "레벨"])),
                12.,
                600.,
                false,
            ));
        }
        if let Some(n) = p.damage {
            info = info.child(copy(
                format!("{n} {}", l.text(["dmg", "dég.", "피해"])),
                11.,
                500.,
                true,
            ));
        }
        return line.child(info).child(board.grow(1.).flex_basis(0.));
    }
    let portrait = p.character.and_then(|id| s.portraits.get(id));
    let map = landscape(v)
        .filter(|_| v.game == Value(MatchGame::Valorant))
        .and_then(|id| s.portraits.landscape(id));
    let w = if tight || map.is_none() { 52. } else { 94. };
    let mut tile = row()
        .size(w, 52.)
        .clip_rounded(6.)
        .fill(t::body())
        .shrink_by(0.)
        .center_y()
        .a11y_hidden();
    if let Some(scene) = map {
        tile = tile.pixels_fit(scene.pixels(), rune::SurfaceFit::Fill);
    }
    if let Some(pic) = portrait {
        tile = tile.child(
            el().size(52., 52.)
                .pixels_fit(pic.pixels(), rune::SurfaceFit::Fill),
        );
    }
    line = line.child(
        tile.child(
            el().absolute(w - 22., 30.)
                .size(22., 22.)
                .radius(6.)
                .center()
                .fill(t::body())
                .child(game_mark(v.game, game_ink(v.game), 15.)),
        ),
    );
    let mut identity = col().grow(1.).min_w(0.).gap(3.);
    if let Some(id) = p.character {
        identity = identity.child(copy(l.text(id.entry().names), 14., 680., false).truncate_fade());
    }
    if title != "Map unavailable" {
        identity = identity.child(copy(title, 12., 560., false).truncate_fade());
    }
    if let Some(mode) = field_text(&v.mode).filter(|mode| *mode != title) {
        identity = identity.child(copy(mode, 11., 460., true).truncate_fade());
    }
    line = line.child(identity);
    let metric = |text: String, caption: &str, w: f32| {
        col()
            .w(w)
            .gap(4.)
            .child(copy(text, 14., 650., false).truncate_fade())
            .child(copy(caption, 10., 500., true))
    };
    if v.game == Value(MatchGame::Valorant) {
        if let Some([k, d, a]) = p.kda
            && super::score(&v.score).is_some()
        {
            line = line.child(metric(format!("{k}/{d}/{a}"), "K/D/A", 80.));
        }
        if let Some((total, n)) = p.combat {
            line = line.child(metric(format!("{:.0}", total / n), "ACS", 48.));
        }
        if !tight && let Some((head, n)) = p.shots {
            line = line.child(metric(format!("{:.0}%", 100. * head / n), "HS", 48.));
        }
    } else if v.game == Value(MatchGame::League) {
        if let Some(cs) = p.minions {
            if let Value(secs) = v.duration_seconds
                && secs > 0
            {
                line = line.child(metric(
                    format!("{:.1}", cs * 60. / secs as f64),
                    "CS/min",
                    62.,
                ));
            } else {
                line = line.child(metric(cs.to_string(), "CS", 62.));
            }
        }
        if let Some(n) = p.vision {
            line = line.child(metric(
                n.to_string(),
                l.text(["Vision", "Vision", "시야"]),
                54.,
            ));
        }
    }
    line
}

pub(super) fn match_row(
    s: &ReadSurface,
    index: usize,
    value: &ArchiveSummary,
    interactive: bool,
    _width: f32,
) -> El {
    use MatchGame::*;
    let l = s.locale;
    let (result, ink) = result_info(l, value.result);
    #[cfg(feature = "dev-vault")]
    let ink = if value.result == MatchField::Value(MatchResult::Placement)
        && let Some(p) = value.personal.placement
    {
        Color::srgb(if p == 1 {
            0xe9c575
        } else if p <= 4 {
            0x9bd5b2
        } else {
            0xf2788c
        })
    } else {
        ink
    };
    #[cfg(feature="daily")]
    if s.reader.is_dev_read_only(){return daily::match_row(s,index,value,interactive,_width,ink,result);}
    let game = match value.game {
        MatchField::Value(Valorant) => Some(("VALORANT", "VAL")),
        MatchField::Value(League) => Some(("League of Legends", "LoL")),
        MatchField::Value(Tft) => Some(("Teamfight Tactics", "TFT")),
        _ => None,
    };
    let title = field_text(&value.map)
        .or(game.map(|(title, _)| title))
        .unwrap_or(l.text(["Recorded match", "Partie enregistrée", "저장된 경기"]));
    let mode = field_text(&value.mode);
    let mut subtitle = Vec::new();
    #[cfg(feature = "dev-vault")]
    if let Some(id) = value.personal.character {
        subtitle.push(id.entry().names[0]);
    }
    if let Some((game_title, _)) = game
        && game_title != title
        && subtitle.is_empty()
    {
        subtitle.push(game_title);
    }
    if let Some(mode) = mode {
        if mode != title {
            subtitle.push(mode);
        }
    }
    let h = 64.;
    #[cfg(feature = "dev-vault")]
    let daily = s.reader.is_dev_read_only();
    #[cfg(feature = "dev-vault")]
    let h = if daily && value.personal.board.is_some() {
        104.
    } else if daily {
        76.
    } else {
        h
    };
    let mut line = row()
        .w_full()
        .min_h(h)
        .min_w(0.)
        .shrink_by(0.)
        .radius(5.)
        .clip_rounded(5.)
        .role(if interactive { "button" } else { "group" })
        .key(if interactive {
            format!("product-report-{index}")
        } else {
            format!("product-history-preview-{index}")
        })
        .label(archive_line(l, value))
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [
                (0., ink.alpha(0.14)),
                (0.45, ink.alpha(0.03)),
                (1., ink.alpha(0.0)),
            ],
        )
        .child(el().absolute(0., 0.).size(4., h).fill(ink).a11y_hidden())
        .pl(12.)
        .pr(8.)
        .gap(12.)
        .center_y();
    #[cfg(feature = "dev-vault")]
    if daily {
        line = daily_summary(line, s, value, _width, ink, result, title);
        return finish_row(line, value, interactive, index);
    }
    if game.is_some() {
        let color = game_ink(value.game);
        line = line.child(
            el().size(48., 46.)
                .radius(6.)
                .fill(color.alpha(0.11))
                .border(1., color.alpha(0.2))
                .center()
                .a11y_hidden()
                .shrink_by(0.)
                .child(game_mark(value.game, color, 26.)),
        );
    }
    let mut name = col()
        .grow(1.)
        .min_w(0.)
        .gap(4.)
        .child(copy(title, 14., 690., false).truncate());
    if !subtitle.is_empty() {
        name = name.child(copy(subtitle.join("   "), 10., 450., true).truncate());
    }
    line = line.child(name);
    let mut outcome = col().w(92.).min_w(0.).gap(3.);
    let displayed_score = score(&value.score);
    #[cfg(feature = "dev-vault")]
    let displayed_score = displayed_score
        .or_else(|| value.personal.placement.map(|p| format!("#{p}")))
        .or_else(|| value.personal.kda.map(|[k, d, a]| format!("{k}/{d}/{a}")));
    if let Some(score) = &displayed_score {
        outcome = outcome.child(copy(score, 20., 720., false).truncate());
    }
    if !result.is_empty() {
        outcome = outcome.child(copy(result, 11., 580., false).color(ink));
    }
    line = line.child(outcome);
    #[cfg(feature = "dev-vault")]
    if let Some([k, d, a]) = value.personal.kda {
        let kda = format!("{k}/{d}/{a}");
        if displayed_score.is_none_or(|v| v.replace(' ', "") != kda) {
            line = line.child(
                col()
                    .w(84.)
                    .gap(3.)
                    .child(copy(kda, 14., 650., false).truncate())
                    .child(copy("K/D/A", 10., 500., true)),
            );
        }
    }
    #[cfg(feature = "dev-vault")]
    if let Some((stat, caption)) = value
        .personal
        .combat
        .map(|(score, rounds)| (score / rounds, "ACS"))
        .or(value.personal.vision.map(|v| (v, "Vision")))
        .or(value.personal.damage.map(|v| (v, "Dégâts")))
    {
        line = line.child(
            col()
                .w(56.)
                .gap(3.)
                .child(copy(format!("{stat:.0}"), 14., 650., false).truncate())
                .child(copy(caption, 10., 500., true)),
        );
    }
    if let Some(delta) = field_text(&value.delta) {
        let color = match delta.trim_start().chars().next() {
            Some('-' | '−') => Color::srgb(0xf2788c),
            Some('+') => Color::srgb(0x9bd5b2),
            _ => t::secondary(),
        };
        // Preserve the actual reward, including zero and its supplied unit.
        line = line.child(copy(delta, 14., 650., false).color(color).w(78.).truncate());
    }
    finish_row(line, value, interactive, index)
}

fn finish_row(mut line: El, value: &ArchiveSummary, interactive: bool, index: usize) -> El {
    let mut when = col().w(100.).min_w(0.).gap(4.).items_end();
    if let MatchField::Value(ms) = value.played_at_ms
        && let Some((date, zone)) = local_date(ms)
    {
        when = when.child(
            copy(date.clone(), 9.3, 440., true)
                .label(format!("{date} {zone}"))
                .wrap(),
        );
    }
    if let MatchField::Value(secs) = value.duration_seconds {
        when = when.child(copy(
            format!("{}:{:02}", secs / 60, secs % 60),
            11.,
            480.,
            true,
        ));
    }
    line = line.child(when);
    if interactive {
        line = line
            .hover_fill(t::muted())
            .focusable(true)
            .press_on_return()
            .child(copy("›", 16., 500., true).w(11.).a11y_hidden())
            .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                s.perform(tx, Intent::OpenReport(index))
            });
    }
    line
}

fn append_row(
    mut list: El,
    s: &ReadSurface,
    index: usize,
    value: &ArchiveSummary,
    interactive: bool,
    width: f32,
    last_date: &mut Option<(i32, u32, u32)>,
) -> El {
    // Match Electron's day grouping without reordering the reader's verified
    // positions. Older records with no date remain in their original order.
    let date = match value.played_at_ms {
        MatchField::Value(ms) if ms <= 253_402_300_799_999 => {
            let time = rune::time::LocalTime::at(ms as i64);
            Some((time.year, time.month, time.day))
        }
        _ => None,
    };
    if date != *last_date {
        if let Some((year, month, day)) = date {
            list = list.child(
                row().h(25.).px(4.).center_y().child(
                    copy(format!("{day:02}/{month:02}/{year:04}"), 11., 600., true)
                        .role("heading")
                        .level(3),
                ),
            );
        }
        *last_date = date;
    }
    list.child(match_row(s, index, value, interactive, width))
}

#[cfg(feature = "dev-vault")]
#[path = "dev_history_stats.rs"]
mod stats;

#[cfg(feature="daily")]
#[path="daily_history.rs"]
mod daily;

pub(super) fn view(
    s: &ReadSurface,
    mut root: El,
    _back: &'static str,
    loading: &'static str,
    width: f32,
) -> El {
    let l = s.locale;
    if s.reader.history_filter().is_some() {
        let omitted = s.reader.history_omitted_unclassified();
        if omitted > 0 {
            root = root.child(status(
                "product-history-unclassified",
                l.text([
                    "Some records have no recognized game. See All games.",
                    "Certaines parties n'ont pas de jeu reconnu. Voir Tous les jeux.",
                    "게임이 확인되지 않은 기록은 모든 게임에서 확인할 수 있습니다.",
                ]),
            ));
        }
    }
    #[cfg(feature="daily")]
    if s.reader.is_dev_read_only(){return root.child(daily::view(s,loading,width));}
    let label = l.text(["Match history", "Historique des parties", "경기 기록"]);
    let selection = s.reader.history_filter().and_then(selected_game);
    let heading = selection
        .map(|game| format!("{} — {label}", super::watchlist_view::game_title(game)))
        .unwrap_or_else(|| label.to_owned());
    let tint = match s.reader.history_filter() {
        #[cfg(feature = "dev-vault")]
        Some(HistoryFilter::Valorant) if s.reader.is_dev_read_only() => Color::srgb(0x101621),
        Some(HistoryFilter::League) => Color::srgb(0x101d25),
        Some(HistoryFilter::Tft) => Color::srgb(0x191522),
        _ => t::body(),
    };
    let mut list = panel()
        .fill(tint)
        .key("product-history")
        .role("region")
        .label(heading.clone())
        .grow(1.)
        .min_h(0.)
        .px(16.)
        .py(16.)
        .gap(4.)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(
            copy(heading, 14., 630., false)
                .key("product-history-heading")
                .role("heading")
                .level(2),
        );
    // The total activity count already lives in the account header. This
    // count is the authorized selection across all pages, not an observed
    // win count or proof that every full report can be hydrated.
    #[cfg(feature = "dev-vault")]
    let dev = s.reader.is_dev_read_only();
    #[cfg(not(feature = "dev-vault"))]
    let dev = false;
    #[cfg(feature = "dev-vault")]
    if dev
        && let Some(game) = selection
        && let Some(ArchiveStatus::Ready { rows }) = s.reader.archive_status()
        && rows > 0
    {
        let page: Vec<_> = (0..rows)
            .filter_map(|i| s.reader.archive_row(i))
            .filter(|r| r.game == MatchField::Value(game))
            .collect();
        if !page.is_empty() {
            list = list.child(stats::view(s, game, &page));
        }
    }
    if !dev && let Some(count) = s.reader.history_selection_count() {
        list = list.child(status(
            "product-history-summary-count",
            format!(
                "{}: {count}",
                l.text([
                    "Recorded entries in selection",
                    "Entrées enregistrées dans la sélection",
                    "\u{C120}\u{D0DD}\u{B41C} \u{AE30}\u{B85D} \u{C218}"
                ])
            ),
        ));
    }
    let mut last_date = None;
    match s.reader.archive_status() {
        Some(ArchiveStatus::Ready { rows: 0 }) => {
            list = list.child(status(
                "product-history-empty",
                if let Some(game) = selection {
                    format!(
                        "{} · {}",
                        super::watchlist_view::game_title(game),
                        l.text([
                            "No recorded entries for this game",
                            "Aucune entrée enregistrée pour ce jeu",
                            "\u{D574}\u{B2F9} \u{AC8C}\u{C784} \u{AE30}\u{B85D} \u{C5C6}\u{C74C}"
                        ])
                    )
                } else {
                    (l.text([
                        "No recorded matches",
                        "Aucune partie enregistrée",
                        "저장된 경기 없음",
                    ]))
                    .to_owned()
                },
            ));
        }
        Some(ArchiveStatus::Ready { rows }) => {
            for row in 0..rows {
                if let Some(value) = s.reader.archive_row(row) {
                    list = append_row(list, s, row, &value, true, width, &mut last_date);
                }
            }
        }
        Some(ArchiveStatus::Incomplete) => {
            if let Some(rows) = s.reader.history_activity_rows() {
                list = list.child(status(
                    "product-history-summary-only",
                    l.text([
                        "Detailed history incomplete. Open a recorded match to try its report.",
                        "Historique d\u{e9}taill\u{e9} incomplet. Ouvre une partie enregistr\u{e9}e pour consulter son rapport.",
                        "\u{c0c1}\u{c138} \u{ae30}\u{b85d}\u{c774} \u{bd88}\u{c644}\u{c804}\u{d569}\u{b2c8}\u{b2e4}. \u{ae30}\u{b85d}\u{b41c} \u{acbd}\u{ae30}\u{b97c} \u{c5f4}\u{c5b4} \u{bcf4}\u{ace0}\u{c11c}\u{b97c} \u{d655}\u{c778}\u{d558}\u{c138}\u{c694}.",
                    ]),
                ));
                for (row, value) in rows.iter().enumerate() {
                    list = append_row(list, s, row, value, true, width, &mut last_date);
                }
            } else {
                list = list.child(status(
                    "product-history-error",
                    l.text([
                        "History unavailable",
                        "Historique indisponible",
                        "기록을 사용할 수 없음",
                    ]),
                ));
            }
        }
        _ => {
            list = list.child(status("product-loading", loading));
            if let Some(rows) = s.reader.history_activity_rows() {
                for (row, value) in rows.iter().enumerate() {
                    // Permit no report action while hydration owns the
                    // mailbox; the exact summary is already visible.
                    list = append_row(list, s, row, value, false, width, &mut last_date);
                }
            }
        }
    }
    let mut controls = row().gap(8.);
    if !s.reader.loading()
        && let Some((page, pages)) = s.reader.paging()
        && pages > 1
    {
        if page > 0 {
            controls = controls.child(button(
                "product-history-back",
                l.text(["Previous page", "Page précédente", "이전 페이지"]),
                Intent::Previous,
            ));
        }
        controls = controls.child(body(format!("{}/{}", page + 1, pages)));
        if page + 1 < pages {
            controls = controls.child(button(
                "product-history-next",
                l.text(["Next page", "Page suivante", "다음 페이지"]),
                Intent::Next,
            ));
        }
    }
    if !s.reader.loading() && s.reader.paging().is_some_and(|(_, pages)| pages > 1) {
        root.child(list).child(controls)
    } else {
        root.child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_date_uses_local_calendar_and_is_bounded() {
        let t = rune::time::LocalTime::at_offset(1_765_000_000_000, 3600);
        assert_eq!(
            format_local_date(t),
            ("06/12/2025 06:46".into(), "UTC+01:00".into())
        );
        let t = rune::time::LocalTime::at_offset(0, -3600);
        assert_eq!(
            format_local_date(t),
            ("31/12/1969 23:00".into(), "UTC-01:00".into())
        );
        assert!(local_date(u64::MAX).is_none());
    }
}
