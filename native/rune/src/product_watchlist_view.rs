//! Receipt-scoped product watchlist layout. Art and copy come only from the
//! permitted saved summary and bundled catalogue; no transport or mutation.
use super::{BACK, Locale, ROOT, ReadSurface, status};
use crate::{
    native_account_grid::artwork,
    native_rank_art::RankArt,
    native_watchlist as ui,
    native_lucide::{Glyph, icon},
    product_bridge::MatchGame,
    product_reader::{Intent, Page},
    product_watchlist::{FollowedPlayer, Rank, TIERS},
    theme as t,
};
use rune::{
    Color, El, Image, ImageCache, ScrollSpec, Tx, col, el, row, text, text_input,
    tok::TextStyle,
};
use std::sync::Arc;

pub(super) const ENTRY: &str = "product-open-watchlist";
pub(super) const HEADING: &str = "product-watchlist-heading";
pub(super) const DETAIL_HEADING: &str = "product-followed-heading";
const FILTER: &str = "product-watch-filter";

fn language(l: Locale) -> usize {
    match l {
        Locale::En => 0,
        Locale::Fr => 1,
        Locale::Ko => 2,
    }
}
pub(super) fn label(l: Locale) -> &'static str {
    ui::TITLES[language(l)]
}
pub(super) fn player_key(index: usize) -> String {
    format!("product-followed-{index}")
}

