//! Receipt-scoped Product grid. Only local artwork decodes are admitted;
//! session mutations and preview controls remain outside this reader.
use super::{AccountLayout, ROOT, ReadSurface, account_name, readiness, status, watchlist_view};
use crate::{
    native_account_carousel as carousel, native_account_grid as grid,
    native_portrait_catalog::Id as PortraitId,
    native_ui::{action, body, panel, subdued},
    product_account_card::AccountCard,
    product_bridge::{AccountReadiness, MatchGame},
    product_reader::Intent,
    theme as t,
};
use rune::{Color, El, Image, ImageCache, LineCap, ScrollSpec, Shape, SurfaceFit, Tx, col, el, row, text, tok::TextStyle};
use std::sync::Arc;

#[cfg(feature = "dev-vault")]
#[path = "product_library_grid.rs"]
mod library;
#[cfg(feature = "dev-vault")]
pub(super) use library::library_chrome;

const FILTER: &str = "product-account-filter";
const GAMES: [MatchGame; 3] = [MatchGame::League, MatchGame::Valorant, MatchGame::Tft];
// Do not queue all 256 possible snapshots at once. A filter can focus farther
// entries; uncached tiles stay usable and show the ordinary fallback.
const MAX_PORTRAITS: usize = 12;
const CHECK_DECODE_SECONDS: f64 = 0.025;

/// Shared account artwork, admitted only via the current receipt projection.
/// Assets are immutable game/portrait IDs, never paths provided by the bridge.
#[derive(Clone, Copy, Eq, PartialEq)]
enum ArtKey {
    #[cfg(feature="dev-vault")]
    Riot,
    #[cfg(feature="dev-vault")]
    Equipped(crate::daily_art::Equipped,bool),
    #[cfg(feature="dev-vault")]
    Board(crate::daily_art::Asset),
    Portrait(PortraitId),
    Rank(crate::native_rank_art::RankArt),
    Mark(MatchGame),
    Smoke,
    #[cfg(feature="dev-vault")]
    Landscape(super::recap_landscape::Landscape),
    AgentPoster(crate::native_report_portrait::Agent),
}

impl ArtKey {
    fn enqueue(self, cache: &ImageCache) -> Image {
        match self {
            #[cfg(feature="dev-vault")]
            Self::Riot => cache.load_scaled(&include_bytes!("../../../src/renderer/assets/riot-fist.png")[..], 24., 2.),
            #[cfg(feature="dev-vault")]
            Self::Landscape(scene) => cache.load_scaled(scene.bytes().expect("local map"),196.,2.),
            #[cfg(feature="dev-vault")]
            Self::Equipped(id,wide)=>id.load(cache,wide),
            #[cfg(feature="dev-vault")]
            Self::Board(id)=>id.load(cache),
            Self::Portrait(id) => grid::queue_portrait(cache, id.entry().bytes()),
            Self::AgentPoster(agent) => cache.load_scaled(agent.poster().expect("validated local portrait"),400.,2.),
            Self::Smoke => cache.load_scaled(&include_bytes!("../assets/account-smoke.png")[..], 228., 2.),
            // The daily library displays larger crests than the comparison preview.
            Self::Rank(id) => cache.load_scaled(id.bytes(), if cfg!(feature="dev-vault") {48.} else {t::step(7.)}, 2.),
            Self::Mark(game) => {
                let bytes: &'static [u8] = match game {
                    MatchGame::League => include_bytes!("../assets/game-marks/league.png"),
                    MatchGame::Valorant => include_bytes!("../../../src/renderer/assets/account-icons/valorant.png"),
                    MatchGame::Tft => include_bytes!("../assets/game-marks/tft.png"),
                    MatchGame::Other => unreachable!("fixed account game order"),
                };
                cache.load_scaled(bytes, if cfg!(feature="dev-vault"){96.}else{t::step(10.)}, 2.)
            }
        }
    }
}

// Explicit decode state: failed assets remain a fallback until the receipt's
// desired keys change. No keepalive/requeue for an already failed decode.
enum DecodeState {
    Pending(Image),
    Ready(Image),
    Failed,
}

impl DecodeState {
    fn ready(&self) -> Option<&Image> {
        match self {
            Self::Ready(image) => Some(image),
            Self::Pending(_) | Self::Failed => None,
        }
    }

    fn advance(&mut self) -> bool {
        let Self::Pending(image) = self else { return false; };
        if !image.is_ready() {
            return false;
        }
        let next = if image.size().is_some() {
            Self::Ready(image.clone())
        } else {
            Self::Failed
        };
        let painted = matches!(next, Self::Ready(_));
        *self = next;
        painted
    }
}

#[derive(Default)]
pub(super) struct Portraits {
    cache: Option<ImageCache>,
    slots: Vec<(ArtKey, DecodeState)>,
}

impl Portraits {
    pub(super) fn clear(&mut self) -> bool {
        let changed = !self.slots.is_empty();
        self.slots.clear();
        self.cache = None;
        changed
    }

    fn image(&self, key: ArtKey) -> Option<&Image> {
        self.slots.iter().find_map(|(candidate, state)| {
            (*candidate == key).then(|| state.ready()).flatten()
        })
    }

