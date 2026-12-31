//! Archived detail read surface. Only projected DTOs enter these views;
//! team and player positions are display-only and cannot drive a command.
use super::{Locale, archive_line, report_art::ReportArt, score};
use crate::{
    native_match_view::{self as shared, CardTone, CombatMetric, CombatMetrics, kda, stat},
    native_ui::{body, panel, subdued},
    product_bridge::{
        AnonymousPlayer, AnonymousTeam, ArchiveSummary, Kda, MatchDetail, MatchField, MatchGame,
        PlayerStats, RoundEvent, TeamScore, TftBoardSummary, ValorantRound, ValorantStats,
    },
};
use rune::{Color, El, SurfaceFit, col, el, row};

fn value<T: Copy>(field: MatchField<T>) -> Option<T> {
    match field {
        MatchField::Value(v) => Some(v),
        _ => None,
    }
}
pub(super) fn triple(k: &Kda) -> [Option<f64>; 3] {
    [value(k.kills), value(k.deaths), value(k.assists)]
}
fn outcome(l: Locale, result: bool) -> &'static str {
    if result {
        l.text(["Won", "Victoire", "승리"])
    } else {
        l.text(["Lost", "Défaite", "패배"])
    }
}
fn number<T: Copy + ToString>(root: El, label: &'static str, field: MatchField<T>) -> El {
    if let Some(n) = value(field) {
        root.child(stat(label, n.to_string()))
    } else {
        root
    }
}

fn board(l: Locale, info: &TftBoardSummary, player: u8) -> El {
    let title = l.text(["Final board", "Plateau final", "최종 보드"]);
    let mut root = panel()
        .radius(12.)
        .px(12.)
        .py(10.)
        .fill(Color::srgb(0x1b1725))
        .role("group")
        .label(title)
        .gap(8.)
        .child(shared::report_copy(title, 13., 630., false));
    // The projected board contains counts and star levels, not character IDs.
    // Present the same compact tile/trait structure without attributing art or
    // names from the preview fixture to the wrong real player's composition.
    let mut meta = row().gap(12.).center_y();
    if let Some(set) = value(info.set_number) {
        meta = meta.child(shared::report_copy(
            format!("{} {set}", l.text(["Set", "Set", "세트"])),
            11.,
            450.,
            true,
        ));
    }
    if let Some(count) = value(info.augment_count) {
        meta = meta.child(shared::report_copy(
            format!("{} {count}", l.text(["Augments", "Optimisations", "증강"])),
            11.,
            450.,
            true,
        ));
    }
    if let MatchField::Value(units) = &info.units {
        meta = meta.child(shared::report_copy(
            format!("{} {}", units.len(), l.text(["Units", "Unités", "유닛"])),
            11.,
            450.,
            true,
        ));
        root = root.child(meta);
        for (page, chunk) in units.chunks(8).enumerate() {
            let mut strip = row().w_full().gap(4.);
            for (local, unit) in chunk.iter().enumerate() {
                let idx = page * 8 + local;
                let unit_label = format!("{} {}", l.text(["Unit", "Unité", "유닛"]), idx + 1);
                let tone = match unit.stars {
                    3.. => 0xe9c575,
                    2 => 0xd7d8e6,
                    _ => 0xa6a6b0,
                };
                let color = Color::srgb(tone);
                let stars = "★".repeat(usize::from(unit.stars));
                let mut tile = col()
                    .grow(1.)
                    .flex_basis(0.)
                    .min_w(0.)
                    .gap(3.)
                    .key(format!("product-report-board-unit-{player}-{idx}"))
                    .role("group")
                    .label(unit_label.clone())
                    .child(shared::report_copy(stars, 11., 700., false).color(color))
                    .child(
                        row()
                            .w_full()
                            .min_w(0.)
                            .h(38.)
                            .center()
                            .radius(6.)
                            .border(1., color.alpha(0.55))
                            .fill(color.alpha(0.1))
                            .child(shared::report_copy(unit_label, 10., 600., false).truncate()),
                    );
                if let Some(count) = value(unit.item_count) {
                    tile = tile.child(
                        shared::report_copy(
                            format!("{} {count}", l.text(["Items", "Objets", "아이템"])),
                            9.5,
                            460.,
                            true,
                        )
                        .truncate(),
                    );
                }
                strip = strip.child(tile);
            }
            root = root.child(strip);
        }
    } else {
        root = root.child(meta);
    }
    if let MatchField::Value(traits) = &info.traits {
        let title = l.text(["Traits", "Traits", "특성"]);
        root = root.child(shared::report_copy(
            format!("{title} · {}", traits.len()),
            11.,
            500.,
            true,
        ));
        for (page, chunk) in traits.chunks(4).enumerate() {
            let mut strip = row().w_full().gap(6.);
            for (i, tr) in chunk.iter().enumerate() {
                let tone = Color::srgb(match tr.tier {
                    3.. => 0xe9c575,
                    2 => 0xc7c9dd,
                    _ => 0xbe9a7c,
                });
                strip = strip.child(
                    col()
                        .grow(1.)
                        .flex_basis(0.)
                        .min_w(0.)
                        .radius(6.)
                        .px(6.)
                        .py(4.)
                        .border(1., tone.alpha(0.3))
                        .fill(tone.alpha(0.08))
                        .gap(3.)
                        .child(shared::report_copy(
                            format!(
                                "{} {}",
                                l.text(["Trait", "Trait", "특성"]),
                                page * 4 + i + 1
                            ),
                            10.,
                            600.,
                            false,
                        ))
                        .child(
                            shared::report_copy(
                                format!(
                                    "{} · {} {}",
                                    tr.units,
                                    l.text(["tier", "palier", "단계"]),
                                    tr.tier
                                ),
                                10.,
                                450.,
                                false,
                            )
                            .color(tone),
                        ),
                );
            }
            root = root.child(strip);
        }
    }
    root
}

