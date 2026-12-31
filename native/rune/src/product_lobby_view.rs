//! Lobby and selection use recent averages, never live round counters.
use super::*;
use crate::product_live_snapshot::Profile;

pub(super) fn mode(l: Locale, name: &str) -> &str {
    match name {
        "Competitive" | "competitive" => l.text(["Competitive", "Compétition", "경쟁전"]),
        "Unrated" | "unrated" => l.text(["Unrated", "Non classé", "일반전"]),
        "Custom" | "custom" => l.text(["Custom", "Personnalisée", "사용자 설정"]),
        "Deathmatch" | "deathmatch" => l.text(["Deathmatch", "Combat à mort", "데스매치"]),
        "Swiftplay" | "swiftplay" => l.text(["Swiftplay", "Vélocité", "신속플레이"]),
        "Spike Rush" | "spikerush" => l.text(["Spike Rush", "Spike Rush", "스파이크 돌격"]),
        "Premier" | "premier" => "Premier",
        "Ranked" => l.text(["Ranked", "Classé", "랭크"]),
        _ => name,
    }
}

pub(super) fn view(s: &ReadSurface, board: &Board) -> El {
    let l = s.locale;
    let width = rune::memo::layout_with("daily-lobby", |r| r[2]).unwrap_or(820.);
    let choosing = board.phase == "pregame";
    let phase = match board.phase {
        "pregame" if board.format == LiveFormat::Valorant => {
            l.text(["Agent select", "Sélection des agents", "요원 선택"])
        }
        "pregame" if board.format == LiveFormat::League => {
            l.text(["Champion select", "Sélection des champions", "챔피언 선택"])
        }
        "pregame" => l.text(["Getting ready", "Préparation", "준비 중"]),
        "matchmaking" => l.text(["In queue", "Recherche de partie", "게임 찾는 중"]),
        "readycheck" => l.text(["Match found", "Partie trouvée", "게임 찾음"]),
        _ => l.text(["Your lobby", "Ton salon", "내 로비"]),
    };
    let title = if choosing {
        board.map.unwrap_or(phase)
    } else {
        phase
    };
    let mut header = row()
        .w_full()
        .gap(12.)
        .center_y()
        .child(mark(board.format, 32.))
        .child(heading(title));
    if let Some(name) = &board.mode {
        header = header.child(
            row()
                .px(10.)
                .h(27.)
                .radius(7.)
                .center_y()
                .fill(t::muted())
                .child(copy(mode(l, name), 13., 550., t::primary()).truncate()),
        );
    }
    let mut info = row().gap(8.).center_y();
    if board.stale {
        info = info.child(copy(
            l.text([
                "Awaiting update",
                "En attente de mise à jour",
                "업데이트 대기 중",
            ]),
            13.,
            600.,
            Color::srgb(GOLD),
        ));
    } else if phase != title {
        info = info.child(copy(phase, 13., 600., Color::srgb(ALLY)));
    }
    if board.phase != "lobby"
        && let Some(time) = &board.elapsed
    {
        info = info.child(copy(time, 14., 600., t::primary()));
    }
    let count = board.teams.iter().map(|t| t.players.len()).sum::<usize>() as u32;
    let size = if choosing {
        count
    } else {
        board.party[0].unwrap_or(count)
    };
    if size > 0 {
        let amount = match board.party[1] {
            Some(max) if !choosing && max >= size => format!("{size}/{max}"),
            _ => size.to_string(),
        };
        info = info
            .child(super::super::settings_view::icon(
                super::super::settings_view::Glyph::Players,
                t::secondary(),
            ))
            .child(copy(amount, 14., 600., t::primary()));
    }
    info = info.child(privacy(s));
    let top = if width < 680. {
        col().w_full().gap(8.).child(header).child(info)
    } else {
        header.child(el().grow(1.)).child(info)
    };
    let mut page = col()
        .key("daily-lobby")
        .w_full()
        .px(if width < 650. { 12. } else { 24. })
        .py(16.)
        .gap(12.)
        .child(top)
        .child(rule());
    if board.phase == "readycheck" && !board.stale {
        page = page.child(copy(
            l.text([
                "Accept the match in your game client.",
                "Accepte la partie dans le client du jeu.",
                "게임 클라이언트에서 수락하세요.",
            ]),
            15.,
            600.,
            Color::srgb(ALLY),
        ));
    }
    if count == 0 {
        return page.child(
            col()
                .h(220.)
                .w_full()
                .center()
                .gap(12.)
                .child(player_glyph(false, t::secondary(), 36.))
                .child(subdued(l.text([
                    "Waiting for players",
                    "En attente des joueurs",
                    "플레이어 대기 중",
                ]))),
        );
    }
    let mut order = (0..board.teams.len()).collect::<Vec<_>>();
    order.sort_by_key(|i| team_side(board, *i) != Some(true));
    let columns = (((width - 182.) / 126.).floor() as usize).clamp(1, 5);
    for index in order {
        let team = &board.teams[index];
        let side = team_side(board, index);
        let title = if !choosing && board.teams.len() == 1 {
            l.text(["Your party", "Ton groupe", "내 파티"]).to_owned()
        } else {
            team_name(l, team, side, index)
        };
        let players = displayed_roster(team, index, &s.live_interaction);
        for group in players.chunks(columns) {
            let mut grid = col().w_full().clip_rounded(12.).fill(t::card());
            let (ink, wash) = team_colors(side);
            let mut head = row()
                .w_full()
                .center_y()
                .fill(wash)
                .h(126.)
                .child(copy(&title, 14., 650., ink).w(134.).px(12.).truncate());
            let reorderable = can_order(team, board.stale);
            for p in group {
                let mut identity = col()
                    .key(format!("product-live-player-{}", p.number))
                    .role("group")
                    .label(player_name(l, p))
                    .w(0.)
                    .grow(1.)
                    .min_w(0.)
                    .h(126.)
                    .center()
                    .gap(6.);
                if p.own && team.players.len() > 1 {
                    identity = identity.fill(Color::srgb(0x1c3832));
                }
                let mut controls = row().center_y().gap(6.);
                if p.own
                    && team.players.len() > 1
                    && (choosing || !p.profile.as_ref().is_some_and(|v| v.leader))
                {
                    controls = controls.child(copy(l.text(["You", "Toi", "나"]), 12., 700., ink));
                }
                if !choosing && p.profile.as_ref().is_some_and(|v| v.leader) {
                    controls = controls.child(copy(
                        l.text(["Leader", "Chef", "파티장"]),
                        12.,
                        600.,
                        Color::srgb(GOLD),
                    ));
                }
                if reorderable {
                    controls = controls.child(order_control(
                        l,
                        board.format,
                        index,
                        p,
                        &s.live_interaction,
                        true,
                        22.,
                    ));
                }
                let portrait = p.character.and_then(|id| s.portraits.get(id));
                let art = if portrait.is_some() {
                    crate::native_account_grid::artwork(portrait, 42., "").clip_rounded(10.)
                } else {
                    player_glyph(p.hidden, ink, 42.)
                        .fill(t::surface())
                        .radius(21.)
                };
                identity = identity.child(controls).child(art).child(profile::link(
                    s,
                    p,
                    copy(
                        p.display
                            .as_deref()
                            .map(str::to_owned)
                            .unwrap_or_else(|| player_name(l, p)),
                        15.,
                        700.,
                        t::primary(),
                    )
                    .min_w(0.)
                    .truncate(),
                    board.stale,
                ));
                let mut details = Vec::new();
                if choosing && let Some(id) = p.character {
                    details.push(l.text(id.entry().names).to_owned());
                }
                if let Some(profile) = &p.profile {
                    if let Some(level) = profile.level {
                        details.push(format!("{} {level}", l.text(["Lv.", "Niv.", "레벨"])));
                    }
                    if !board.stale
                        && board.phase != "readycheck"
                        && let Some(ready) = profile.ready
                    {
                        details.push(
                            if ready {
                                l.text(["Ready", "Prêt", "준비 완료"])
                            } else {
                                l.text(["Not ready", "Pas prêt", "준비 안 됨"])
                            }
                            .to_owned(),
                        );
                    }
                }
                if !details.is_empty() {
                    identity = identity
                        .child(copy(details.join("  /  "), 12., 500., t::secondary()).truncate());
                }
                head = head.child(drop_target(
                    identity,
                    index,
                    p.number,
                    reorderable && !p.hidden,
                ));
            }
            grid = grid.child(head);
            let line = |label: &str, h| {
                row().w_full().h(h).center_y().child(
                    copy(label, 13., 550., t::secondary())
                        .w(134.)
                        .px(12.)
                        .truncate(),
                )
            };
            let cell = |p: &Player, h| {
                row().w(0.).grow(1.).min_w(0.).h(h).center().gap(6.).fill(
                    if p.own && team.players.len() > 1 {
                        Color::srgb(0x142522)
                    } else {
                        t::card()
                    },
                )
            };
            for (slot, label) in [
                l.text(["Rank", "Rang", "랭크"]),
                l.text(["Peak", "Meilleur rang", "최고 랭크"]),
            ]
            .into_iter()
            .enumerate()
            {
                if !group
                    .iter()
                    .any(|p| p.profile.as_ref().is_some_and(|v| v.ranks[slot].is_some()))
                {
                    continue;
                }
                let mut ranks = line(label, 42.);
                for p in group {
                    let mut value = cell(p, 42.);
                    if let Some(rank) = p.profile.as_ref().and_then(|v| v.ranks[slot]) {
                        if let Some(img) = s.portraits.rank(rank) {
                            value = value.child(
                                crate::native_account_grid::artwork(Some(img), 28., "")
                                    .a11y_hidden(),
                            );
                        }
                        value = value.child(
                            copy(
                                super::super::watchlist_view::rank_label(l, &rank),
                                13.,
                                600.,
                                t::primary(),
                            )
                            .min_w(0.)
                            .truncate(),
                        );
                    } else {
                        value = value.child(subdued("—"));
                    }
                    ranks = ranks.child(value);
                }
                grid = grid.child(rule()).child(ranks);
            }
            let values = group
                .iter()
                .map(|p| metrics(l, p.profile.as_ref()))
                .collect::<Vec<_>>();
            let mut any = false;
            for (i, label) in [
                "K/D/A",
                "K/D",
                "ACS",
                "ADR",
                "HS%",
                "Score",
                l.text(["Damage", "Dégâts", "피해량"]),
                "CS",
                l.text(["Gold", "Or", "골드"]),
            ]
            .into_iter()
            .enumerate()
            {
                if !values.iter().any(|v| v[i].is_some()) {
                    continue;
                }
                any = true;
                let mut band = line(label, 34.);
                for (p, v) in group.iter().zip(&values) {
                    band = band.child(cell(p, 34.).child(
                        copy(v[i].as_deref().unwrap_or("—"), 14., 600., t::primary()).truncate(),
                    ));
                }
                grid = grid.child(rule()).child(band);
            }
            let mut foot = line(
                l.text(["Recent games", "Parties récentes", "최근 경기"]),
                42.,
            );
            for p in group {
                let value = match &p.profile {
                    _ if p.hidden => "—".into(),
                    Some(v) if v.loading => {
                        l.text(["Loading…", "Chargement…", "불러오는 중"]).into()
                    }
                    Some(v) if v.games.is_some() => display(v.games),
                    _ if any => "—".into(),
                    _ => l.text(["Unavailable", "Indisponibles", "정보 없음"]).into(),
                };
                foot = foot.child(cell(p, 42.).child(subdued(value)));
            }
            page = page.child(grid.child(rule()).child(foot));
        }
    }
    page
}