    #[cfg(feature="dev-vault")]
    pub(super) fn landscape(&self, map: super::recap_landscape::Landscape)->Option<&Image>{
        self.image(ArtKey::Landscape(map))
    }
    #[cfg(feature="dev-vault")]
    pub(super) fn board(&self,id:crate::daily_art::Asset)->Option<&Image>{self.image(ArtKey::Board(id))}
    #[cfg(feature="dev-vault")]
    pub(super) fn equipped(&self,id:crate::daily_art::Equipped)->Option<&Image>{self.image(ArtKey::Equipped(id,false))}
    pub(super) fn account(&self,card:&AccountCard)->Option<&Image>{
        #[cfg(feature="dev-vault")]
        if let Some(art)=card.selected_art().and_then(|id|self.equipped(id)){return Some(art);}
        self.get(card.portrait?)
    }
    pub(super) fn get(&self, id: PortraitId) -> Option<&Image> {
        self.image(ArtKey::Portrait(id))
    }

    pub(super) fn rank(&self, rank: crate::product_watchlist::Rank) -> Option<&Image> {
        self.image(ArtKey::Rank(crate::native_rank_art::RankArt::for_rank(rank)?))
    }

    pub(super) fn mark(&self, game: MatchGame) -> Option<&Image> {
        if game == MatchGame::Other { return None; }
        self.image(ArtKey::Mark(game))
    }

    #[cfg(feature="dev-vault")]
    pub(super) fn riot(&self) -> Option<&Image> {
        self.image(ArtKey::Riot)
    }

    #[cfg(test)]
    pub(super) fn counts(&self) -> (usize, usize, usize) {
        let pending = self.slots.iter().filter(|(_, s)| matches!(s, DecodeState::Pending(_))).count();
        let ready = self.slots.iter().filter(|(_, s)| matches!(s, DecodeState::Ready(_))).count();
        (self.slots.len(), pending, ready)
    }

    fn reconcile(&mut self, wanted: &[ArtKey], now: f64, tx: &mut Tx) -> bool {
        if wanted.is_empty() {
            return self.clear();
        }
        let before = self.slots.len();
        self.slots.retain(|(key, _)| wanted.contains(key));
        let mut changed = before != self.slots.len();
        let cache = self.cache.get_or_insert_with(|| ImageCache::new(Arc::new(|| {})));
        for &key in wanted {
            if !self.slots.iter().any(|(existing, _)| *existing == key) {
                self.slots.push((key, DecodeState::Pending(key.enqueue(cache))));
            }
        }
        // No decoder callback can re-attach a stale card after a lock or filter.
        for (_, state) in &mut self.slots {
            changed |= state.advance();
        }
        if self.slots.iter().any(|(_, state)| matches!(state, DecodeState::Pending(_))) {
            tx.wake_at(now + CHECK_DECODE_SECONDS);
        }
        changed
    }
}

fn title(s: &ReadSurface, index: usize, card: Option<&AccountCard>) -> String {
    #[cfg(feature = "dev-vault")]
    if s.reader.is_dev_read_only() && s.reader.aliases() {
        return super::private_account_name(s.locale, index);
    }
    card.and_then(AccountCard::title)
        .map(str::to_owned)
        .unwrap_or_else(|| account_name(s.locale, index))
}

fn visible(s: &ReadSurface, cards: &[Option<AccountCard>]) -> Vec<usize> {
    let query = s.account_filter.text.trim().to_lowercase();
    cards
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            #[cfg(feature = "dev-vault")]
            if s.reader.is_dev_read_only() {
                if !super::collections::matches(s, index) {
                    return None;
                }
                if !s.reader.aliases() && row.as_ref().is_some_and(|card|
                    [card.riot.as_ref(), card.region.as_ref()].into_iter().flatten()
                        .any(|value| value.to_lowercase().contains(&query))) {
                    return Some(index);
                }
            }
            (query.is_empty()
                || title(s, index, row.as_ref())
                    .to_lowercase()
                    .contains(&query))
            .then_some(index)
        })
        .collect()
}

fn slide_index(ids: &[usize], focused: usize) -> usize {
    ids.iter().position(|&slot| slot == focused).unwrap_or(0)
}

fn selected_slot(s:&ReadSurface,ids:&[usize],active:Option<usize>)->Option<usize> {
    if !s.carousel() {return None;}
    s.account_carousel.filter(|i|ids.contains(i))
        .or(active.filter(|i|ids.contains(i))).or_else(||ids.first().copied())
}

fn rotate(s: &mut ReadSurface, by: isize) {
    if !s.carousel() || s.reader.page()!=super::Page::Accounts || !s.transport_available {return;}
    let offset = s
        .reader
        .with_account_cards(|cards, _, active| {
            let ids = visible(s, cards);
            let focused=selected_slot(s,&ids,active)?;
            let count = ids.len();
            (count > 1).then(|| {
                ids[(slide_index(&ids, focused) as isize + by).rem_euclid(count as isize) as usize]
            })
        })
        .flatten();
    if let Some(account) = offset {
        s.account_carousel = Some(account);
    }
}