fn result_row_tone(p: &AnonymousPlayer, tone: CardTone) -> Color {
    Color::srgb(if p.is_self {
        0x172b3c
    } else {
        match tone {
            CardTone::Ally => 0x172922,
            CardTone::Opponent => 0x291b24,
            _ => 0x191d24,
        }
    })
}

fn league_card(l: Locale, p: &AnonymousPlayer, tone: CardTone,_art:&ReportArt) -> El {
    let title = player_title(l, p);
    let mut root = col()
        .w_full()
        .radius(6.)
        .px(12.)
        .py(9.)
        .gap(8.)
        .fill(result_row_tone(p, tone))
        .key(format!("product-report-player-{}", p.slot))
        .role("group")
        .label(title.clone())
        .child(
            row().w_full().gap(8.).center_y().child(
                shared::report_copy(title, 13., 650., false)
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            ),
        );
    if !p.hidden
        && let MatchField::Value(PlayerStats::League(v)) = &p.stats
    {
        let mut line = row().w_full().gap(12.);
        #[cfg(feature="dev-vault")]
        if let Some(id)=p.character{
            let name=l.text(id.entry().names);
            line=line.child(row().w(124.).gap(8.).center_y().child(crate::native_account_grid::artwork(_art.champion(id),36.,"?"))
                .child(shared::report_copy(name,13.,650.,false).truncate_fade()));
        }
        if let Some(text) = kda(triple(&v.kda), "/") {
            line = line.child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(shared::report_copy("K/D/A", 10., 460., true))
                    .child(
                        shared::report_copy(text.clone(), 17., 730., false)
                            .label(format!("K/D/A {text}")),
                    ),
            );
        }
        // Explicit typed measurements only; report rows don't know champion
        // names, inventory, rank or lane and shouldn't show fixture values.
        for (label, field) in [
            (l.text(["Level", "Niveau", "레벨"]), v.level),
            ("CS", v.minions),
            (l.text(["Vision", "Vision", "시야"]), v.vision),
            (l.text(["Gold", "Or", "골드"]), v.gold),
            (l.text(["Damage", "Dégâts", "피해"]), v.damage),
        ] {
            if let Some(n) = value(field) {
                line = line.child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(3.)
                        .child(shared::report_copy(label, 10., 460., true).truncate())
                        .child(shared::report_copy(n.to_string(), 13., 650., false).truncate()),
                );
            }
        }
        root = root.child(line);
    }
    root
}

