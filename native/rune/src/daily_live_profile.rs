//! A live profile is a selection in the current roster, never a saved Riot ID.
//! Re-project it on each frame and only look up a player on explicit request.
use super::super::{Page, ROOT, watchlist_view};
use super::*;
use crate::{
    native_lucide::{Glyph, icon},
    native_ui::selected_action,
    product_reader::Intent,
};

const CLOSE: &str = "live-profile-close";

fn public_name(p: &Player) -> Option<&str> {
    let name = p.display.as_deref()?;
    (!p.hidden && name.contains('#')).then_some(name)
}

fn current<R>(
    s: &ReadSurface,
    number: u8,
    read: impl FnOnce(&Board, &Player, &str) -> R,
) -> Option<R> {
    if !s.transport_available
        || !s.reader.is_dev_read_only()
        || s.reader.page() != Page::Live
        || s.reader.aliases()
        || s.recap_open
        || s.share_open
    {
        return None;
    }
    s.reader.with_live(|state| {
        let board = match state {
            LiveState::Ready(b) | LiveState::Lobby(b) if !b.stale => b,
            _ => return None,
        };
        let player = board
            .teams
            .iter()
            .flat_map(|t| &t.players)
            .find(|p| p.number == number)?;
        Some(read(board, player, public_name(player)?))
    })?
}

pub(super) fn link(s: &ReadSurface, p: &Player, content: El, stale: bool) -> El {
    let Some(name) = public_name(p) else {
        return content;
    };
    if stale || !s.reader.is_dev_read_only() || s.reader.aliases() {
        return content;
    }
    let number = p.number;
    let generation = s.live_interaction.generation;
    let title = format!(
        "{} {name}",
        s.locale
            .text(["View profile", "Voir le profil de", "프로필 보기"])
    );
    row()
        .key(format!("live-player-profile-{number}"))
        .label(title.clone())
        .help(title)
        .role("button")
        .focusable(true)
        .press_on_return()
        .min_w(0.)
        .center_y()
        .radius(4.)
        .hover_fill(t::muted())
        .focus_ring(2., 2., t::accent())
        .child(content)
        .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
            if s.live_interaction.generation == generation
                && current(s, number, |_, _, _| ()).is_some()
            {
                s.live_interaction.profile = Some(number);
                tx.focus_when_shown_in(ROOT, CLOSE, tx.focus_visible());
            }
        })
}

pub(super) fn visible(s: &ReadSurface) -> bool {
    s.live_interaction
        .profile
        .is_some_and(|n| current(s, n, |_, _, _| ()).is_some())
}

fn close(s: &mut ReadSurface, tx: &mut Tx) {
    if let Some(number) = s.live_interaction.profile.take() {
        tx.focus_when_shown_in(
            ROOT,
            format!("live-player-profile-{number}"),
            tx.focus_visible(),
        );
    }
}

fn visit(s: &mut ReadSurface, tx: &mut Tx, number: u8, generation: u64) {
    if s.live_interaction.generation != generation
        || s.live_interaction.profile != Some(number)
        || s.reader.dev_busy()
        || s.reader.loading()
    {
        return;
    }
    let Some((own, name)) = current(s, number, |_, p, name| (p.own, name.to_owned())) else {
        return;
    };
    if own {
        let Some((index, card, true)) = s.reader.dev_account(None) else {
            return;
        };
        if !card
            .riot
            .as_ref()
            .is_some_and(|id| id.eq_ignore_ascii_case(&name))
        {
            return;
        }
        s.perform(tx, Intent::Back);
        if s.reader.page() == Page::Accounts {
            s.perform(tx, Intent::OpenAccount(index));
        }
    } else if s.reader.workspace_nav_available(Intent::OpenSearch) {
        s.perform(tx, Intent::Back);
        if s.reader.can_search() && s.reader.page() == Page::Accounts {
            s.perform(tx, Intent::OpenSearch);
            if s.reader.page() == Page::Search {
                s.search_editor = rune::TextEdit::new(&name);
                s.submit_search(tx);
            }
        }
    }
}

fn metrics(l: Locale, format: LiveFormat, title: &str, values: Vec<String>) -> Option<El> {
    let mut row = row().w_full().center_y().gap(10.);
    let mut count = 0;
    for (name, value) in metric_names(format, l).into_iter().zip(values) {
        if name.is_empty() || matches!(value.as_str(), "" | "-" | "—" | "…") {
            continue;
        }
        count += 1;
        row = row.child(
            col()
                .grow(if name == "K/D/A" { 1.6 } else { 1. })
                .min_w(0.)
                .gap(4.)
                .child(subdued(name))
                .child(copy(value, 16., 650., t::primary()).truncate_fade()),
        );
    }
    (count > 0).then(|| {
        col()
            .w_full()
            .gap(12.)
            .px(18.)
            .py(14.)
            .fill(t::card())
            .radius(12.)
            .child(copy(title, 13., 650., t::secondary()))
            .child(row)
    })
}

