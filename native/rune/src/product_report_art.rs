//! Only the current receipt-scoped report can request its character art.
//! A settled failure is not retried on every frame; leaving the report drops
//! every decoded handle and the cache. No callback can restore a stale image.
use super::{ReadSurface, recap_landscape::Landscape};
use crate::{
    native_rank_art::RankArt,
    native_report_portrait::Agent,
    product_bridge::{MatchField, MatchGame, MatchSlot},
    product_watchlist::Rank,
};
use rune::{Image, ImageCache, Tx};
use std::sync::Arc;

const DECODE_CHECK: f64 = 0.025;
const MAX_SIZE: f32 = 348.;

enum Decode {
    Loading(Image),
    Ready(Image),
    Unavailable,
}

#[derive(Default)]
pub(super) struct ReportArt {
    slots: Vec<(ArtKey, Decode)>,
    cache: Option<ImageCache>,
    landscape: Option<(Landscape, Decode)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArtKey {
    #[cfg(feature = "dev-vault")]
    Board(crate::daily_art::Asset),
    #[cfg(feature = "dev-vault")]
    Champion(crate::native_portrait_catalog::Id),
    Poster(Agent),
    Badge(RankArt),
}

/// Riot competitive tier != app-level rank group. This closed translation
/// reuses the already bundled badges, not an additional asset catalogue.
fn badge(tier: u8) -> Option<RankArt> {
    RankArt::for_rank(Rank::valorant(tier)?)
}

impl ReportArt {
    pub(super) fn clear(&mut self) -> bool {
        let changed = !self.slots.is_empty() || self.landscape.is_some();
        self.slots.clear();
        self.landscape = None;
        self.cache = None;
        changed
    }

    #[cfg(feature = "dev-vault")]
    pub(super) fn board(&self, id: crate::daily_art::Asset) -> Option<&Image> {
        self.image(ArtKey::Board(id))
    }
    #[cfg(feature = "dev-vault")]
    pub(super) fn champion(&self, id: crate::native_portrait_catalog::Id) -> Option<&Image> {
        self.image(ArtKey::Champion(id))
    }
    pub(super) fn get(&self, agent: Agent) -> Option<&Image> {
        self.image(ArtKey::Poster(agent))
    }

    pub(super) fn rank(&self, tier: u8) -> Option<&Image> {
        self.image(ArtKey::Badge(badge(tier)?))
    }

    pub(super) fn landscape(&self, id: Landscape) -> Option<&Image> {
        match &self.landscape {
            Some((key, Decode::Ready(image))) if *key == id => Some(image),
            _ => None,
        }
    }

    /// Settled means ready or a known decode failure, never an unrequested key.
    /// A share may proceed without failed art rather than waiting indefinitely.
    pub(super) fn share_settled(&self, map: Option<Landscape>, portrait: Option<Agent>) -> bool {
        let map_ready=map.is_none_or(|key|matches!(&self.landscape,Some((id,Decode::Ready(_) | Decode::Unavailable)) if *id==key));
        let portrait_ready = portrait.is_none_or(|agent| {
            self.slots.iter().any(|(id, state)| {
                *id == ArtKey::Poster(agent)
                    && matches!(state, Decode::Ready(_) | Decode::Unavailable)
            })
        });
        map_ready && portrait_ready
    }