fn tft_card(l: Locale, p: &AnonymousPlayer, tone: CardTone,_art:&ReportArt) -> El {
    let title = if p.is_self && !p.hidden {l.text(["You","Vous","나"]).to_owned()}else{player_title(l,p)};
    let mut root = col()
        .key(format!("product-report-player-{}", p.slot))
        .role("group")
        .label(title.clone())
        .w_full()
        .radius(12.)
        .border(1., Color::srgb(0x342d40))
        .fill(Color::srgb(0x161320))
        .px(12.)
        .py(10.)
        .gap(8.);
    let mut heading = row().w_full().gap(10.).center_y();
    if !p.hidden
        && let MatchField::Value(PlayerStats::Tft(v)) = &p.stats
    {
        if let Some(place) = value(v.placement) {
            let color = Color::srgb(if place == 1 {
                0xe9c575
            } else if place <= 4 {
                0x9bd5b2
            } else {
                0xf2788c
            });
            heading = heading.child(
                row()
                    .size(46., 40.)
                    .radius(5.)
                    .border(1., color.alpha(0.4))
                    .fill(color.alpha(0.08))
                    .center()
                    .child(
                        shared::report_copy(format!("#{place}"), 21., 740., false)
                            .color(color)
                            .label(format!(
                                "{} {place}",
                                l.text(["Placement", "Place", "순위"])
                            )),
                    ),
            );
        }
    }
    heading = heading.child(
        shared::report_copy(title, 13., 630., false)
            .grow(1.)
            .min_w(0.)
            .truncate(),
    );
    if !p.hidden
        && let MatchField::Value(PlayerStats::Tft(v)) = &p.stats
    {
        for (label, field) in [
            (l.text(["Level", "Niveau", "레벨"]), v.level),
            (l.text(["Damage", "Dégâts", "피해"]), v.damage),
            (l.text(["Gold", "Or", "골드"]), v.gold),
            (
                l.text(["Eliminations", "Éliminations", "처치"]),
                v.eliminations,
            ),
        ] {
            if let Some(n) = value(field) {
                heading = heading.child(
                    col()
                        .gap(3.)
                        .min_w(0.)
                        .child(shared::report_copy(label, 10., 450., true).truncate())
                        .child(shared::report_copy(n.to_string(), 13., 640., false)),
                );
            }
        }
    }
    root = root.child(heading);
    if !p.hidden
        && let MatchField::Value(b) = &p.tft_board
    {
        #[cfg(feature="dev-vault")]
        if let Some(strip)=crate::daily_art::strip(l,b,|id|_art.board(id),None,&format!("report-{}",p.slot)){return root.child(strip);}
        root = root.child(board(l, b, p.slot));
    }
    let _ = tone; // Group coloration is in the measured placement, not teammate rank.
    root
}