pub(super) fn update_portraits(s: &mut ReadSurface, now: f64, tx: &mut Tx) -> bool {
    let wanted = if s.reader.page() == super::Page::Accounts {
        s.reader
            .with_account_cards(|cards, _, active| {
                // The smoke is decorative and uses the existing receipt-scoped local art path.
                // Ranks and game marks retain the same existing artwork.
                let mut wanted = Vec::with_capacity(MAX_PORTRAITS + 50);
                let ids = visible(s, cards);
                #[cfg(feature="dev-vault")]
                if s.reader.is_dev_read_only() {
                    for g in GAMES {wanted.push(ArtKey::Mark(g));}
                    if let Some(id) = active.and_then(|i| cards.get(i)?.as_ref()?.portrait) {
                        wanted.push(ArtKey::Portrait(id));
                    }
                    if let Some(card)=s.dev.index.and_then(|i|cards.get(i)?.as_ref()){
                        for id in card.equipped.iter().flatten(){wanted.push(ArtKey::Equipped(*id,false));}
                        for id in [card.automatic,card.portrait].into_iter().flatten(){wanted.push(ArtKey::Portrait(id));}
                    }
                    for id in s.dev.images() {wanted.push(ArtKey::Portrait(id));}
                }
                if s.account_layout == AccountLayout::Portraits && active.is_some_and(|i| ids.contains(&i)) {
                    wanted.push(ArtKey::Smoke);
                }
                let positions = if let Some(slot) = selected_slot(s,&ids,active) {
                    carousel::window(&ids, slide_index(&ids, slot))
                        .into_iter().flatten().map(|(index, _)| index).collect()
                } else { ids };
                let mut portraits = 0;
                for index in positions {
                    let Some(card) = cards[index].as_ref() else { continue; };
                    #[cfg(feature="dev-vault")]
                    if let Some(id)=card.selected_art(){wanted.push(ArtKey::Equipped(id,s.carousel()));}
                    if let Some(id) = card.portrait {
                        #[cfg(feature="dev-vault")]
                        if s.carousel() && let Some(splash)=crate::daily_art::Asset::splash(id) {
                            wanted.push(ArtKey::Board(splash));
                        }
                        let key = if s.carousel() {
                            local_poster(id).map(ArtKey::AgentPoster).unwrap_or(ArtKey::Portrait(id))
                        } else { ArtKey::Portrait(id) };
                        if (cfg!(feature="dev-vault") || portraits < MAX_PORTRAITS) && !wanted.contains(&key) {
                            portraits += 1;
                            wanted.push(key);
                        }
                    }
                    for rank in &card.ranks {
                        let mark = ArtKey::Mark(rank.game);
                        if rank.game != MatchGame::Other && !wanted.contains(&mark) {
                            wanted.push(mark);
                        }
                        if let Some(id) = crate::native_rank_art::RankArt::for_rank(*rank) {
                            let key = ArtKey::Rank(id);
                            if !wanted.contains(&key) { wanted.push(key); }
                        }
                    }
                }
                wanted
            })
            .unwrap_or_default()
    } else if s.reader.on_optimization() {
        vec![ArtKey::Mark(MatchGame::Valorant)]
    } else if s.reader.page() == super::Page::History {
        // Profile uses only the selected account's safe local artwork. The
        // surrounding receipt remains the single authority: never retain
        // thumbnails from a different account, lock or revoked snapshot.
        s.reader.with_focused_account_card(|_, card, _, _| {
            let mut wanted = Vec::with_capacity(7);
            let Some(card) = card else { return wanted; };
            if let Some(id) = card.portrait { wanted.push(ArtKey::Portrait(id)); }
            for rank in &card.ranks {
                let mark = ArtKey::Mark(rank.game);
                if rank.game != MatchGame::Other && !wanted.contains(&mark) { wanted.push(mark); }
                if let Some(id) = crate::native_rank_art::RankArt::for_rank(*rank) {
                    let key=ArtKey::Rank(id);
                    if !wanted.contains(&key) { wanted.push(key); }
                }
            }
            wanted
        }).unwrap_or_default()
    } else {
        Vec::new()
    };
    #[cfg(feature="dev-vault")]
    let wanted = {
        let mut wanted=wanted;
        #[cfg(feature = "daily")]
        if s.reader.lock_preview.as_ref().is_some_and(|p| p.has_controls()) {
            wanted.extend(GAMES.into_iter().map(ArtKey::Mark));
        }
        #[cfg(feature = "daily")]
        s.reader.with_live(|live| {
            use crate::product_live_snapshot::LiveState;
            if let LiveState::Lobby(board) | LiveState::Ready(board) = live {
                for p in board.teams.iter().flat_map(|team| &team.players) {
                    if let Some(id) = p.character {
                        wanted.push(ArtKey::Portrait(id));
                    }
                    if let Some(profile) = &p.profile {
                        for rank in profile.ranks.into_iter().flatten() {
                            if let Some(id) = crate::native_rank_art::RankArt::for_rank(rank) {
                                wanted.push(ArtKey::Rank(id));
                            }
                        }
                    }
                }
            }
        });
        if s.reader.is_dev_read_only() {
            if super::workspace_view::mounted(s.reader.page()) {
                wanted.push(ArtKey::Riot);
                for mark in GAMES {
                    if !wanted.contains(&ArtKey::Mark(mark)) { wanted.push(ArtKey::Mark(mark)); }
                }
            }
            if let Some((_,card,_))=s.reader.dev_account(None){
                if let Some(id)=card.selected_art(){wanted.push(ArtKey::Equipped(id,false));}
                if let Some(id)=card.portrait {wanted.push(ArtKey::Portrait(id));}
            }
            s.reader.with_focused_account_card(|_,card,_,_|{
                if let Some(id)=card.and_then(AccountCard::selected_art){wanted.push(ArtKey::Equipped(id,false));}
            });
        }
        let mut add_match = |record:&crate::product_bridge::ArchiveSummary| {
            let mut add = |key| if !wanted.contains(&key) {wanted.push(key)};
            if let Some(id) = record.personal.character {
                add(ArtKey::Portrait(id));
                if let Some(art)=crate::daily_art::Asset::splash(id) {add(ArtKey::Board(art));}
            }
            if let Some(board)=&record.personal.board{
                for id in board.assets(){add(ArtKey::Board(id));}
            }
            if let Some(scene)=super::history_view::landscape(record) {add(ArtKey::Landscape(scene));}
        };
        if s.reader.is_dev_read_only() && s.reader.page()==super::Page::FollowedPlayer {
            s.reader.with_watchlist(|rows| {
                if let Some(player)=s.reader.followed_index().and_then(|i|rows?.get(i)) {
                    for m in &player.recent {add_match(&crate::product_bridge::ArchiveSummary::from(m));}
                }
                Some(())
            });
        }
        if s.reader.is_dev_read_only() && s.reader.page()==super::Page::Search {
            s.reader.with_search_results(|_,rows,selected|{
                if let Some(hit)=selected.and_then(|i|rows.get(i)){
                    for m in &hit.0.recent {add_match(&crate::product_bridge::ArchiveSummary::from(m));}
                }
            });
        }
        if s.reader.is_dev_read_only() && s.reader.page()==super::Page::History &&
            let Some(crate::product_bridge::ArchiveStatus::Ready {rows}|crate::product_bridge::ArchiveStatus::Loading{completed:rows,..})=s.reader.archive_status() {
            for i in 0..rows {
                let Some(record)=s.reader.archive_row(i) else {continue};
                add_match(&record);
            }
        }
        wanted
    };
    s.portraits.reconcile(&wanted, now, tx)
}

