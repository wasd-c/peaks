//! VALORANT only exposes aggregate numbers in many live sessions. Keep that
//! source visible and never mix historical K/D/A with current round counters.
use super::*;

pub(super) fn identity(
    s: &ReadSurface,
    team: &Team,
    p: &Player,
    name: &str,
    ink: Color,
    width: f32,
    stale: bool,
) -> El {
    use crate::native_lucide::{Glyph, icon};
    let l = s.locale;
    let short = p.display.as_deref().unwrap_or(name);
    let short = if width < 476. {
        short.split_once('#').map_or(short, |(nick, _)| nick)
    } else {
        short
    };
    let name_link = profile::link(
        s,
        p,
        copy(short, 14., 650., t::primary())
            .min_w(0.)
            .truncate_fade()
            .help(name),
        stale,
    );
    let mut field = col().min_w(0.).gap(3.).grow(1.).child(name_link);
    let party = p.profile.as_ref().and_then(|v| v.party).filter(|id| {
        team.players.iter().any(|other| {
            other.number != p.number
                && !other.hidden
                && other.profile.as_ref().and_then(|v| v.party) == Some(*id)
        })
    });
    if party.is_some() || p.own {
        let mut line = row().center_y().gap(6.);
        if p.own {
            line = line.child(copy(l.text(["YOU", "TOI", "나"]), 10., 750., ink));
        }
        if let Some(id) = party {
            let label = match l {
                Locale::En => format!("Party {id}"),
                Locale::Fr => format!("Groupe {id}"),
                Locale::Ko => format!("파티 {id}"),
            };
            let color = match id % 3 {
                1 => Color::srgb(0xe9c575),
                2 => Color::srgb(0xb79cf5),
                _ => Color::srgb(0x87c9f8),
            };
            line = line.child(
                row()
                    .key(format!("live-party-{}", p.number))
                    .role("img")
                    .label(label.clone())
                    .help(label)
                    .gap(3.)
                    .center_y()
                    .child(icon(Glyph::UsersRound, 12., color))
                    .child(copy(id.to_string(), 11., 600., color)),
            );
        }
        field = field.child(line);
    }
    let mut group = row().min_w(0.).pl(4.).gap(4.).center_y().child(field);
    if width >= 322.
        && let Some(rank) = p.profile.as_ref().and_then(|v| v.ranks[0])
    {
        let label = super::super::watchlist_view::rank_label(l, &rank);
        group = group.child(
            crate::native_account_grid::artwork(s.portraits.rank(rank), 26., "")
                .role("img")
                .label(label.clone())
                .help(label)
                .shrink_by(0.),
        );
    }
    group
}

pub(super) fn controls(l: Locale, source: StatSource, generation: u64) -> Option<El> {
    if !source.history {
        return None;
    }
    if !source.current {
        return Some(
            subdued(l.text([
                "Averages from recent games",
                "Moyennes des parties récentes",
                "최근 경기 평균",
            ]))
            .key("live-recent-averages")
            .truncate(),
        );
    }
    let mut group = row()
        .key("live-stat-source")
        .role("group")
        .label(l.text(["Statistics source", "Source des statistiques", "통계 기준"]))
        .center_y()
        .gap(4.);
    for (recent, key, title) in [
        (
            false,
            "live-current-stats",
            l.text(["Match", "Partie", "현재 경기"]),
        ),
        (
            true,
            "live-recent-stats",
            l.text(["Recent games", "Parties récentes", "최근 경기"]),
        ),
    ] {
        let active = recent == source.recent;
        let ink = if active { t::body() } else { t::primary() };
        group = group.child(
            crate::native_ui::selected_action(key, title, active)
                .h(30.)
                .px(10.)
                .radius(8.)
                .checked(active)
                .fill(if active { t::accent() } else { t::muted() })
                .child(copy(title, 12., 600., ink))
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                    if active
                        || !guarded(s, generation, LiveFormat::Valorant, |board| {
                            let source = StatSource::for_board(board, &s.live_interaction);
                            source.current && source.history
                        })
                    {
                        return;
                    }
                    s.live_interaction.prefer_recent = recent;
                    tx.instant();
                    tx.focus_when_shown_in(super::super::ROOT, key, tx.focus_visible());
                }),
        );
    }
    Some(group)
}

pub(super) fn cells(l: Locale, player: &Player) -> Vec<String> {
    let profile = player.profile.as_ref();
    let mut stats = lobby::metrics(l, profile);
    let loading = profile.is_some_and(|p| p.loading);
    let mut values = vec![String::new()];
    for i in [0, 2, 3, 4] {
        let value = stats[i]
            .take()
            .map(|s| s.replace(" / ", "/"))
            .unwrap_or_else(|| if loading { "…".into() } else { "—".into() });
        values.push(value);
    }
    values
}

pub(super) fn breakdown(l: Locale, player: &Player) -> Option<El> {
    let profile = player.profile.as_ref()?;
    if player.hidden || !profile.history.valorant_present() {
        return None;
    }
    let mut data = lobby::metrics(l, Some(profile));
    let name = l.text(["Recent games", "Parties récentes", "최근 경기"]);
    let mut header = row()
        .w_full()
        .center_y()
        .gap(12.)
        .child(copy(name, 12., 650., t::primary()));
    if let Some(count) = profile.games {
        header = header.child(subdued(count.to_string()));
    }
    if let Some(level) = profile.level {
        let label = l.text(["Level", "Niveau", "레벨"]);
        header = header.child(subdued(format!("{label} {level}")));
    }
    if let Some(rank) = profile.ranks[1] {
        let label = l.text(["Peak", "Meilleur rang", "최고 랭크"]);
        let rank = super::super::watchlist_view::rank_label(l, &rank);
        header = header.child(subdued(format!("{label}  {rank}")).min_w(0.).truncate());
    }
    let mut section = col()
        .key(format!("live-recent-detail-{}", player.number))
        .role("region")
        .label(name)
        .w_full()
        .px(12.)
        .py(10.)
        .gap(6.)
        .fill(t::surface())
        .child(header);
    let mut line = row().w_full().gap(8.);
    let mut count = 0;
    for (i, key) in ["K/D/A", "K/D", "ACS", "ADR", "HS%"]
        .into_iter()
        .enumerate()
    {
        let Some(value) = data[i].take() else {
            continue;
        };
        let basis = if i == 0 { 2. } else { 1. };
        line = line.child(
            col()
                .w(0.)
                .grow(basis)
                .min_w(0.)
                .gap(2.)
                .child(subdued(key))
                .child(copy(value, 13., 620., t::primary()).truncate()),
        );
        count += 1;
    }
    if count > 0 {
        section = section.child(line);
    }
    Some(section)
}