fn player(l: Locale, p: &AnonymousPlayer) -> El {
    let who = if p.hidden {
        l.text(["Hidden player", "Joueur masqué", "숨겨진 플레이어"])
    } else if p.is_self {
        l.text(["You", "Vous", "나"])
    } else {
        l.text(["Player", "Joueur", "플레이어"])
    };
    let title = format!("{who} {}", p.slot);
    #[cfg(feature="dev-vault")]
    let title=p.display.clone().unwrap_or(title);
    let mut root = col()
        .key(format!("product-report-player-{}", p.slot))
        .role("group")
        .label(title.clone())
        .gap(4.)
        .child(body(title));
    if p.hidden {
        return root;
    }
    match &p.stats {
        MatchField::Value(PlayerStats::Valorant(v)) => {
            let metrics = valorant_metrics(v);
            if let Some(text) = metrics.kda("/") {
                root = root.child(body(format!("K/D/A {text}")));
            }
            for (metric, label) in CombatMetric::COLUMNS
                .into_iter()
                .chain([(CombatMetric::HeadshotPercent, "HS%")])
            {
                if cfg!(feature="daily") && matches!(metric,CombatMetric::CombatPerRound){
                    if let Some(n)=v.performance_score{root=root.child(stat("Performance",format!("{n}/500")));}
                    continue;
                }
                if let Some(text) = metrics.display(metric, matches!(l, Locale::Fr)) {
                    root = root.child(stat(label, text));
                }
            }
        }
        MatchField::Value(PlayerStats::League(v)) => {
            if let Some(text) = kda(triple(&v.kda), "/") {
                root = root.child(body(format!("K/D/A {text}")));
            }
            for (label, field) in [
                (l.text(["Damage", "Dégâts", "피해량"]), v.damage),
                (l.text(["Gold", "Or", "골드"]), v.gold),
                ("CS", v.minions),
                (l.text(["Vision", "Vision", "시야 점수"]), v.vision),
                (l.text(["Level", "Niveau", "레벨"]), v.level),
            ] {
                root = number(root, label, field);
            }
        }
        MatchField::Value(PlayerStats::Tft(v)) => {
            root = number(root, l.text(["Placement", "Place", "순위"]), v.placement);
            for (label, field) in [
                (l.text(["Damage", "Dégâts", "피해량"]), v.damage),
                (l.text(["Gold", "Or", "골드"]), v.gold),
                (
                    l.text(["Eliminations", "Éliminations", "처치"]),
                    v.eliminations,
                ),
                (l.text(["Level", "Niveau", "레벨"]), v.level),
            ] {
                root = number(root, label, field);
            }
        }
        _ => {}
    }
    if let MatchField::Value(b) = &p.tft_board {
        root = root.child(board(l, b, p.slot));
    }
    root
}

pub(super) fn valorant_metrics(v: &ValorantStats) -> CombatMetrics {
    let [kills, deaths, assists] = triple(&v.kda);
    CombatMetrics {
        kills,
        deaths,
        assists,
        combat_score: value(v.combat_score),
        damage: value(v.damage),
        rounds: value(v.rounds_played),
        headshots: value(v.headshots),
        bodyshots: value(v.bodyshots),
        legshots: value(v.legshots),
    }
}

fn player_title(l: Locale, p: &AnonymousPlayer) -> String {
    #[cfg(feature="dev-vault")]
    if let Some(name)=&p.display{return name.clone();}
    let who = if p.hidden {
        l.text(["Hidden player", "Joueur masqué", "숨긴 플레이어"])
    } else if p.is_self {
        l.text(["You", "Vous", "나"])
    } else {
        l.text(["Player", "Joueur", "플레이어"])
    };
    format!("{who} {}", p.slot)
}