fn local_poster(id: PortraitId) -> Option<crate::native_report_portrait::Agent> {
    if id.entry().game != crate::native_portrait_catalog::Game::Valorant { return None; }
    let agent=crate::native_report_portrait::Agent::resolve(id.entry().id)?;
    agent.poster().map(|_|agent)
}

fn user_mark() -> Shape {
    Shape::new().stroke_svg("M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8 M5 21a7 7 0 0 1 14 0", 1.5, LineCap::Round, t::primary()).view_box(24.,24.)
}

/// Visual alternative to a literal '?' only: no additional account capability.
fn local_marker(l: super::Locale, index: usize) -> El {
    let label = l.text([
        "Local account. Sign in with Riot to save a reusable session.",
        "Compte local. Connecte-toi avec Riot pour pouvoir te reconnecter.",
        "로컬 계정입니다. 다시 연결하려면 라이엇에 로그인하세요.",
    ]);
    row().key(format!("product-local-marker-{index}"))
        .role("image").label(label).help(label)
        .size(24.,24.).radius(12.).center().fill(t::body())
        .child(el().size(20.,20.).shape(Shape::new()
            .stroke_svg("M12 6v12 M6.8 9l10.4 6 M6.8 15l10.4-6",2.,LineCap::Round,Color::srgb(0xff7081))
            .view_box(24.,24.)).a11y_hidden())
}

fn grid_portrait(button: El, image: Option<&Image>, smoke: Option<&Image>, animate: bool) -> El {
    let portrait = if image.is_some() { grid::portrait(button,image) }
        else { button.size(132.,132.).center().gradient(t::card(),t::body())
            .radius(18.).border(1.,t::edge()).hover_fill(t::muted())
            .child(el().size(20.,20.).shape(user_mark()).a11y_hidden()) };
    let mut frame = el().size(132.,132.);
    if let Some(smoke) = smoke {
        // CSS draws the existing tinted mask behind the portrait, with a 48px inset.
        frame = frame.child(crate::native_account_smoke::layer(smoke, animate));
    }
    frame.child(portrait.shadow(12.,32.,Color::srgba(0x00000066)))
}

fn cover_height(featured: bool) -> f32 {
    if featured { 164. } else { 145. }
}

fn carousel_cover(button: El, image: Option<&Image>, featured: bool, active: bool, game: Option<crate::native_portrait_catalog::Game>, active_label: &'static str, marker: Option<El>) -> El {
    let shade = carousel::shade(featured);
    let top = if game == Some(crate::native_portrait_catalog::Game::Valorant) {
        Color::srgb(0x231348)
    } else { t::muted() };
    let mut cover = button.w_full().h(cover_height(featured))
        .clip_rounded(16.).center().radial_gradient([0.67,0.2],[220.,190.],[(0.,top),(1.,shade)]);
    // Use landscape splash art when available, otherwise the selected portrait.
    if game != Some(crate::native_portrait_catalog::Game::Valorant) {
        if let Some(image) = image {
            cover = cover.pixels_fit(image.pixels(),SurfaceFit::Fill)
                .child(el().w_full().h_full().gradient(Color::srgba(0x10111324),shade).a11y_hidden());
        } else {
            cover = cover.child(row().size(76.,76.).radius(38.).center().border(1.,t::edge()).fill(t::body())
                .child(el().size(22.,22.).shape(user_mark()).a11y_hidden()).a11y_hidden());
        }
    } else if let Some(image) = image {
        // Same full-body PNG as Electron and report cards; use the Electron
        // upper-right art crop rather than enlarging the tile's square avatar.
        cover = cover.child(el().absolute(36.,-26.).size(340.,309.)
            .pixels_fit(image.pixels(),SurfaceFit::Fit).a11y_hidden())
            .child(el().absolute(0.,0.).w_full().h_full().gradient(Color::srgba(0x10111324),shade).a11y_hidden());
    }
    if featured {
        // This is the existing OpenAccount action, not an added launch control.
        cover = cover.child(row().absolute(0.,0.).w_full().pt(if marker.is_some() {36.} else {16.}).px(16.).justify_end()
            .child(row().size(40.,40.).radius(12.).fill(t::body()).border(1.,t::edge()).center()
                .child(el().size(19.,19.).shape(Shape::new().stroke_svg("M6 18 18 6 M8 6h10v10",1.7,LineCap::Round,t::primary()).view_box(24.,24.)).a11y_hidden()).a11y_hidden()));
        if active {
            cover=cover.child(row().absolute(16.,16.).h(30.).px(8.).radius(15.).gap(6.).center_y()
                .fill(Color::srgb(0x213329)).border(1.,Color::srgb(0x355d49))
                .child(el().size(6.,6.).radius(3.).fill(Color::srgb(0x8ab7a0)).a11y_hidden())
                .child(text(active_label).font(TextStyle::new(9.,650.)).color(Color::srgb(0xbbf7d0))));
        }
    }
    if let Some(marker) = marker {
        cover = cover.child(row().absolute(0.,8.).w_full().pr(8.).justify_end().child(marker));
    }
    cover
}

