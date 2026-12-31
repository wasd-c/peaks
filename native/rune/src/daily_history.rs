//! Daily history. Keep scroll and report positions stable as the archive grows.
use super::*;
use MatchField::Value;
use MatchGame::{League, Tft, Valorant};

fn caption(l: Locale, text: &str) -> String {
    match text.to_lowercase().as_str() {
        "competitive" => l.text(["Competitive", "Compétition", "경쟁전"]),
        "unrated" => l.text(["Unrated", "Non classé", "일반전"]),
        "swiftplay" => l.text(["Swiftplay", "Vélocité", "신속플레이"]),
        "deathmatch" => l.text(["Deathmatch", "Combat à mort", "데스매치"]),
        "team deathmatch" | "teamdeathmatch" => {
            l.text(["Team Deathmatch", "Combat à mort par équipe", "팀 데스매치"])
        }
        "ranked solo/duo" | "ranked solo" => {
            l.text(["Ranked Solo/Duo", "Classée solo/duo", "개인/2인 랭크"])
        }
        "ranked flex" => l.text(["Ranked Flex", "Classée flexible", "자유 랭크"]),
        "practice tool" => l.text(["Practice Tool", "Outil d’entraînement", "연습 모드"]),
        "the bandlewood" => l.text(["The Bandlewood", "Bois de Bandle", "밴들 숲"]),
        "rings of wrath" => l.text(["Rings of Wrath", "Cercles de la colère", "분노의 고리"]),
        "draft pick" => l.text(["Draft Pick", "Draft", "교차 선택"]),
        "custom blind pick" => l.text(["Custom Blind Pick", "Personnalisée", "사용자 설정"]),
        "ranked" => l.text(["Ranked", "Classée", "랭크"]),
        "normal" => l.text(["Normal", "Normale", "일반"]),
        "summoner's rift" => l.text(["Summoner's Rift", "Faille de l’invocateur", "소환사의 협곡"]),
        "howling abyss" => l.text(["Howling Abyss", "Abîme hurlant", "칼바람 나락"]),
        "double up" => l.text(["Double Up", "Double Up", "더블 업"]),
        "unknown map" | "map unavailable" | "match" => return String::new(),
        _ => return text.to_owned(),
    }
    .to_owned()
}

fn art(s: &ReadSurface, v: &ArchiveSummary, w: f32) -> El {
    let mut tile = row()
        .size(w, 64.)
        .shrink_by(0.)
        .clip_rounded(7.)
        .fill(t::muted())
        .a11y_hidden();
    if let Some(splash)=v.personal.character.and_then(crate::daily_art::Asset::splash).and_then(|id|s.portraits.board(id)) {
        let scale=w.max(110.);
        return tile.child(el().absolute((w-scale)*0.5,(64.-scale*0.59)*0.25)
            .size(scale,scale*0.59).pixels_fit(splash.pixels(),rune::SurfaceFit::Fill))
            .child(el().absolute(0.,0.).size(w,64.).gradient(t::body().alpha(0.),t::body().alpha(0.35)))
            .child(game_mark(v.game,t::primary(),15.).absolute(6.,43.));
    }
    if let Some(scene) = landscape(v).and_then(|id| s.portraits.landscape(id)) {
        tile = tile.pixels_fit(scene.pixels(), rune::SurfaceFit::Fill);
    }
    tile = tile.child(el().size(w, 64.).linear_gradient(
        std::f32::consts::FRAC_PI_2,
        [
            (0., t::body().alpha(0.68)),
            (0.52, t::body().alpha(0.06)),
            (1., t::body().alpha(0.45)),
        ],
    ));
    if let Some(pic) = v.personal.character.and_then(|id| s.portraits.get(id)) {
        let portrait = if v.game == Value(League) {
            // The portrait fills the right edge, leaving the map visible on the left.
            el().absolute(w - 64., 0.).size(64., 64.).clip_rounded(6.)
        } else {
            el().absolute((w - 68.).max(0.), 0.).size(68., 68.)
        };
        tile = tile.child(portrait.pixels_fit(pic.pixels(), rune::SurfaceFit::Fill));
    }
    if w >= 92. || v.personal.character.is_none() {
        tile = tile.child(game_mark(v.game, t::primary(), 17.).absolute(9., 38.));
    }
    tile
}