fn rank(l: Locale, label: &'static str, tier: Option<u8>, art: &ReportArt) -> El {
    const EN: [&str; 9] = [
        "Iron",
        "Bronze",
        "Silver",
        "Gold",
        "Platinum",
        "Diamond",
        "Ascendant",
        "Immortal",
        "Radiant",
    ];
    const FR: [&str; 9] = [
        "Fer",
        "Bronze",
        "Argent",
        "Or",
        "Platine",
        "Diamant",
        "Ascendant",
        "Immortel",
        "Radiant",
    ];
    const KO: [&str; 9] = [
        "철",
        "브론즈",
        "실버",
        "골드",
        "플래티넘",
        "다이아몬드",
        "초월자",
        "불멸",
        "레디언트",
    ];
    let (label_value, color) = match tier {
        Some(0..=2) => (
            l.text(["Unranked", "Non classé", "미배치"]).to_string(),
            0xaaaeb4,
        ),
        Some(t @ 3..=27) => {
            let n = usize::from((t - 3) / 3);
            let name = l.text([EN[n], FR[n], KO[n]]);
            let label = if t == 27 {
                name.to_string()
            } else {
                format!("{name} {}", 1 + (t - 3) % 3)
            };
            (
                label,
                [
                    0x9ca1a6, 0xc3a17b, 0xc5cbd6, 0xf5c858, 0x83dbc8, 0x7bb2f4, 0x65ce98, 0xe89caf,
                    0xffe6a1,
                ][n],
            )
        }
        _ => ("-".to_owned(), 0xaaaeb4),
    };
    let badge = tier.and_then(|t| art.rank(t));
    row()
        .grow(1.)
        .min_w(0.)
        .gap(3.)
        .center_y()
        .child(
            crate::native_account_grid::artwork(badge, 18., "-")
                .a11y_hidden()
                .shrink_by(0.),
        )
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(2.)
                .child(
                    shared::report_copy(label_value, 10.3, 660., false)
                        .color(Color::srgb(color))
                        .truncate(),
                )
                .child(shared::report_copy(label, 9.3, 440., true).truncate()),
        )
}

fn valorant_card(l: Locale, p: &AnonymousPlayer, team: CardTone, art: &ReportArt) -> El {
    let name = player_title(l, p);
    let mut content = shared::player_body().child(shared::player_identity(
        format!("product-report-identity-{}", p.slot),
        &name,
    ));
    let presentation = p.valorant.as_ref().filter(|_| !p.hidden);
    if let Some(info) = presentation {
        let detail = match (info.agent, info.level) {
            (Some(agent), Some(level)) => format!(
                "{} · {} {level}",
                agent.name(),
                l.text(["Level", "Niveau", "레벨"])
            ),
            (Some(agent), None) => agent.name().to_owned(),
            (None, Some(level)) => format!("{} {level}", l.text(["Level", "Niveau", "레벨"])),
            (None, None) => "-".to_owned(),
        };
        // Same reserved area as Electron for public agent/rank annotations;
        // never guess a level, season, or generate performance tags.
        content = content
            .child(
                shared::report_copy(detail, 9.8, 460., true)
                    .w_full()
                    .truncate(),
            )
            .child(
                row()
                    .w_full()
                    .h(30.)
                    .gap(6.)
                    .center_y()
                    .child(rank(
                        l,
                        l.text(["Current", "Actuel", "현재"]),
                        info.current_tier.or(value(p.rank_tier)),
                        art,
                    ))
                    .child(rank(
                        l,
                        l.text(["Peak", "Pic", "최고"]),
                        info.peak_tier,
                        art,
                    )),
            )
            .child(el().w_full().h(4.).a11y_hidden());
    }
    // A display slot is not an account handle. Nothing in this card opens
    // a profile, and hidden rows never gain stats or artwork.
    if !p.hidden
        && let MatchField::Value(PlayerStats::Valorant(v)) = &p.stats
    {
        let metrics = valorant_metrics(v);
        let kda = metrics.kda("/");
        let overall = presentation
            .and_then(|v| v.recent_stats.as_ref())
            .map(valorant_metrics);
        let mut stats = shared::valorant_stats(
            kda.as_deref().unwrap_or("—"),
            l.text(["Overall", "Global", "전체"]),
            l.text(["Match", "Partie", "경기"]),
            kda.as_ref().map(|text| format!("K/D/A {text}")),
        )
        .label(if overall.is_some() {
            l.text([
                "Match and recent statistics.",
                "Statistiques de la partie et parties récentes.",
                "경기 및 최근 통계.",
            ])
        } else {
            l.text([
                "Match statistics. Overall unavailable.",
                "Statistiques de la partie. Global indisponible.",
                "경기 통계. 전체 통계 없음.",
            ])
        });
        for (metric, label) in CombatMetric::COLUMNS
            .into_iter()
            .chain([(CombatMetric::HeadshotPercent, "HS%")])
        {
            if cfg!(feature="daily") && matches!(metric,CombatMetric::CombatPerRound){
                let score=v.performance_score.map(|n|format!("{n}/500")).unwrap_or_else(||"—".to_owned());
                stats=stats.child(shared::metric_row("Performance","—",&score,false));
                continue;
            }
            let data = metrics.display(metric, matches!(l, Locale::Fr));
            let global = overall
                .as_ref()
                .and_then(|v| v.display(metric, matches!(l, Locale::Fr)));
            stats = stats.child(shared::metric_row(
                label,
                global.as_deref().unwrap_or("—"),
                data.as_deref().unwrap_or("—"),
                false,
            ));
        }
        content = content.child(stats);
    }
    let mut tile = shared::player_card(
        format!("product-report-player-{}", p.slot),
        name,
        if p.is_self { CardTone::Own } else { team },
    );
    if let Some(image) = presentation
        .and_then(|v| v.agent)
        .and_then(|id| art.get(id))
    {
        tile = tile
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .pixels_fit(image.pixels(), SurfaceFit::Fill)
                    .a11y_hidden(),
            )
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .gradient(Color::srgba(0x090b0d1a), Color::srgba(0x0b0c0de9))
                    .a11y_hidden(),
            );
    }
    tile.child(content)
}