fn copy(s: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(s.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}
fn heading(key: &'static str, text: impl Into<String>) -> El {
    copy(text, 22., 600., t::primary())
        .font(TextStyle::new(22., 600.).tracking(-0.65))
        .key(key)
        .role("heading")
        .level(1)
        .focusable(true)
        .tab_index(-1)
        .truncate_fade()
}
fn back_button(l: Locale) -> El {
    row()
        .key(BACK)
        .role("button")
        .label(l.text(["Back", "Retour", "뒤로"]))
        .size(32., 32.)
        .radius(8.)
        .center()
        .hover_fill(t::muted())
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .child(icon(Glyph::ArrowLeft, 16., t::secondary()))
        .on_press(|s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, Intent::Back))
}
fn divider() -> El {
    el().w_full().h(1.).fill(t::edge())
}
fn unavailable(l: Locale) -> El {
    status(
        "product-watchlist-unavailable",
        l.text([
            "Saved watchlist unavailable.",
            "Liste de suivi indisponible.",
            "저장된 관찰 목록을 불러올 수 없습니다.",
        ]),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArtKey {
    Rank(RankArt),
    Game(MatchGame),
}
impl ArtKey {
    fn bytes(self) -> Option<&'static [u8]> {
        match self {
            Self::Rank(a) => Some(a.bytes()),
            Self::Game(MatchGame::Valorant) => Some(include_bytes!(
                "../../../src/renderer/assets/account-icons/valorant.png"
            )),
            Self::Game(MatchGame::League) => {
                Some(include_bytes!("../assets/game-marks/league.png"))
            }
            Self::Game(MatchGame::Tft) => Some(include_bytes!("../assets/game-marks/tft.png")),
            Self::Game(MatchGame::Other) => None,
        }
    }
    fn side(self) -> f32 {
        match self {
            Self::Rank(_) => 46.,
            Self::Game(_) => 20.,
        }
    }
}
enum Decode {
    Loading(Image),
    Ready(Image),
    Unavailable,
}

/// A finite catalogue of local game marks and validated rank badges, held only
/// by the watchlist/detail surface. No player-specific images or remote fetch.
#[derive(Default)]
pub(super) struct WatchlistArt {
    slots: Vec<(ArtKey, Decode)>,
    cache: Option<ImageCache>,
}
impl WatchlistArt {
    pub(super) fn clear(&mut self) -> bool {
        let changed = !self.slots.is_empty();
        self.slots.clear();
        self.cache = None;
        changed
    }
    fn image(&self, key: ArtKey) -> Option<&Image> {
        self.slots.iter().find_map(|(id, state)| match state {
            Decode::Ready(image) if *id == key => Some(image),
            _ => None,
        })
    }
    fn reconcile(&mut self, wanted: &[ArtKey], now: f64, tx: &mut Tx) -> bool {
        if wanted.is_empty() {
            return self.clear();
        }
        let mut changed = false;
        // Only release the handles whose demand has gone away. Changing a
        // text filter must not launch another decode for a rank still shown.
        self.slots.retain(|(key, _)| {
            let keep = wanted.contains(key);
            changed |= !keep;
            keep
        });
        let cache = self
            .cache
            .get_or_insert_with(|| ImageCache::new(Arc::new(|| {})));
        for &key in wanted {
            if !self.slots.iter().any(|(id, _)| *id == key) {
                let state = key.bytes().map_or(Decode::Unavailable, |bytes| {
                    Decode::Loading(cache.load_scaled(bytes, key.side(), 1.))
                });
                self.slots.push((key, state));
            }
        }
        let mut pending = false;
        for (_, state) in &mut self.slots {
            match state {
                Decode::Loading(image) if image.is_ready() => {
                    *state = if image.size().is_some() {
                        changed = true;
                        Decode::Ready(image.clone())
                    } else {
                        Decode::Unavailable
                    };
                }
                Decode::Loading(_) => pending = true,
                _ => {}
            }
        }
        if pending {
            tx.wake_at(now + 0.025);
        }
        changed
    }
    #[cfg(test)]
    pub(super) fn counts(&self) -> (usize, usize) {
        (
            self.slots.len(),
            self.slots
                .iter()
                .filter(|(_, s)| matches!(s, Decode::Ready(_)))
                .count(),
        )
    }
}
fn append_art(ids: &mut Vec<ArtKey>, rank: Option<Rank>, game: MatchGame) {
    for key in [
        Some(ArtKey::Game(game)),
        rank.and_then(RankArt::for_rank).map(ArtKey::Rank),
    ]
    .into_iter()
    .flatten()
    {
        if !ids.contains(&key) {
            ids.push(key);
        }
    }
}
fn visible(row: &FollowedPlayer, filter: &str) -> bool {
    filter.is_empty() || row.label.to_lowercase().contains(filter)
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Neighbours {
    index: usize,
    count: usize,
    previous: Option<usize>,
    next: Option<usize>,
}
fn neighbours(rows: &[FollowedPlayer], current: usize, filter: &str) -> Option<Neighbours> {
    let ids: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| visible(r, filter))
        .map(|(index, _)| index)
        .collect();
    let position = ids.iter().position(|&i| i == current)?;
    Some(Neighbours {
        index: position + 1,
        count: ids.len(),
        previous: position.checked_sub(1).map(|p| ids[p]),
        next: ids.get(position + 1).copied(),
    })
}
fn saved_rank(player: &FollowedPlayer, game: MatchGame) -> Option<Rank> {
    player
        .ranks
        .iter()
        .find(|r| r.game == game)
        .copied()
        .or_else(|| player.primary_rank.filter(|rank| rank.game == game))
}
pub(super) fn update_art(s: &mut ReadSurface, now: f64, tx: &mut Tx) -> bool {
    let ids = match s.reader.page() {
        Page::Watchlist => {
            let filter = s.watch_filter.text.trim().to_lowercase();
            s.reader
                .with_watchlist(|rows| {
                    let mut ids = Vec::new();
                    for player in rows
                        .unwrap_or_default()
                        .iter()
                        .filter(|r| visible(r, &filter))
                    {
                        if player.ranks.is_empty() {
                            // Both legacy labels are parsed, game-scoped ranks.
                            // Never guess a badge for an ambiguous tier or queue.
                            for rank in [player.primary_rank, player.peak_rank]
                                .into_iter()
                                .flatten()
                            {
                                append_art(&mut ids, Some(rank), rank.game);
                            }
                        } else {
                            for &rank in &player.ranks {
                                append_art(&mut ids, Some(rank), rank.game);
                            }
                        }
                    }
                    ids
                })
                .unwrap_or_default()
        }
        #[cfg(feature="dev-vault")]
        Page::Search if s.reader.is_dev_read_only() => s.reader.with_search_results(|_,rows,selected|{
            let mut ids=Vec::new();
            if let Some(player)=selected.and_then(|i|rows.get(i)).map(|hit|&hit.0) {
                for &game in &player.games {append_art(&mut ids,saved_rank(player,game),game);}
                if let Some(peak)=player.peak_rank {append_art(&mut ids,Some(peak),peak.game);}
            }
            ids
        }).unwrap_or_default(),
        Page::FollowedPlayer => s
            .reader
            .with_watchlist(|rows| {
                let mut ids = Vec::new();
                if let Some(player) = s.reader.followed_index().and_then(|n| rows?.get(n)) {
                    for &game in &player.games {
                        append_art(&mut ids, saved_rank(player, game), game);
                    }
                    if let Some(peak) = player.peak_rank {
                        append_art(&mut ids, Some(peak), peak.game);
                    }
                }
                ids
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    s.watchlist_art.reconcile(&ids, now, tx)
}

fn clear_filter(s: &mut ReadSurface, tx: &mut Tx) {
    s.watch_filter = rune::TextEdit::new("");
    tx.focus_when_shown_in(ROOT, FILTER, tx.focus_visible());
}
fn filter_bar(s: &ReadSurface, width: f32) -> El {
    let l = s.locale;
    let hint = ui::LABELS[language(l)][0];
    let input = text_input(&s.watch_filter, TextStyle::new(12., 400.))
        .key(FILTER)
        .label(l.text([
            "Filter watched players",
            "Filtrer les joueurs suivis",
            "관찰 중인 플레이어 필터",
        ]))
        .placeholder(hint, t::secondary())
        .color(t::primary())
        .grow(1.)
        .min_w(0.)
        .h(32.)
        .px(2.)
        .py(7.)
        .max_len(72)
        .no_focus_ring()
        .on_edit(|s: &mut ReadSurface| &mut s.watch_filter);
    let mut bar = row()
        .w(width.min(240.))
        .h(34.)
        .gap(4.)
        .radius(12.)
        .fill(t::card())
        .border(1., Color::srgb(0x39393b))
        .focus_within_ring(1., 0., t::accent())
        .focus_within_ring_except("product-watch-clear")
        .px(10.)
        .center_y()
        .child(icon(Glyph::Search, 14., t::secondary()))
        .child(input);
    if !s.watch_filter.text.is_empty() {
        bar = bar.child(
            row()
                .key("product-watch-clear")
                .role("button")
                .label(ui::CLEAR[language(l)])
                .size(20., 20.)
                .center()
                .focusable(true)
                .radius(5.)
                .focus_border(t::accent())
                .hover_fill(t::muted())
                .press_on_return()
                .child(icon(Glyph::X,15.,t::secondary()))
                .on_press(clear_filter),
        );
    }
    bar
}

fn empty_state(l: Locale, empty: bool) -> El {
    let key = if empty {
        "product-watchlist-empty"
    } else {
        "product-watchlist-no-match"
    };
    let message = if empty {
        l.text([
            "No followed players yet.",
            "Aucun joueur suivi pour le moment.",
            "아직 관찰 중인 플레이어가 없습니다.",
        ])
    } else {
        l.text([
            "No players found",
            "Aucun joueur trouvé",
            "플레이어를 찾을 수 없습니다",
        ])
    };
    let mut state = col()
        .w_full()
        .py(36.)
        .gap(16.)
        .center()
        .child(icon(if empty { Glyph::Star } else { Glyph::Search }, 40., t::secondary()))
        .child(
            copy(message, 13., 400., t::secondary())
                .key(key)
                .role("status")
                .wrap(),
        );
    if !empty {
        let clear = l.text(["Clear search", "Effacer la recherche", "검색 지우기"]);
        state = state.child(
            crate::native_ui::action("product-watch-clear-empty", clear)
                .child(copy(clear, 13., 500., t::primary()))
                .on_press(clear_filter),
        );
    }
    state
}

fn screen(s: &ReadSurface, width: f32, total: Option<usize>, contents: El) -> El {
    let l = s.locale;
    let count = total.filter(|n| *n > 0);
    let compact = width < 650.;
    let experimental = l.text(["Experimental", "Expérimental", "실험적"]);
    let mut title = row()
        .center_y()
        .gap(12.)
        .min_w(0.)
        .child(heading(HEADING, label(l)));
    if let Some(n) = count {
        title = title.child(
            row()
                .h(20.)
                .min_w(20.)
                .px(5.)
                .radius(10.)
                .fill(t::muted())
                .center()
                .child(copy(n.to_string(), 11., 500., t::secondary())),
        );
    }
    let gold = Color::srgb(0xe4af3c);
    title = title.child(
        row()
            .h(22.)
            .radius(7.)
            .px(8.)
            .gap(5.)
            .center_y()
            .fill(Color::srgb(0x302512))
            .child(icon(Glyph::FlaskConical, 12., gold))
            .child(copy(experimental, 11., 500., gold)),
    );
    let padding = if width < 540. { 16. } else { 24. };
    let toolbar = row().gap(8.).center_y().child(back_button(l));
    let toolbar = if count.is_some() {
        toolbar.child(filter_bar(s, (width - padding * 2. - 40.).max(0.)))
    } else {
        toolbar
    };
    let header = if compact {
        col()
            .w_full()
            .gap(8.)
            .px(padding)
            .py(10.)
            .child(title)
            .child(toolbar)
    } else {
        row()
            .w_full()
            .h(64.)
            .px(padding)
            .center_y()
            .child(title)
            .child(el().grow(1.))
            .child(toolbar)
    };
    col()
        .key("product-watchlist")
        .role("region")
        .label(label(l))
        .grow(1.)
        .min_w(0.)
        .min_h(0.)
        .radius(16.)
        .border(1., t::edge())
        .fill(t::surface())
        .child(header)
        .child(divider())
        .child(
            col()
                .grow(1.)
                .min_h(0.)
                .px(padding + 1.)
                .py(24.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(contents),
        )
}

pub(super) fn list(s: &ReadSurface, width: f32) -> El {
    let l = s.locale;
    s.reader
        .with_watchlist(|rows| {
            let Some(rows) = rows else {
                return screen(s, width, None, unavailable(l));
            };
            if rows.is_empty() {
                return screen(s, width, Some(0), empty_state(l, true));
            }
            let filter = s.watch_filter.text.trim().to_lowercase();
            let mut found = false;
            let mut list = col()
                .w_full()
                .key("product-watchlist-rows")
                .role("list")
                .label(label(l))
                .radius(16.)
                .border(1., t::edge())
                .px(6.)
                .py(6.);
            for (index, player) in rows.iter().enumerate().filter(|(_, r)| visible(r, &filter)) {
                found = true;
                list = list.child(
                    row()
                        .role("listitem")
                        .w_full()
                        .child(saved_row(s, index, player, width)),
                );
            }
            screen(
                s,
                width,
                Some(rows.len()),
                if found { list } else { empty_state(l, false) },
            )
        })
        .unwrap_or_else(|| screen(s, width, None, unavailable(l)))
}
fn rank_name(l: Locale, rank: &Rank) -> String {
    let mut name = l.text(TIERS[rank.tier]).to_owned();
    if let Some(div) = rank.division {
        name.push_str(&format!(" {div}"));
    }
    if let Some(board) = rank.leaderboard {
        name.push_str(&format!(" #{board}"));
    }
    name
}
fn game_abbr(g: MatchGame) -> &'static str {
    match g {
        MatchGame::Valorant => "V",
        MatchGame::League => "LoL",
        MatchGame::Tft => "TFT",
        MatchGame::Other => "–",
    }
}
fn rank_block(l: Locale, art: &WatchlistArt, rank: &Rank) -> El {
    illustrated_rank(l, art, rank, None)
}

/// The same canonical badge and game mark render both saved legacy ranks and
/// the structured current-rank rail. A missing division never selects guessed art.
fn illustrated_rank(l: Locale, art: &WatchlistArt, rank: &Rank, title: Option<&str>) -> El {
    let badge = RankArt::for_rank(*rank).and_then(|id| art.image(ArtKey::Rank(id)));
    let mut caption = row().gap(5.).center_y().min_w(0.).child(
        artwork(
            art.image(ArtKey::Game(rank.game)),
            14.,
            game_abbr(rank.game),
        )
        .a11y_hidden(),
    );
    if let Some(title) = title {
        caption = caption.child(copy(title, 10., 500., t::secondary()).truncate_fade());
    }
    let mut labels = col()
        .gap(3.)
        .min_w(0.)
        .child(caption)
        .child(copy(rank_name(l, rank), 13., 650., t::primary()).truncate_fade());
    if let Some(rating) = rank.rating {
        labels = labels.child(copy(
            format!(
                "{rating} {}",
                if rank.game == MatchGame::Valorant {
                    "RR"
                } else {
                    "LP"
                }
            ),
            11.,
            400.,
            t::secondary(),
        ));
    }
    let accessible = format!(
        "{}{} · {}",
        title.map(|s| format!("{s}, ")).unwrap_or_default(),
        game_title(rank.game),
        rank_label(l, rank)
    );
    row()
        .min_w(0.)
        .min_h(52.)
        .center_y()
        .gap(8.)
        .role("group")
        .label(accessible)
        .child(artwork(badge, 46., "-").a11y_hidden())
        .child(labels)
}
fn rank_missing(l: Locale) -> &'static str {
    l.text(["Rank unavailable", "Rang indisponible", "등급 정보 없음"])
}
fn rank_legacy(l: Locale, art: &WatchlistArt, title: &'static str, rank: Option<&Rank>) -> El {
    let Some(rank) = rank else {
        return row()
            .min_w(0.)
            .min_h(52.)
            .center_y()
            .gap(8.)
            .role("group")
            .label(format!("{title}, {}", rank_missing(l)))
            .child(
                el().size(46., 46.)
                    .center()
                    .child(copy("-", 13., 400., t::secondary()))
                    .a11y_hidden(),
            )
            .child(
                col()
                    .min_w(0.)
                    .gap(4.)
                    .child(copy(title, 10., 500., t::secondary()))
                    .child(copy(rank_missing(l), 12., 500., t::secondary()).truncate_fade()),
            );
    };
    illustrated_rank(l, art, rank, Some(title))
}
fn rank_titles(l: Locale) -> (&'static str, &'static str) {
    (
        l.text(["CURRENT", "ACTUEL", "현재"]),
        l.text(["PEAK", "MEILLEUR", "최고"]),
    )
}
fn avatar(label: &str, size: f32) -> El {
    let initials = label
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .collect::<String>();
    row()
        .size(size, size)
        .center()
        .radius(size / 2.)
        .fill(Color::srgb(0x4c4c4e))
        .child(copy(initials, 17., 400., t::primary()))
        .a11y_hidden()
}
fn saved_row(s: &ReadSurface, index: usize, player: &FollowedPlayer, width: f32) -> El {
    let l = s.locale;
    let (current, peak) = rank_titles(l);
    let region = player.region.as_deref().unwrap_or("-");
    let mut summary = col()
        .grow(1.)
        .min_w(0.)
        .gap(5.)
        .child(copy(player.label.as_str(), 14., 600., t::primary()).truncate_fade())
        .child(copy(region, 11., 440., t::secondary()));
    if player.ranks.is_empty() {
        let current = rank_legacy(l, &s.watchlist_art, current, player.primary_rank.as_ref());
        let peak = rank_legacy(l, &s.watchlist_art, peak, player.peak_rank.as_ref());
        let metadata = if width < 600. {
            col().min_w(0.).gap(8.).child(current).child(peak)
        } else {
            row()
                .min_w(0.)
                .center_y()
                .gap(24.)
                .child(current)
                .child(peak)
        };
        summary = summary.child(metadata.pt(8.));
    } else {
        // Wrap only typed game ranks. Their count and order remain those
        // of the saved receipt; no secondary queue or peak is fabricated.
        let per_line = if width < 700. {
            1
        } else if width < 930. {
            2
        } else {
            3
        };
        let mut rail = col().gap(8.).min_w(0.).pt(8.);
        for chunk in player.ranks.chunks(per_line) {
            let mut line = row().w_full().gap(24.).min_w(0.);
            for rank in chunk {
                line = line.child(rank_block(l, &s.watchlist_art, rank));
            }
            rail = rail.child(line);
        }
        summary = summary.child(rail);
    }
    let label = format!(
        "{}, {region}, {} {}, {} {}, {}",
        player.label,
        current,
        player
            .primary_rank
            .as_ref()
            .map(|r| rank_label(l, r))
            .unwrap_or_else(|| rank_missing(l).into()),
        peak,
        player
            .peak_rank
            .as_ref()
            .map(|r| rank_label(l, r))
            .unwrap_or_else(|| rank_missing(l).into()),
        l.text(["Saved player", "Joueur suivi", "저장한 플레이어"])
    );
    let line = row()
        .w_full()
        .min_w(0.)
        .min_h(132.)
        .px(12.)
        .py(12.)
        .gap(12.)
        .items_start()
        .child(avatar(&player.label, 48.))
        .child(summary);
    let open =
        move |s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, Intent::OpenFollowedPlayer(index));
    let main = ui::player_button(player_key(index), label, line)
        .grow(1.)
        .on_press(open);
    let star = ui::saved_star()
        .key(format!("product-watch-saved-{index}"))
        .role("button")
        .aria_disabled(true)
        .label(l.text([
            "Saved player; changes unavailable",
            "Joueur suivi ; modification indisponible",
            "저장한 플레이어; 변경 불가",
        ]));
    #[cfg(feature="dev-vault")]
    let star=if s.reader.is_dev_read_only(){
        let target=player.label.clone();
        star.aria_disabled(false).label(l.text(["Unfollow","Ne plus suivre","팔로우 취소"])).focusable(true).press_on_return()
            .on_press(move|s:&mut ReadSurface|s.send_dev(crate::product_bridge::dev::Action::Follow(target.clone(),false)))
    }else{star};
    row()
        .w_full()
        .min_w(0.)
        .items_start()
        .pr(3.)
        .child(main)
        .child(star.mt(24.))
        .child(
            row()
                .size(32., 32.)
                .mt(20.)
                .center()
                .role("button")
                .label(l.text([
                    "Open saved profile",
                    "Ouvrir le profil enregistré",
                    "저장된 프로필 열기",
                ]))
                .focusable(true)
                .tab_index(-1)
                .press_on_return()
                .focus_border(t::accent())
                .child(icon(Glyph::ChevronRight, 14., t::secondary()))
                .on_press(open),
        )
}
pub(super) fn game_title(game: MatchGame) -> &'static str {
    match game {
        MatchGame::Valorant => "VALORANT",
        MatchGame::League => "League of Legends",
        MatchGame::Tft => "Teamfight Tactics",
        MatchGame::Other => "",
    }
}

pub(super) fn rank_label(l: Locale, rank: &crate::product_watchlist::Rank) -> String {
    let mut label = l.text(TIERS[rank.tier]).to_owned();
    if let Some(division) = rank.division {
        label.push_str(&format!(" {division}"));
    }
    if let Some(rating) = rank.rating {
        let unit = if rank.game == MatchGame::Valorant {
            "RR"
        } else {
            "LP"
        };
        label.push_str(&format!(" · {rating} {unit}"));
    }
    if let Some(position) = rank.leaderboard {
        label.push_str(&format!(" #{position}"));
    }
    label
}

fn group(l: Locale, width: f32, content: El) -> El {
    let pad = if width < 540. { 16. } else { 24. };
    col()
        .key("product-followed-region")
        .on_escape(|s: &mut ReadSurface, tx: &mut Tx| {
            if s.reader.page() == Page::FollowedPlayer {
                s.perform(tx, Intent::Back);
            }
        })
        .role("region")
        .label(label(l))
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .radius(16.)
        .border(1., t::edge())
        .fill(t::surface())
        .child(
            row()
                .w_full()
                .h(52.)
                .px(pad)
                .gap(8.)
                .center_y()
                .child(back_button(l))
                .child(copy(
                    l.text(["Saved profile", "Profil enregistré", "저장된 프로필"]),
                    16.,
                    600.,
                    t::primary(),
                )),
        )
        .child(divider())
        .child(
            col()
                .key(DETAIL_SCROLL)
                .grow(1.)
                .min_h(0.)
                .min_w(0.)
                .px(pad)
                .py(18.)
                .gap(12.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        )
}
const DETAIL_SCROLL: &str = "product-followed-detail";
fn step(s: &mut ReadSurface, tx: &mut Tx, visit: u64, from: usize, target: usize, direction: bool) {
    // At action time, re-check that the rendered neighbour still belongs to
    // this filter. No saved row content or label is captured by the callback.
    let filter = s.watch_filter.text.trim().to_lowercase();
    let still_neighbour = s.reader.with_watchlist(|rows| {
        rows.and_then(|rows| neighbours(rows, from, &filter))
            .and_then(|n| if direction { n.next } else { n.previous })
            == Some(target)
    }) == Some(true);
    if still_neighbour {
        s.perform(
            tx,
            Intent::SelectFollowedPlayer {
                visit,
                from,
                target,
            },
        );
    }
}
fn sibling_button(
    l: Locale,
    key: &'static str,
    target: Option<usize>,
    visit: u64,
    from: usize,
    next: bool,
) -> El {
    let title = if next {
        l.text([
            "Next followed player",
            "Joueur suivi suivant",
            "다음 관찰 플레이어",
        ])
    } else {
        l.text([
            "Previous followed player",
            "Joueur suivi précédent",
            "이전 관찰 플레이어",
        ])
    };
    let path = if next { Glyph::ChevronRight } else { Glyph::ChevronLeft };
    let mut button = row()
        .key(key)
        .role("button")
        .label(title)
        .size(34., 34.)
        .radius(8.)
        .fill(t::card())
        .border(1., t::edge())
        .center()
        .aria_disabled(target.is_none())
        .child(icon(
            path,
            18.,
            if target.is_some() {
                t::primary()
            } else {
                t::secondary()
            },
        ));
    if let Some(target) = target {
        button = button
            .focusable(true)
            .press_on_return()
            .focus_border(t::accent())
            .hover_fill(t::muted())
            .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                step(s, tx, visit, from, target, next)
            });
    }
    button
}
fn navigation(l: Locale, visit: u64, from: usize, position: Neighbours) -> El {
    let text = l.text(["Saved players", "Joueurs suivis", "관찰 플레이어"]);
    row()
        .key("product-followed-navigation")
        .role("group")
        .label(text)
        .w_full()
        .gap(8.)
        .center_y()
        .child(sibling_button(
            l,
            "product-followed-previous",
            position.previous,
            visit,
            from,
            false,
        ))
        .child(
            copy(
                format!("{} / {}", position.index, position.count),
                12.,
                500.,
                t::secondary(),
            )
            .key("product-followed-position")
            .role("status"),
        )
        .child(sibling_button(
            l,
            "product-followed-next",
            position.next,
            visit,
            from,
            true,
        ))
}
fn summary(
    s: &ReadSurface,
    player: &FollowedPlayer,
    width: f32,
    from: usize,
    position: Neighbours,
) -> El {
    let l = s.locale;
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() {
        let mut content=col().w_full().gap(12.);
        if position.count>1 {content=content.child(navigation(l,s.reader.followed_visit(),from,position));}
        return group(l,width,content.child(player_profile(s,player,(width-48.).max(260.),true,DETAIL_HEADING)));
    }
    let title = l.text(["Saved profile", "Profil enregistré", "저장된 프로필"]);
    let mut content = col()
        .w_full()
        .gap(18.)
        .child(navigation(l, s.reader.followed_visit(), from, position))
        .child(
            row()
                .min_w(0.)
                .gap(14.)
                .center_y()
                .child(avatar(&player.label, 56.))
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(5.)
                        .child(heading(DETAIL_HEADING, player.label.clone()))
                        .child(copy(
                            format!("{title} · {}", player.region.as_deref().unwrap_or("–")),
                            12.,
                            500.,
                            t::secondary(),
                        )),
                ),
        );
    if player.games.is_empty() {
        content = content.child(status(
            "product-followed-no-games",
            l.text([
                "No game data saved.",
                "Aucune donnée de jeu enregistrée.",
                "저장된 게임 데이터가 없습니다.",
            ]),
        ));
    } else {
        content = content.child(copy(
            l.text(["Current ranks", "Rangs actuels", "현재 랭크"]),
            17.,
            650.,
            t::primary(),
        ));
        for (n, &game) in player.games.iter().enumerate() {
            let card = col()
                .key(format!("product-followed-game-{n}"))
                .w_full()
                .gap(8.)
                .radius(12.)
                .border(1., t::edge())
                .px(14.)
                .py(12.)
                .child(copy(game_title(game), 12., 600., t::secondary()));
            let mut ranks = row().w_full().gap(18.).center_y().min_w(0.);
            let mut current = col().grow(1.).min_w(0.).gap(6.).child(copy(
                rank_titles(l).0,
                10.,
                500.,
                t::secondary(),
            ));
            current = match saved_rank(player, game) {
                Some(rank) => current.child(rank_block(l, &s.watchlist_art, &rank)),
                None => current.child(copy(rank_missing(l), 13., 500., t::secondary())),
            };
            ranks = ranks.child(current);
            if let Some(peak) = player.peak_rank.filter(|r| r.game == game) {
                ranks = ranks.child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(6.)
                        .child(copy(rank_titles(l).1, 10., 500., t::secondary()))
                        .child(rank_block(l, &s.watchlist_art, &peak)),
                );
            }
            content = content.child(card.child(ranks));
        }
    }
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only(){content=content.child(profile_actions(s,player,width,true));}
    group(l, width, content)
}