fn name_with_protection(title: &str, protected_label: Option<&str>, compact: bool, featured: bool) -> El {
    let mut name=grid::name_line(title,!compact,compact,compact && !featured,None);
    if let Some(label)=protected_label {
        let color=Color::srgb(0x55ff3f);
        let shape=Shape::new().stroke_svg("M12 3 21 7v5c0 5-4 8-9 10-5-2-9-5-9-10V7z M8 12l3 3 5-5",1.5,LineCap::Round,color).view_box(24.,24.);
        let side=if compact {21.} else {12.};
        name=name.child(el().size(side,side).shape(shape).role("image").label(label.to_owned()));
    }
    name
}

fn card(
    s: &ReadSurface,
    index: usize,
    card: Option<&AccountCard>,
    state: Option<AccountReadiness>,
    active: bool,
    featured: bool,
    compact: bool,
) -> El {
    let l = s.locale;
    let title = title(s, index, card);
    let mut label = title.clone();
    let mut footer = col().items_center().gap(2.).w_full();
    let active_label = l.text(["Active account", "Compte actif", "\u{D65C}\u{C131} \u{ACC4}\u{C815}"]);
    if active {
        label.push_str(", ");
        label.push_str(active_label);
    }
    if let Some(badge) = state.and_then(|value| readiness(l, value)) {
        label.push_str(", ");
        label.push_str(badge);
        footer = footer.child(subdued(badge));
    }
    #[cfg(feature = "dev-vault")]
    if s.reader.is_dev_read_only() && card.is_some() {
        footer=col().w_full().items_center();
        if compact && featured {
            footer = footer.child(super::dev_panel::controls(s, index, active, true, state));
        } else if !compact {
            footer = footer.pt(10.).child(super::dev_panel::controls(s, index, active, false, state));
            if !active { footer = footer.group_opacity(0.,1.); }
        }
    }
    let portrait = grid::portrait_button(format!("product-account-{index}"), label.clone())
        .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
            s.perform(tx, Intent::OpenAccount(index))
        });
    #[cfg(feature="dev-vault")]
    let display = if !compact && s.reader.is_dev_read_only() && !s.reader.aliases() {
        card.and_then(|card| {
            if s.dev.hovered == Some(index) { card.riot.as_deref() }
            else { card.alias.as_deref().or_else(|| card.riot.as_deref()?.split('#').next()) }
        }).unwrap_or(&title)
    } else { &title };
    #[cfg(not(feature="dev-vault"))]
    let display = &title;
    let name = name_with_protection(
        display,
        card.filter(|value| value.authenticator_available)
            .map(|_| l.text(["Authenticator", "Authentificateur", "인증기"])),
        compact, featured,
    );
    #[cfg(feature="dev-vault")]
    let name = if !compact && s.dev.hovered == Some(index) && !s.reader.aliases()
        && let Some(region) = card.and_then(|card|card.region.as_deref()) {
        name.child(subdued(region.to_owned()).shrink_by(0.))
    } else {name};
    let mut ranks = row().key("account-card-ranks").center_y().gap(if compact { 8. } else { 0. });
    if !compact { ranks = ranks.justify_center(); }
    let marker = (state == Some(AccountReadiness::LocalOnly)).then(|| local_marker(l,index));
    let mut has_rank = false;
    for (slot, game_id) in GAMES.into_iter().enumerate() {
        let rank = card.and_then(|card| card.ranks.iter().find(|rank| rank.game == game_id));
        let Some(rank) = rank.filter(|rank|rank.tier != 0) else {
            if !compact { ranks = ranks.child(el().w(67.)); }
            continue;
        };
        if !compact && has_rank {
            ranks = ranks.child(el().key(format!("product-rank-divider-{index}-{slot}"))
                .size(1.,44.).fill(t::edge()).a11y_hidden());
        }
        has_rank = true;
        let summary=watchlist_view::rank_label(l,rank);
        let division = if compact && game_id==MatchGame::Valorant { "" } else { match rank.division {
            Some("1") => "I", Some("2") => "II", Some("3") => "III", Some("4") => "IV",
            other => other.unwrap_or(""),
        }};
        let game = watchlist_view::game_title(game_id);
        let game_mark = grid::artwork(s.portraits.image(ArtKey::Mark(rank.game)), 12., ["LoL", "V", "TFT"][slot])
            .key(format!("product-game-mark-{index}-{slot}"));
        let rank_emblem = grid::artwork(
            crate::native_rank_art::RankArt::for_rank(*rank).and_then(|id| s.portraits.image(ArtKey::Rank(id))),
            if compact {32.} else {28.}, "-",
        ).key(format!("product-rank-emblem-{index}-{slot}")).role("image").label(summary.clone());
        let numeral=text(division).font(TextStyle::new(if compact {12.} else {10.},600.)).color(t::secondary());
        let mark=row().center_y().gap(2.).child(rank_emblem).child(numeral);
        let item=if compact { row().center_y().gap(4.).child(game_mark).child(mark) }
            else { col().w(67.).h(44.).items_center().gap(4.).child(game_mark).child(mark) };
        // The reference reveals full rank on hover; retain exact LP/RR summary
        // for tooltips and accessibility rather than duplicating a second text list.
        ranks=ranks.child(item.key(format!("product-rank-{index}-{slot}"))
            .role("group").label(format!("{game}, {summary}")).help(format!("{game}, {summary}")));
    }
    let game=card.and_then(|value|value.portrait).map(|id|id.entry().game);
    let artwork = card.and_then(|card| card.portrait).and_then(|id| {
        if compact {
            #[cfg(feature="dev-vault")]
            if let Some(img)=crate::daily_art::Asset::splash(id).and_then(|art|s.portraits.board(art)) {
                return Some(img);
            }
            if let Some(agent)=local_poster(id) { return s.portraits.image(ArtKey::AgentPoster(agent)); }
        }
        s.portraits.get(id)
    });
    #[cfg(feature="dev-vault")]
    let (artwork,game)=if let Some(img)=card.and_then(|c|c.selected_art()).and_then(|id|s.portraits.image(ArtKey::Equipped(id,s.carousel()))){
        (Some(img),None)
    }else{(artwork,game)};
    if compact {
        let tile = carousel::card(
            format!("product-carousel-card-{index}"), label, featured, active,
        ).layer_opacity(if featured {1.} else {0.64});
        #[cfg(feature="dev-vault")]
        let tile=if s.reader.is_dev_read_only() {
            tile.animate_layout().frame_motion(rune::Curve::tween(0.425,rune::Easing::EASE_IN_OUT))
        }else{tile};
        let tag=el().h(12.);
        #[cfg(feature="dev-vault")]
        let tag=if s.reader.is_dev_read_only(){super::dev_panel::tag(card)}else{tag};
        let details = carousel::details()
            .gap(if compact && cfg!(feature="dev-vault") {6.}else{9.})
            .child(name)
            .child(tag)
            .child(carousel::divider())
            .child(ranks)
            .child(footer);
        let cover = carousel_cover(portrait,artwork,featured,active,game,active_label,marker);
        #[cfg(feature = "dev-vault")]
        if let Some(button) = super::collections::membership_button(s, index) {
            // Keep the folder and the profile as separate press targets.
            return tile
                .child(super::collections::drag_source(s, index, cover))
                .child(row().absolute(0., cover_height(featured) - 42.).w_full().px(16.)
                    .child(button.fill(t::body()).border(1., t::edge())))
                .child(super::collections::drag_source(s, index, details));
        }
        return tile.child(cover).child(details);
    }
    let mut art = grid_portrait(portrait, artwork, if active {s.portraits.image(ArtKey::Smoke)} else {None}, !s.palette.is_open());
    if let Some(marker) = marker {
        art = art.child(marker.absolute(108.,0.));
    }
    let tile=grid::tile(format!("product-account-card-{index}"), label, featured);
    let face = grid::face(
            format!("product-account-face-{index}"),
            art,
            name.pt(8.),
            ranks.pt(4.),
        );
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() {
        let mut tile = tile.hover_group()
            .hover_motion(rune::Curve::tween(0.19, rune::Easing::EASE_IN_OUT),
                          rune::Curve::tween(0.13, rune::Easing::EASE_IN_OUT))
            .on_hover_change(move |s:&mut ReadSurface,over,tx:&mut Tx|{
                if over {s.dev.hovered=Some(index);}
                else if s.dev.hovered==Some(index) {s.dev.hovered=None;}
                tx.animated();
            })
            .child(super::collections::drag_source(s,index,face));
        if let Some(button)=super::collections::membership_button(s,index) {
            tile=tile.child(row().absolute(0., if featured {8.}else{40.}).w_full().justify_end()
                .group_opacity(0.,1.).child(button.fill(t::card()).border(1.,t::edge())));
        }
        return tile.child(footer);
    }
    tile.child(face).child(footer)
}