fn stat(w: f32, value: String, subtitle: &str, ink: Color) -> El {
    let mut cell = col()
        .w(w)
        .min_w(0.)
        .gap(5.)
        .center()
        .shrink_by(0.)
        .child(copy(value, 16., 670., false).color(ink).truncate_fade());
    if !subtitle.is_empty() {
        cell = cell.child(copy(subtitle, 11., 510., true).truncate_fade());
    }
    cell
}

fn rating(v: &ArchiveSummary, w: f32) -> El {
    let delta = field_text(&v.delta).unwrap_or("—");
    let color = match delta.chars().next() {
        Some('+') => result_info(Locale::Fr, Value(MatchResult::Win)).1,
        Some('-' | '−') => result_info(Locale::Fr, Value(MatchResult::Defeat)).1,
        _ => t::secondary(),
    };
    col()
        .w(w)
        .shrink_by(0.)
        .center()
        .child(copy(delta, 14., 680., false).color(color))
}

pub(super) fn match_row(
    s: &ReadSurface,
    index: usize,
    v: &ArchiveSummary,
    interactive: bool,
    width: f32,
    ink: Color,
    result: &str,
) -> El {
    let l = s.locale;
    let p = &v.personal;
    let narrow = width < 850.;
    let small = width < 710.;
    let gap = if small {
        4.
    } else {
        (width * 0.014).clamp(9., 24.)
    };
    let mut line = row()
        .w_full()
        .min_w(0.)
        .min_h(82.)
        .py(9.)
        .px(if small { 4. } else { 12. })
        .center_y()
        .gap(gap)
        .shrink_by(0.)
        .fill(t::surface())
        .role(if interactive { "button" } else { "group" })
        .key(if interactive {
            format!("product-report-{index}")
        } else {
            format!("product-history-preview-{index}")
        })
        .label(archive_line(l, v))
        .child(
            el().pin_frac(Some(0.), None, Some(0.), Some(0.))
                .h(1.)
                .fill(t::edge())
                .a11y_hidden(),
        );
    let mode = caption(l, field_text(&v.mode).unwrap_or(""));
    let map = caption(l, field_text(&v.map).unwrap_or(""));
    let rr = if narrow { 58. } else { 76. };
    let right = if narrow { 76. } else { 96. };
    let space = || el().grow(1.).min_w(0.).flex_basis(0.);
    if v.game == Value(Tft) {
        let place = p
            .placement
            .map(|n| format!("#{n}"))
            .unwrap_or_else(|| "—".into());
        let mut outcome = col()
            .w(if small { 54. } else { 85. })
            .gap(4.)
            .center()
            .shrink_by(0.)
            .child(copy(place, 24., 730., false).color(ink));
        if !mode.is_empty() {
            outcome = outcome.child(copy(mode, 11., 540., true).truncate_fade());
        }
        line = line.child(outcome);
        let board_width = (width - if narrow { 340. } else { 480. }).max(120.);
        if let Some(board) = p.board.as_ref().and_then(|b| {
            crate::daily_art::strip(
                l,
                b,
                |id| s.portraits.board(id),
                (board_width < 760.).then_some(board_width), &format!("history-{index}"),
            )
        }) {
            line = line.child(board.grow(1.).min_w(0.).flex_basis(0.));
        } else {
            line = line.child(game_mark(v.game, game_ink(v.game), 24.)).child(
                copy(
                    l.text([
                        "Board unavailable",
                        "Composition indisponible",
                        "조합 정보 없음",
                    ]),
                    12.,
                    500.,
                    true,
                )
                .truncate_fade()
                .grow(1.),
            );
        }
        if !narrow && let Some(n) = p.damage {
            line = line.child(stat(
                76.,
                n.to_string(),
                l.text(["Damage", "Dégâts", "피해량"]),
                t::primary(),
            ));
        }
        let elim = p
            .eliminations
            .map(|n| format!("{n} KO"))
            .unwrap_or_default();
        if let Some(n) = p.level {
            line = line.child(stat(
                66.,
                format!("{} {n}", l.text(["Lvl", "Niv.", "레벨"])),
                &elim,
                t::primary(),
            ));
        }
        line = line.child(rating(v, rr));
    } else {
        let tile = if small {
            64.
        } else if narrow {
            104.
        } else {
            (width * 0.154).clamp(132., 236.)
        };
        line = line.child(art(s, v, tile));
        let mut identity = col()
            .min_w(0.)
            .grow(1.)
            .flex_basis(if narrow { 104. } else { 165. })
            .gap(3.);
        if let Some(id) = p.character {
            identity =
                identity.child(copy(l.text(id.entry().names), 16., 680., false).truncate_fade());
        }
        if !map.is_empty() {
            identity = identity.child(copy(&map, 12., 550., false).truncate_fade());
        }
        if !mode.is_empty() && map != mode {
            identity = identity.child(copy(mode, 11., 470., true).truncate_fade());
        }
        line = line.child(identity);
        let score = score(&v.score);
        let mut outcome = col()
            .w(if narrow { 74. } else { 104. })
            .shrink_by(0.)
            .gap(4.)
            .center();
        if let Some(ref label) = score
            && v.game == Value(Valorant)
        {
            outcome = outcome.child(
                copy(
                    label.replace('-', " – "),
                    if narrow { 16. } else { 20. },
                    710.,
                    false,
                )
                .truncate_fade(),
            );
        }
        let verdict = if result.is_empty() && score.is_none() {
            "—"
        } else {
            result
        };
        if !verdict.is_empty() {
            outcome = outcome.child(
                copy(
                    verdict,
                    if score.is_some() && v.game == Value(Valorant) {
                        12.
                    } else {
                        15.
                    },
                    650.,
                    false,
                )
                .color(ink)
                .truncate_fade(),
            );
        }
        line = line.child(outcome).child(space());
        let mut sub = String::new();
        let metric_w = if small {
            58.
        } else if narrow {
            82.
        } else {
            106.
        };
        if v.game == Value(Valorant) {
            let label = if small {
                "Perf."
            } else {
                l.text(["Performance", "Performance", "퍼포먼스"])
            };
            let mut perf = stat(
                metric_w,
                p.performance
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into()),
                label,
                t::primary(),
            );
            if let Some(n) = p.performance {
                let w = metric_w.min(72.) - 10.;
                perf = perf.help(format!("{label}   {n} / 500")).child(
                    row()
                        .size(w, 3.)
                        .clip_rounded(2.)
                        .fill(t::edge())
                        .child(el().size(w * n as f32 / 500., 3.).fill(game_ink(v.game))),
                );
            }
            line = line.child(perf);
            if let Some((head, n)) = p.shots
                && n > 0.
            {
                sub = format!("{:.0} % HS", 100. * head / n);
            }
        } else if v.game == Value(League) && (p.damage.is_some() || p.minions.is_some()) {
            let dmg = p
                .damage
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".into());
            line = line.child(stat(
                metric_w,
                dmg,
                l.text(["Damage", "Dégâts", "피해량"]),
                t::primary(),
            ));
            if let Some(cs) = p.minions {
                sub = match v.duration_seconds {
                    Value(n) if n > 0 => format!("{:.1} CS/min", cs * 60. / n as f64),
                    _ => format!("{cs} CS"),
                };
            }
            if width > 1000.
                && let Some(n) = p.vision
            {
                line = line.child(stat(
                    64.,
                    n.to_string(),
                    l.text(["Vision", "Vision", "시야"]),
                    t::primary(),
                ));
            }
        }
        let kda = p
            .kda
            .map(|[k, d, a]| format!("{k}/{d}/{a}"))
            .or_else(|| if v.game==Value(League) {score.clone()} else {None})
            .unwrap_or_else(|| "—".into());
        line = line
            .child(rating(v, rr))
            .child(stat(if narrow { 82. } else { 102. }, kda, &sub, t::primary()).help("K/D/A"));
    }
    let mut when = col().w(right).shrink_by(0.).items_end().gap(3.);
    if let Value(ms) = v.played_at_ms
        && let Some((date, zone)) = local_date(ms)
        && let Some((day, time)) = date.split_once(' ')
    {
        when = when
            .child(copy(time, 13., 630., false).label(format!("{date} {zone}")))
            .child(copy(day, 10.5, 480., true));
    }
    if let Value(secs) = v.duration_seconds {
        when = when.child(
            copy(format!("{}:{:02}", secs / 60, secs % 60), 11., 500., true).help(l.text([
                "Duration",
                "Durée",
                "게임 시간",
            ])),
        );
    }
    line = line.child(when);
    if interactive {
        line = line
            .hover_fill(t::muted())
            .focusable(true)
            .press_on_return()
            .child(copy("›", 17., 500., true).a11y_hidden())
            .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                s.perform(tx, Intent::OpenReport(index))
            });
    }
    line
}