#[cfg(feature="dev-vault")]
pub(super) fn player_profile(s:&ReadSurface,player:&FollowedPlayer,width:f32,saved:bool,key:&'static str)->El {
    use crate::product_bridge::{MatchField::Value,MatchResult};
    let l=s.locale;
    let art=&s.watchlist_art;
    let tone=|game|Color::srgb(match game {
        MatchGame::League=>0xe3bd72,MatchGame::Tft=>0xb39cfc,MatchGame::Valorant=>0xf47783,_=>0x91bcd3
    });
    let accent=tone(player.games.first().copied().unwrap_or(MatchGame::Other));
    let mut identity=col().min_w(0.).grow(1.).gap(5.).child(heading(key,player.label.clone()));
    if let Some(region)=&player.region {identity=identity.child(copy(region,12.,600.,accent));}
    let banner=row().w_full().px(18.).py(16.).center_y().gap(14.).radius(14.)
        .linear_gradient(std::f32::consts::FRAC_PI_2,[(0.,t::card().mix(accent,0.16)),(1.,t::card())])
        .child(avatar(&player.label,58.)).child(identity);
    let backdrop=player.recent.iter().map(crate::product_bridge::ArchiveSummary::from)
        .find_map(|m|super::history_view::landscape(&m)).and_then(|id|s.portraits.landscape(id));
    let banner=if let Some(scene)=backdrop {
        row().w_full().clip_rounded(14.).pixels_fit(scene.pixels(),rune::SurfaceFit::Fill)
            .child(banner.linear_gradient(std::f32::consts::FRAC_PI_2,[(0.,t::surface()),(0.52,t::surface().alpha(0.78)),(1.,t::surface().alpha(0.18))]))
    } else {banner};
    let mut content=col().w_full().gap(12.).child(banner);
    for (n,&game) in player.games.iter().enumerate(){
        let mut game_line=row().w_full().gap(10.).center_y()
            .child(artwork(art.image(ArtKey::Game(game)),25.,game_abbr(game)))
            .child(copy(game_title(game),15.,630.,tone(game)).min_w(0.).truncate_fade());
        let mut won=0;
        let mut played=0;
        for m in player.recent.iter().filter(|m|m.game==Value(game)){
            match m.result {
                Value(MatchResult::Win)=>{won+=1;played+=1;}
                Value(MatchResult::Draw|MatchResult::Defeat)=>played+=1,
                _=>{}
            }
        }
        if played>0 && width>400.{
            game_line=game_line.child(el().grow(1.)).child(copy(format!("{won}/{played}   {:.0} %",100.*won as f64/played as f64),13.,600.,t::primary())
                .help(l.text(["Recent wins","Victoires récentes","최근 승리"])));
        }
        let mut ranks=if width>=440. {row().gap(16.)}else{col().gap(6.)};
        let titles=rank_titles(l);
        for (title,rank) in [(titles.0,saved_rank(player,game)),(titles.1,player.peak_rank.filter(|r|r.game==game))]{
            if let Some(rank)=rank {
                let badge=RankArt::for_rank(rank).and_then(|id|art.image(ArtKey::Rank(id)));
                let name=rank_label(l,&rank);
                ranks=ranks.child(row().min_w(0.).grow(1.).center_y().gap(9.)
                    .child(artwork(badge,48.,"").role("img").label(name.clone()))
                    .child(col().min_w(0.).gap(4.).child(copy(title,11.,500.,t::secondary()))
                        .child(copy(name,15.,650.,t::primary()).truncate_fade())));
            } else if title==titles.0 {ranks=ranks.child(copy(rank_missing(l),13.,500.,t::secondary()).grow(1.));}
        }
        let mut section=col().key(format!("product-followed-game-{n}")).w_full().gap(8.).child(game_line);
        section=section.child(ranks.w_full());
        content=content.child(section).child(divider());
    }
    content.child(profile_actions(s,player,width,saved))
}