fn switch(key: &'static str, label: &'static str, layout: AccountLayout, current: AccountLayout) -> El {
    let selected = layout == current;
    let color = if selected { t::primary() } else { t::secondary() };
    // Same recognizable 2×2 grid / three-panel carousel pictograms as Electron.
    let path = match layout {
        AccountLayout::Carousel => "M3 4v16 M8 4h8v16H8z M21 4v16",
        AccountLayout::Cards => "M3 4h18v6H3z M3 14h18v6H3z M9 4v6 M9 14v6",
        AccountLayout::Portraits => "M4 4h6v6H4z M14 4h6v6h-6z M4 14h6v6H4z M14 14h6v6h-6z",
    };
    let shape=Shape::new().stroke_svg(path,1.65,LineCap::Round,color);
    action(key, label).help(label).size(36.,32.).px(0.).radius(9.)
        .role("radio").checked(selected)
        .on_press(move |s: &mut ReadSurface, tx:&mut Tx| {
            s.set_account_view(layout);
            tx.instant();
        })
        .fill(if selected { t::muted() } else { t::surface() })
        .child(el().size(16.,16.).shape(shape.view_box(24.,24.)).a11y_hidden())
}

pub(super) fn view(s: &ReadSurface, width: f32, height: f32) -> El {
    let l = s.locale;

    let accounts = l.text(["Accounts", "Comptes", "계정"]);
    let root = |controls: Option<El>, count: Option<usize>| {
        #[cfg(feature = "dev-vault")]
        let (heading, count) = if controls.is_some() && super::collections::has_library(s) {
            (super::collections::selected_title(s).unwrap_or(accounts), None)
        } else {
            (accounts, count)
        };
        #[cfg(not(feature = "dev-vault"))]
        let heading = accounts;
        let title = crate::native_ui::workspace_heading(heading,24.,600.)
            .key("product-accounts-heading").role("heading").level(1)
            .min_w(0.).truncate();
        let title = if heading == accounts { title } else { title.help(heading.to_owned()) };
        let mut header = row().key("product-accounts-toolbar").w_full()
            .h(64.).px(24.).gap(12.).center_y().child(title);
        if let Some(count) = count {
            header = header.child(
                row().key("product-accounts-count").size(20.,20.).radius(10.).fill(t::muted()).center()
                    .child(text(count.to_string()).font(TextStyle::new(12.,400.).family(crate::native_ui::WORKSPACE_BODY)).color(t::secondary())));
        }
        #[cfg(feature = "dev-vault")]
        if s.reader.is_dev_read_only() && (controls.is_none() || width < 600.) {
            header=header.child(el().grow(1.)).child(super::dev_panel::library_actions(s));
        }
        if let Some(controls) = controls {
            if width >= 600. {
                header = header.child(el().grow(1.)).child(controls.shrink_by(0.));
                #[cfg(feature="dev-vault")]
                if s.reader.is_dev_read_only() {header=header.child(super::dev_panel::library_actions(s));}
                #[cfg(not(feature="dev-vault"))]
                {header=header.child(el().w(34.));}
            } else {
                return panel().key("product-accounts").role("region").label(accounts)
                    .fill(t::surface()).grow(1.).min_h(0.)
                    .child(header).child(row().w_full().px(24.).pb(10.).child(controls))
                    .child(el().w_full().h(1.).fill(t::edge()));
            }
        }
        panel().key("product-accounts").role("region").label(accounts)
            .fill(t::surface()).grow(1.).min_h(0.)
            .child(header).child(el().w_full().h(1.).fill(t::edge()))
    };
    let list = || {
        col()
            .grow(1.)
            .min_h(0.)
            .items_center()
            .px(24.)
            .pt(if s.carousel() {
                (height-610.).clamp(8.,58.)
            } else {
                (height-532.).clamp(8.,62.)
            })
            .pb(24.)
            .gap(4.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
    };
    s.reader
        .with_account_cards(|cards, badges, active| {
            if cards.is_empty() {
                let empty = l.text(["No accounts yet", "Aucun compte pour l'instant", "\u{C544}\u{C9C1} \u{ACC4}\u{C815}\u{C774} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}"]);
                #[cfg(feature = "dev-vault")]
                if s.reader.is_dev_read_only() {return root(None, None).child(body(empty));}
                // Reuse the desktop empty-state composition without an Add
                // action: the Reader has no account-enrollment capability.
                return root(None, None).child(col().grow(1.).min_h(0.)
                    .items_center().pt(72.).px(16.)
                    .child(grid::empty_accounts_mark("product-empty-account-icon"))
                    .child(el().h(32.))
                    .child(text(empty).key("product-accounts-empty")
                        .role("heading").level(2).font(TextStyle::new(23.,420.))
                        .color(t::primary()).min_h(30.).wrap())
                    .child(el().h(23.))
                    .child(status("product-accounts-add-unavailable",
                        l.text(["Account enrollment is unavailable here.", "L'ajout de compte est indisponible ici.",
                            "\u{C5EC}\u{AE30}\u{C5D0}\u{C11C}\u{B294} \u{ACC4}\u{C815}\u{C744} \u{CD94}\u{AC00}\u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."]))));
            }
            let label = l.text(["Find an account", "Rechercher un compte", "계정 검색"]);
            let search = grid::find_account(
                &s.account_filter,
                FILTER,
                label,
                l.text([
                    "Name or region…",
                    "Nom ou région…",
                    "이름 또는 지역…",
                ]),
            )
            .w(if width < 600. {(width-200.).clamp(100.,240.)} else {240.})
            .max_len(72)
            .on_edit(|s: &mut ReadSurface| &mut s.account_filter);
            let mut bar = row().center_y().gap(t::step(2.)).child(
                row().w(if width < 600. {(width-200.).clamp(100.,240.)} else {240.}).h(34.)
                    .child(search.pl(28.))
                    .child(el().size(14.,14.).absolute(11.,10.).shape(
                        Shape::new().stroke_svg("M10 4a6 6 0 1 0 0 12 6 6 0 0 0 0-12 M15 15l5 5",1.6,LineCap::Round,t::secondary()).view_box(24.,24.)).a11y_hidden())
            );
            if !s.account_filter.text.is_empty() {
                let clear = l.text(["Clear search", "Effacer la recherche", "검색 지우기"]);
                bar = bar.child(
                    action("product-account-clear", clear)
                        .child(body("×"))
                        .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                            s.account_filter = rune::TextEdit::new("");
                            tx.focus_when_shown_in(ROOT, FILTER, tx.focus_visible());
                        }),
                );
            }
            let mut layouts = row().radius(9.).fill(t::card()).gap(1.).px(2.)
                .role("group")
                .label(l.text(["Account layout", "Disposition des comptes", "계정 배치"]))
                .child(switch("product-account-grid-mode",
                    l.text(["Grid view", "Vue en grille", "격자 보기"]), AccountLayout::Portraits, s.account_layout));
            #[cfg(feature="dev-vault")]
            if s.reader.is_dev_read_only() {
                layouts = layouts.child(switch("product-account-cards-mode",
                    l.text(["Cards view","Vue en cartes","카드 보기"]),AccountLayout::Cards,s.account_layout));
            }
            bar = bar.child(layouts.child(switch("product-account-carousel-mode",
                l.text(["Carousel view", "Vue en carrousel", "캐러셀 보기"]), AccountLayout::Carousel, s.account_layout)));
            let indices = visible(s, cards);
            let mut page = list();
            if indices.is_empty() {
                page = page.child(status(
                    "product-accounts-no-match",
                    l.text([
                        "No accounts found",
                        "Aucun compte trouvé",
                        "일치하는 계정이 없습니다",
                    ]),
                ));
                #[cfg(feature = "dev-vault")]
                if let Some(recovery) = super::collections::empty_filter(s) {
                    page = page.gap(12.).child(recovery);
                }
                return root(Some(bar),Some(cards.len())).child(page);
            }
            let featured = active.filter(|i| indices.contains(i)).unwrap_or(indices[0]);
            let label = l.text(["Your Riot accounts", "Tes comptes Riot", "내 Riot 계정"]);
            if let Some(slot) = selected_slot(s,&indices,active) {
                let offset = slide_index(&indices, slot);
                let track = carousel::window(&indices, offset)
                    .into_iter()
                    .flatten()
                    .fold(
                        carousel::track("product-accounts-carousel", label)
                            .max_w(match indices.len() { 1 => 410., 2 => 774., _ => 1200. })
                            .px(if width<720. {0.} else {15.}).gap(if width<720. {12.} else {40.}),
                        |track, (i, front)| {
                            track.child(card(
                                s,
                                i,
                                cards[i].as_ref(),
                                badges.get(i).copied(),
                                active == Some(i),
                                front,
                                true,
                            ))
                        },
                    );
                // Keep the full track centred even when there are no side slides.
                page = page.child(row().w_full().justify_center().child(track));
                if indices.len() > 1 {
                    let previous = action(
                        "product-carousel-prev",
                        l.text(["Previous account", "Compte précédent", "이전 계정"]),
                    )
                    .size(44., 44.)
                    .radius(12.)
                    .border(1., t::edge())
                    .child(el().size(16.,16.).shape(Shape::new().stroke_svg("M15 5l-7 7 7 7",1.8,LineCap::Round,t::secondary()).view_box(24.,24.)).a11y_hidden())
                    .on_press(|s: &mut ReadSurface| rotate(s, -1));
                    let next = action(
                        "product-carousel-next",
                        l.text(["Next account", "Compte suivant", "다음 계정"]),
                    )
                    .size(44., 44.)
                    .radius(12.)
                    .border(1., t::edge())
                    .child(el().size(16.,16.).shape(Shape::new().stroke_svg("M9 5l7 7-7 7",1.8,LineCap::Round,t::secondary()).view_box(24.,24.)).a11y_hidden())
                    .on_press(|s: &mut ReadSurface| rotate(s, 1));
                    page = page.child(carousel::pager(offset, indices.len(), previous, next));
                }
                return root(Some(bar),Some(cards.len())).child(page);
            }
            #[cfg(feature = "dev-vault")]
            if s.reader.is_dev_read_only() && s.account_layout == AccountLayout::Cards {
                let page = library::grid(s, page, width, cards, badges, active, &indices);
                return root(Some(bar), Some(cards.len())).overlay_target(library::RANK_TIPS).child(page);
            }
            let capacity = ((width - 48. + 16.) / 234.).floor().clamp(1.,5.) as usize;
            for (n, indices) in indices.chunks(capacity).enumerate() {
                let group = indices.iter().fold(
                    grid::grid(format!("product-account-grid-{n}"), label).max_w(indices.len() as f32 * 264.).h(if cfg!(feature="dev-vault") {380.} else {346.}),
                    |row, &i| {
                        row.child(card(
                            s,
                            i,
                            cards[i].as_ref(),
                            badges.get(i).copied(),
                            active == Some(i),
                            i == featured,
                            false,
                        ))
                    },
                );
                page = page.child(group);
            }
            root(Some(bar),Some(cards.len())).child(page)
        })
        .unwrap_or_else(|| {
            root(None,None).child(list().child(status(
                "product-accounts-unavailable",
                l.text([
                    "Accounts unavailable.",
                    "Comptes indisponibles.",
                    "계정을 표시할 수 없습니다.",
                ]),
            )))
        })
}