fn team_score(score: TeamScore) -> String {
    match score {
        TeamScore::Count(s) => s.to_string(),
        TeamScore::Pair(a, b) => format!("{a} - {b}"),
    }
}

fn valorant_teams(l: Locale, teams: &[AnonymousTeam], art: &ReportArt) -> El {
    let own = teams.iter().position(|team| {
        matches!(&team.players, MatchField::Value(roster)
        if roster.iter().any(|p| p.is_self && !p.hidden))
    });
    let mut board = shared::report_board("product-valorant-scoreboard");
    for (position, team) in teams.iter().enumerate() {
        let name = format!("{} {}", l.text(["Team", "Équipe", "팀"]), team.slot);
        let players = match &team.players {
            MatchField::Value(players) => Some(players.as_slice()),
            _ => None,
        };
        let label = players
            .map(|r| format!("{name} • {}", r.len()))
            .unwrap_or_else(|| name.clone());
        let mut metadata =
            players.map(|r| format!("{} {}", r.len(), l.text(["players", "joueurs", "플레이어"])));
        if let Some(won) = value(team.won) {
            let verdict = outcome(l, won);
            if let Some(meta) = &mut metadata {
                meta.push_str(" · ");
                meta.push_str(verdict);
            } else {
                metadata = Some(verdict.to_owned());
            }
        }
        let tone = match own {
            Some(index) if index == position => CardTone::Ally,
            Some(_) if teams.len() == 2 => CardTone::Opponent,
            _ => CardTone::Neutral,
        };
        let rows = players
            .unwrap_or_default()
            .chunks(shared::VALORANT_TEAM_COLUMNS)
            .enumerate()
            .map(|(page, roster)| {
                roster.iter().fold(
                    shared::team_roster(format!("product-report-roster-{}-{page}", team.slot)),
                    |row, p| row.child(valorant_card(l, p, tone, art)),
                )
            });
        board = board.child(shared::team_section(
            format!("product-report-team-{}", team.slot),
            label,
            match tone {
                CardTone::Ally => l.text(["Your team", "Ton équipe", "아군"]).to_owned(),
                CardTone::Opponent => l.text(["Opponents", "Adversaires", "상대"]).to_owned(),
                _ => name,
            },
            metadata,
            value(team.score).map(team_score),
            rows,
        ));
    }
    board
}