pub(super) fn view(s: &ReadSurface, loading: &'static str, width: f32) -> El {
    let l = s.locale;
    let count = s.reader.history_selection_count().unwrap_or(0);
    let game = s.reader.history_filter().and_then(selected_game);
    let mut list = col()
        .key("product-history")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .role("region")
        .label(l.text(["Match history", "Historique des parties", "경기 기록"]))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    if s.reader.history_selection_count().is_some() {
        list = list.child(super::stats::overview(s, game, count, width));
    }
    let state = s.reader.archive_status();
    let (rows, busy) = match state {
        Some(ArchiveStatus::Ready { rows }) => (rows, false),
        Some(ArchiveStatus::Loading { .. }) => (s.reader.loaded_history_prefix(), true),
        Some(ArchiveStatus::Incomplete) => {
            let Some(rows) = s.reader.history_activity_rows() else {
                return list.child(status(
                    "product-history-error",
                    l.text([
                        "History unavailable",
                        "Historique indisponible",
                        "기록을 사용할 수 없음",
                    ]),
                ));
            };
            list = list.child(status(
                "product-history-summary-only",
                l.text([
                    "Some details are unavailable",
                    "Certains détails sont indisponibles",
                    "일부 정보가 없습니다",
                ]),
            ));
            for (i, v) in rows.iter().enumerate() {
                list = list.child(super::match_row(s, i, v, true, width));
            }
            (rows.len(), false)
        }
        None => (0, true),
    };
    if rows > 0 && !matches!(state, Some(ArchiveStatus::Incomplete)) {
        let items = col()
            .key("daily-results")
            .growth(rune::GrowthSpec::default())
            .w_full()
            .shrink_by(0.)
            .virtual_rows(
                rows,
                if game == Some(Tft) { 104. } else { 82. },
                |_: &ReadSurface, i| format!("product-report-{i}").into(),
                move |s: &ReadSurface, i| {
                    s.reader
                        .archive_row(i)
                        .map(|v| super::match_row(s, i, &v, true, width))
                        .unwrap_or_else(el)
                },
            );
        list = list.child(items);
    }
    if busy {
        return list.child(status("product-loading", loading));
    }
    if rows == 0 {
        return list.child(status(
            "product-history-empty",
            l.text([
                "No recorded matches",
                "Aucune partie enregistrée",
                "저장된 경기 없음",
            ]),
        ));
    }
    if rows < count && !s.reader.loading() {
        list = list.on_scroll_tail_gap_if(440., |s: &mut ReadSurface, far| {
            if far || s.reader.loading() || !s.reader.act(Intent::Next) {
                return false;
            }
            s.dispatch_if_bound();
            true
        });
    }
    list
}