#[cfg(feature="dev-vault")]
pub(super) fn profile_actions(s:&ReadSurface,player:&FollowedPlayer,width:f32,saved:bool)->El{
    let l=s.locale;
    let target=player.label.clone();
    let label=if saved{l.text(["Unfollow","Ne plus suivre","팔로우 취소"])}else{l.text(["Follow","Suivre","팔로우"])};
    let mut actions=if width>=500. {row().w_full().gap(8.)}else{col().w_full().gap(6.)};
    actions=actions.child(crate::native_ui::action("daily-follow",label)
        .child(copy(label,14.,600.,t::primary()))
        .on_press(move|s:&mut ReadSurface|s.send_dev(crate::product_bridge::dev::Action::Follow(target.clone(),!saved))));
    // The saved list contains compact rows only. Request the full profile on demand.
    if s.reader.page()==Page::FollowedPlayer{
        let label=l.text(["Refresh profile and reports","Actualiser le profil et les rapports","프로필 및 보고서 새로고침"]);
        let name=player.label.clone();
        actions=actions.child(crate::native_ui::action("daily-profile-refresh",label)
            .child(copy(label,14.,600.,t::primary()))
            .on_press(move|s:&mut ReadSurface,tx:&mut Tx|{
                if s.reader.page()!=Page::FollowedPlayer || s.reader.loading(){return;}
                s.perform(tx,Intent::Back);
                s.perform(tx,Intent::Back);
                s.perform(tx,Intent::OpenSearch);
                if s.reader.page()==Page::Search{
                    s.search_editor=rune::TextEdit::new(&name);
                    s.submit_search(tx);
                }
            }));
    }
    let mut content=col().w_full().gap(10.).child(actions);
    if player.recent.is_empty(){
        return content.child(copy(l.text(["No recent matches saved","Aucune partie récente en mémoire","저장된 최근 경기가 없습니다"]),13.,500.,t::secondary()));
    }
    content=content.child(copy(l.text(["Recent matches","Parties récentes","최근 경기"]),16.,650.,t::primary()).pt(6.));
    let selected=s.reader.with_search_results(|revision,_,selected|selected.map(|n|(revision,n))).flatten();
    for (i,detail) in player.recent.iter().enumerate(){
        let summary=crate::product_bridge::ArchiveSummary::from(detail);
        let mut line=super::history_view::match_row(s,i,&summary,false,width);
        if let Some((revision,n))=selected {
            line=line.role("button").hover_fill(t::muted()).focusable(true).press_on_return()
                .on_press(move|s:&mut ReadSurface,tx:&mut Tx|{
                    if s.reader.open_profile_report(revision,n,i){
                        s.report_row=None;
                        s.timeline_expanded=false;
                        s.search_editor.focused=false;
                        tx.focus_when_shown_in(ROOT,BACK,tx.focus_visible());
                    }
                });
        }
        content=content.child(line);
    }
    content
}
pub(super) fn detail(s: &ReadSurface, width: f32) -> El {
    let l = s.locale;
    let row = s.reader.followed_index();
    let filter = s.watch_filter.text.trim().to_lowercase();
    s.reader
        .with_watchlist(|rows| {
            let rows = rows?;
            let index = row?;
            let position = neighbours(rows, index, &filter)?;
            rows.get(index)
                .map(|player| summary(s, player, width, index, position))
        })
        .flatten()
        .unwrap_or_else(|| {
            group(
                l,
                width,
                col()
                    .gap(12.)
                    .child(heading(DETAIL_HEADING, label(l)))
                    .child(unavailable(l)),
            )
        })
}