pub(super) fn metrics(l: Locale, profile: Option<&Profile>) -> [Option<String>; 9] {
    let mut values = Default::default();
    let Some(profile) = profile else {
        return values;
    };
    let avg = |x: Option<f64>| {
        let v = x? / f64::from(profile.games?);
        let v = ((v * 10.).round() / 10.).to_string();
        Some(if l == Locale::Fr {
            v.replace('.', ",")
        } else {
            v
        })
    };
    let kda = |kda: [Option<f64>; 3]| {
        let parts = kda.map(avg);
        parts
            .iter()
            .any(Option::is_some)
            .then(|| parts.map(|s| s.unwrap_or_else(|| "—".into())).join(" / "))
    };
    match &profile.history {
        Stats::Valorant(m) => {
            values[0] = kda([m.kills, m.deaths, m.assists]);
            for (i, metric) in [
                CombatMetric::KillDeath,
                CombatMetric::CombatPerRound,
                CombatMetric::DamagePerRound,
                CombatMetric::HeadshotPercent,
            ]
            .into_iter()
            .enumerate()
            {
                values[i + 1] = m.display(metric, l == Locale::Fr);
            }
            if !m.rounds.is_some_and(|r| r > 0.) {
                values[5] = avg(m.combat_score);
                values[6] = avg(m.damage);
            }
        }
        Stats::League {
            kda: counts,
            cs,
            gold,
            ..
        } => {
            values[0] = kda(*counts);
            values[7] = avg(cs.map(f64::from));
            values[8] = avg(gold.map(f64::from));
        }
        _ => {}
    }
    values
}