pub(in super::super) fn overlay(s: &ReadSurface) -> Option<El> {
    let number = s.live_interaction.profile?;
    let generation = s.live_interaction.generation;
    let l = s.locale;
    let own = s
        .reader
        .dev_account(None)
        .and_then(|(_, card, _)| card.riot);
    let search = s.reader.workspace_nav_available(Intent::OpenSearch);
    current(s, number, |board, p, name| {
        let close_name = l.text(["Close", "Fermer", "닫기"]);
        let mut header = row().w_full().center_y().gap(14.);
        if let Some(image) = p.character.and_then(|id| s.portraits.get(id)) {
            header = header.child(
                crate::native_account_grid::artwork(Some(image), 64., "")
                    .clip_rounded(14.)
                    .shrink_by(0.),
            );
        }
        let mut identity = col().min_w(0.).grow(1.).gap(5.).child(
            copy(name, 22., 710., t::primary())
                .truncate_fade()
                .help(name),
        );
        let mut context = row().center_y().gap(12.);
        if let Some(id) = p.character {
            context = context.child(subdued(l.text(id.entry().names)));
        }
        if let Some(level) = p.profile.as_ref().and_then(|v| v.level) {
            let label = l.text(["Level", "Niveau", "레벨"]);
            context = context.child(subdued(format!("{label} {level}")));
        }
        identity = identity.child(context);
        header = header.child(identity).child(
            action_chrome()
                .key(CLOSE)
                .label(close_name)
                .help(close_name)
                .size(32., 32.)
                .px(0.)
                .radius(10.)
                .fill(Color::TRANSPARENT)
                .child(icon(Glyph::X, 17., t::secondary()))
                .on_press(close),
        );
        let mut dialog = col()
            .key("live-profile")
            .role("dialog")
            .label(name)
            .w_full()
            .max_w(484.)
            .gap(14.)
            .px(22.)
            .py(22.)
            .radius(18.)
            .fill(t::surface())
            .border(1., t::edge())
            .modal_tx(false, close)
            .child(header);
        if let Some(profile) = &p.profile {
            let mut ranks = row().w_full().center_y().gap(12.);
            let mut have_ranks = false;
            for (slot, rank) in profile.ranks.iter().enumerate() {
                let Some(rank) = rank else {
                    continue;
                };
                have_ranks = true;
                let label = if slot == 0 {
                    l.text(["Rank", "Rang", "랭크"])
                } else {
                    l.text(["Peak", "Meilleur rang", "최고 랭크"])
                };
                let title = watchlist_view::rank_label(l, rank);
                ranks = ranks.child(
                    row()
                        .min_w(0.)
                        .grow(1.)
                        .center_y()
                        .gap(8.)
                        .child(
                            crate::native_account_grid::artwork(s.portraits.rank(*rank), 36., "")
                                .shrink_by(0.),
                        )
                        .child(
                            col().min_w(0.).gap(3.).child(subdued(label)).child(
                                copy(&title, 14., 650., t::primary())
                                    .truncate_fade()
                                    .help(title),
                            ),
                        ),
                );
            }
            if have_ranks {
                dialog = dialog.child(ranks);
            }
        }
        if let Some(line) = metrics(l, board.format, label(l), cells(&p.stats, board.format, l)) {
            dialog = dialog.child(line);
        }
        if board.format == LiveFormat::Valorant {
            let mut title = l
                .text(["Recent averages", "Moyennes récentes", "최근 평균"])
                .to_owned();
            if let Some(count) = p.profile.as_ref().and_then(|v| v.games) {
                title = match l {
                    Locale::En => format!("Averages over {count} games"),
                    Locale::Fr => format!("Moyennes sur {count} parties"),
                    Locale::Ko => format!("최근 {count}경기 평균"),
                };
            }
            if let Some(line) = metrics(l, board.format, &title, daily_stats::cells(l, p)) {
                dialog = dialog.child(line);
            }
        }
        let action = if p.own {
            own.as_ref()
                .is_some_and(|id| id.eq_ignore_ascii_case(name))
                .then(|| l.text(["Open my profile", "Ouvrir mon profil", "내 프로필 열기"]))
        } else {
            search.then(|| l.text(["Find this player", "Rechercher ce joueur", "플레이어 검색"]))
        };
        if let Some(title) = action {
            dialog = dialog.child(
                row().w_full().justify_end().child(
                    selected_action("live-profile-visit", title, true)
                        .h(36.)
                        .gap(8.)
                        .child(icon(
                            if p.own {
                                Glyph::UserRound
                            } else {
                                Glyph::Search
                            },
                            15.,
                            t::body(),
                        ))
                        .child(copy(title, 13., 620., t::body()))
                        .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                            visit(s, tx, number, generation)
                        }),
                ),
            );
        }
        col()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .px(18.)
            .py(12.)
            .fill(Color::srgba(0x00000080))
            .child(dialog)
    })
}