pub(super) fn timeline(l: Locale, rounds: &[ValorantRound]) -> El {
    let mut view = col()
        .key("product-report-rounds")
        .role("region")
        .label(l.text(["Round timeline", "Chronologie des manches", "라운드 기록"]))
        .gap(6.);
    // The projected source is bounded. Group each round into one readable
    // label; no raw events or IDs cross this boundary.
    for (index, round) in rounds.iter().enumerate() {
        let result = value(round.won).map(|r| outcome(l, r)).unwrap_or_else(|| {
            l.text(["Result unavailable", "Résultat indisponible", "결과 없음"])
        });
        let mut label = format!(
            "{} {} · {result}",
            l.text(["Round", "Manche", "라운드"]),
            index + 1
        );
        for event in &round.events {
            label.push_str(" · ");
            label.push_str(match event {
                RoundEvent::Kill => l.text(["Kill", "Élimination", "처치"]),
                RoundEvent::Headshot => l.text(["Headshot", "Tir à la tête", "헤드샷"]),
                RoundEvent::Plant => l.text(["Plant", "Pose du spike", "스파이크 설치"]),
                RoundEvent::Defuse => l.text(["Defuse", "Désamorçage", "스파이크 해체"]),
            });
        }
        view = view.child(subdued(label).key(format!("product-report-round-{}", index + 1)));
    }
    view
}

fn report_header(l: Locale, detail: &MatchDetail) -> El {
    let summary = ArchiveSummary::from(detail);
    // Keep the existing accessible summary as one stable group while giving
    // map, result, score and duration the same hierarchy as Electron.
    let mut group = row()
        .key("product-report-summary")
        .role("group")
        .label(archive_line(l, &summary))
        .w_full()
        .gap(10.)
        .center_y();
    let mut left = col().grow(1.).min_w(0.).gap(5.);
    let title = match &summary.map {
        MatchField::Value(map) if !map.is_empty() => map.as_str(),
        _ => match summary.game {
            MatchField::Value(MatchGame::Valorant) => "VALORANT",
            MatchField::Value(MatchGame::League) => "League of Legends",
            MatchField::Value(MatchGame::Tft) => "Teamfight Tactics",
            _ => l.text(["Recorded match", "Partie enregistrée", "저장된 경기"]),
        },
    };
    left = left.child(shared::report_copy(title, 16., 720., false).wrap());
    let mut metadata = row().w_full().gap(7.).center_y();
    if let Some(game) = match summary.game {
        MatchField::Value(MatchGame::League) if title != "League of Legends" => {
            Some("League of Legends")
        }
        MatchField::Value(MatchGame::Tft) if title != "Teamfight Tactics" => {
            Some("Teamfight Tactics")
        }
        _ => None,
    } {
        metadata = metadata.child(shared::report_copy(game, 11., 450., true).truncate());
    }
    if let MatchField::Value(mode) = &summary.mode {
        metadata = metadata.child(shared::report_copy(mode, 11., 500., true).truncate());
    }
    let result = match summary.result {
        MatchField::Value(crate::product_bridge::MatchResult::Win) => {
            Some((outcome(l, true), 0x1d3b2b))
        }
        MatchField::Value(crate::product_bridge::MatchResult::Defeat) => {
            Some((outcome(l, false), 0x422429))
        }
        MatchField::Value(crate::product_bridge::MatchResult::Draw) => {
            Some((l.text(["Draw", "Égalité", "무승부"]), 0x32333c))
        }
        MatchField::Value(crate::product_bridge::MatchResult::TopFour) => Some(("Top 4", 0x1d3b2b)),
        MatchField::Value(crate::product_bridge::MatchResult::TopTwo) => Some(("Top 2", 0x423921)),
        MatchField::Value(crate::product_bridge::MatchResult::Placement) => {
            Some((l.text(["Placement", "Classement", "순위"]), 0x32333c))
        }
        _ => None,
    };
    if let Some((result, tone)) = result {
        metadata = metadata.child(
            row()
                .h(22.)
                .px(8.)
                .radius(6.)
                .fill(Color::srgb(tone))
                .center()
                .child(shared::report_copy(result, 11., 560., false)),
        );
    }
    left = left.child(metadata);
    group = group.child(left);
    let mut right = col().gap(5.);
    let primary=score(&summary.score);
    #[cfg(feature="dev-vault")]
    let primary=super::history_view::primary_score(&summary).or(primary);
    if let Some(result) = primary {
        right = right.child(shared::report_copy(result, 20., 740., false));
    }
    let mut duration = Vec::new();
    if let MatchField::Value(secs) = summary.duration_seconds {
        duration.push(format!("{}:{:02}", secs / 60, secs % 60));
    }
    if let MatchField::Value(delta) = &summary.delta {
        if !delta.is_empty() {
            duration.push(delta.clone());
        }
    }
    if !duration.is_empty() {
        right = right.child(shared::report_copy(duration.join("   "), 10., 450., true));
    }
    group.child(right)
}