    fn reconcile_landscape(&mut self, wanted: Option<Landscape>, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.landscape.as_ref().map(|(key, _)| *key) != wanted {
            self.landscape = None;
            if let Some(key) = wanted {
                // The optional map has its own decoder; evicting it cannot discard
                // existing report card art or leave an old map in the shared cache.
                let cache = ImageCache::new(Arc::new(|| {}));
                let state = key
                    .bytes()
                    .map(|bytes| cache.load_scaled(bytes, 768., 1.))
                    .map_or(Decode::Unavailable, Decode::Loading);
                self.landscape = Some((key, state));
            }
            changed = true;
        }
        if let Some((_, state)) = &mut self.landscape {
            match state {
                Decode::Loading(image) if image.is_ready() => {
                    *state = if image.size().is_some() {
                        Decode::Ready(image.clone())
                    } else {
                        Decode::Unavailable
                    };
                    changed = true;
                }
                Decode::Loading(_) => tx.wake_at(now + DECODE_CHECK),
                _ => {}
            }
        }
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
            let changed = !self.slots.is_empty();
            self.slots.clear();
            self.cache = None;
            return changed;
        }
        let mut changed = false;
        if !self
            .slots
            .iter()
            .map(|(id, _)| *id)
            .eq(wanted.iter().copied())
        {
            changed = !self.slots.is_empty();
            self.slots.clear();
            self.cache = None;
            let cache = self
                .cache
                .get_or_insert_with(|| ImageCache::new(Arc::new(|| {})));
            for &key in wanted {
                let state = match key {
                    #[cfg(feature = "dev-vault")]
                    ArtKey::Board(id) => Some(id.load(cache)),
                    #[cfg(feature = "dev-vault")]
                    ArtKey::Champion(id) => Some(cache.load_scaled(id.entry().bytes(), 64., 1.)),
                    ArtKey::Poster(agent) => agent
                        .poster()
                        .map(|bytes| cache.load_scaled(bytes, MAX_SIZE, 1.)),
                    ArtKey::Badge(rank) => Some(cache.load_scaled(rank.bytes(), 40., 1.)),
                }
                .map_or(Decode::Unavailable, Decode::Loading);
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
            tx.wake_at(now + DECODE_CHECK);
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn ready_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|(_, slot)| matches!(slot, Decode::Ready(_)))
            .count()
    }
}

pub(super) fn update(s: &mut ReadSurface, now: f64, tx: &mut Tx) -> bool {
    let ids = s
        .reader
        .with_report_slot(|slot| {
            let mut ids = Vec::new();
            #[cfg(feature = "dev-vault")]
            if let MatchSlot::Found(report) = slot
                && let MatchField::Value(teams) = &report.details.teams
            {
                for team in teams {
                    let MatchField::Value(players) = &team.players else {
                        continue;
                    };
                    for p in players.iter().filter(|p| !p.hidden) {
                        if let Some(id) = p.character
                            && report.game == MatchField::Value(MatchGame::League)
                        {
                            ids.push(ArtKey::Champion(id));
                        }
                        if let MatchField::Value(board) = &p.tft_board {
                            for id in board.assets() {
                                let key = ArtKey::Board(id);
                                if !ids.contains(&key) {
                                    ids.push(key);
                                }
                            }
                        }
                    }
                }
            }
            if let MatchSlot::Found(report) = slot
                && report.game == MatchField::Value(MatchGame::Valorant)
                && let MatchField::Value(teams) = &report.details.teams
            {
                for team in teams {
                    if let MatchField::Value(players) = &team.players {
                        for player in players {
                            if player.hidden || (report.free_for_all == MatchField::Value(true)
                                && !(player.is_self && (s.recap_open || s.share_open))) {
                                continue;
                            }
                            if let Some(info) = &player.valorant {
                                if let Some(id) = info.agent {
                                    let key = ArtKey::Poster(id);
                                    if !ids.contains(&key) {
                                        ids.push(key);
                                    }
                                }
                                let tier = info.current_tier.or_else(|| match player.rank_tier {
                                    MatchField::Value(tier) => Some(tier),
                                    _ => None,
                                });
                                for tier in [tier, info.peak_tier].into_iter().flatten() {
                                    if let Some(rank) = badge(tier) {
                                        let key = ArtKey::Badge(rank);
                                        if !ids.contains(&key) {
                                            ids.push(key);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ids
        })
        .unwrap_or_default();
    let landscape = if s.recap_open || s.share_open {
        s.reader
            .with_report_slot(|slot| match slot {
                MatchSlot::Found(report) => Landscape::from_detail(report),
                _ => None,
            })
            .flatten()
    } else {
        None
    };
    let changed = s.report_art.reconcile(&ids, now, tx);
    s.report_art.reconcile_landscape(landscape, now, tx) || changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn share_waits_for_exact_requested_art_and_accepts_settled_failure() {
        let agent = Agent::resolve("Omen").unwrap();
        let map = Landscape::Valorant(4);
        let mut art = ReportArt::default();
        assert!(!art.share_settled(Some(map), Some(agent)));
        art.landscape = Some((map, Decode::Unavailable));
        assert!(!art.share_settled(Some(map), Some(agent)));
        art.slots.push((ArtKey::Poster(agent), Decode::Unavailable));
        assert!(art.share_settled(Some(map), Some(agent)));
        assert!(!art.share_settled(Some(Landscape::League), Some(agent)));
        assert!(art.share_settled(None, None));
        art.clear();
        assert!(!art.share_settled(Some(map), Some(agent)));
    }

    #[test]
    fn report_rank_tier_translates_across_emerald_gap() {
        for tier in 0..=27 {
            assert!(badge(tier).is_some(), "missing rank {tier}");
        }
        assert_eq!(badge(20), Some(RankArt::ValDiamond3));
        assert_eq!(badge(22), Some(RankArt::ValAscendant2));
        assert_eq!(badge(25), Some(RankArt::ValImmortal2));
        assert_eq!(badge(27), Some(RankArt::ValRadiant));
        assert_eq!(badge(28), None);
    }
}