pub(super) fn detail(
    l: Locale,
    detail: &MatchDetail,
    art: &ReportArt,
    timeline_control: impl FnOnce() -> El,
    expanded: bool,
) -> El {
    let mut view = panel()
        .key("product-report-detail")
        .fill(match detail.game {
            MatchField::Value(MatchGame::League) => Color::srgb(0x101d25),
            MatchField::Value(MatchGame::Tft) => Color::srgb(0x191522),
            _ => crate::theme::body(),
        })
        .px(16.)
        .py(16.)
        .gap(12.)
        .child(
            if matches!(
                detail.game,
                MatchField::Value(MatchGame::Valorant | MatchGame::League | MatchGame::Tft)
            ) {
                report_header(l, detail)
            } else {
                body(archive_line(l, &ArchiveSummary::from(detail)))
                    .key("product-report-summary")
                    .wrap()
            },
        );
    if let MatchField::Value(teams) = &detail.details.teams {
        if detail.game == MatchField::Value(MatchGame::Valorant)
            && detail.free_for_all != MatchField::Value(true)
        {
            view = view.child(valorant_teams(l, teams, art));
        } else {
            for team in teams {
                let mut label = format!("{} {}", l.text(["Team", "Équipe", "팀"]), team.slot);
                if let MatchField::Value(players) = &team.players {
                    label.push_str(&format!(" ({})", players.len()));
                }
                let mut section = col()
                    .key(format!("product-report-team-{}", team.slot))
                    .role("group")
                    .label(label.clone())
                    .gap(8.);
                let solo_tft=detail.game==MatchField::Value(MatchGame::Tft) && detail.duos!=MatchField::Value(true);
                if !solo_tft {section=section.child(subdued(label));}
                if !solo_tft && let Some(s) = value(team.score) {
                    section =
                        section.child(stat(l.text(["Score", "Score", "점수"]), team_score(s)));
                }
                if !solo_tft && let Some(won) = value(team.won) {
                    section = section.child(subdued(outcome(l, won)));
                }
                if let MatchField::Value(players) = &team.players {
                    let is_own = players.iter().any(|p| p.is_self && !p.hidden);
                    let tone=if is_own { CardTone::Ally } else if teams.len()==2 && teams.iter().any(|t|
                        matches!(&t.players,MatchField::Value(roster) if roster.iter().any(|p|p.is_self && !p.hidden))) {
                        CardTone::Opponent
                    } else { CardTone::Neutral };
                    for p in players {
                        section = section.child(match detail.game {
                            MatchField::Value(MatchGame::League) => league_card(l, p, tone,art),
                            MatchField::Value(MatchGame::Tft) => tft_card(l, p, tone,art),
                            _ => player(l, p),
                        });
                    }
                }
                view = view.child(section);
            }
        }
    }
    if detail.game!=MatchField::Value(MatchGame::Valorant){return view;}
    match &detail.details.timeline {
        MatchField::Value(rounds) => {
            view = view.child(body(format!(
                "{}: {}",
                l.text(["Rounds", "Manches", "라운드"]),
                rounds.len()
            )));
            if !rounds.is_empty() {
                view = view.child(timeline_control());
                if expanded {
                    view = view.child(timeline(l, rounds));
                }
            }
            view
        }
        _ => view.child(subdued(l.text([
            "Timeline unavailable",
            "Chronologie indisponible",
            "타임라인 없음",
        ]))),
    }
}
