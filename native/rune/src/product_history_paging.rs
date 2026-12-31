//! Plan bounded archive reads from an accepted activity receipt's slot shape.
//! No matching, identity, side effects, retries or freshness decisions here:
//! the caller must authorize every emitted page against the current receipt.
use crate::{bridge_client::BridgeError, product_match_contract::MatchGame};

/// A presentation filter only. It never grants access to a match or account.
/// Unknown/legacy game labels remain reachable under All.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryFilter {
    #[default]
    All,
    Valorant,
    League,
    Tft,
}

impl HistoryFilter {
    pub(crate) fn matches(self, game: Option<MatchGame>) -> bool {
        match self {
            Self::All => true,
            Self::Valorant => game == Some(MatchGame::Valorant),
            Self::League => game == Some(MatchGame::League),
            Self::Tft => game == Some(MatchGame::Tft),
        }
    }
}
use serde_json::Value;
use std::{collections::HashSet, num::NonZeroU8, slice};

// bridge.py MATCH_BATCH_SIZE and the typed account_match bound.
const MAX_WIRE_BATCH: u64 = 40;
// Same defensive response ceiling as product_bridge_projection::project_activity.
const MAX_SLOTS: usize = 20_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatchLimit(NonZeroU8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArchiveReadMode {
    LegacySingles,
    Batches(BatchLimit),
}

impl ArchiveReadMode {
    /// Missing capability is deliberate: old hosts and Python demo can answer
    /// matchId, not matchIds. A present but malformed flag is not a fallback.
    pub(crate) fn from_activity(value: &Value) -> Result<Self, BridgeError> {
        let row = value.as_object().ok_or(BridgeError::InvalidResponse)?;
        match row.get("matchBatchSize") {
            None => Ok(Self::LegacySingles),
            Some(raw) => raw
                .as_u64()
                .and_then(|n| NonZeroU8::new(n.min(MAX_WIRE_BATCH) as u8))
                .map(|size| Self::Batches(BatchLimit(size)))
                .ok_or(BridgeError::InvalidResponse),
        }
    }

    pub fn batch_limit(self) -> Option<usize> {
        match self {
            Self::LegacySingles => None,
            Self::Batches(limit) => Some(usize::from(limit.0.get())),
        }
    }

    /// The caller supplies available slots from its opaque HistoryReceipt,
    /// and already-filtered archive positions, not IDs. Validate the entire
    /// selection before planning the first request (no partial admission).
    pub fn pages<'a>(
        self,
        available: &[bool],
        requested: &'a [usize],
    ) -> Result<ArchivePages<'a>, BridgeError> {
        if available.len() > MAX_SLOTS || requested.len() > available.len() {
            return Err(BridgeError::InvalidRequest);
        }
        let mut seen = HashSet::with_capacity(requested.len());
        if !requested
            .iter()
            .all(|index| available.get(*index) == Some(&true) && seen.insert(*index))
        {
            return Err(BridgeError::InvalidRequest);
        }
        Ok(ArchivePages {
            mode: self,
            chunks: requested.chunks(self.batch_limit().unwrap_or(1)),
        })
    }
}

/// A singleton is a distinct wire shape, not a batch with one entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArchivePage<'a> {
    Single(usize),
    Batch(&'a [usize]),
}

pub struct ArchivePages<'a> {
    mode: ArchiveReadMode,
    chunks: slice::Chunks<'a, usize>,
}

impl<'a> Iterator for ArchivePages<'a> {
    type Item = ArchivePage<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let indices = self.chunks.next()?;
        Some(match self.mode {
            ArchiveReadMode::LegacySingles => ArchivePage::Single(indices[0]),
            ArchiveReadMode::Batches(_) => ArchivePage::Batch(indices),
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.chunks.size_hint()
    }
}

impl ExactSizeIterator for ArchivePages<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CONTRACT: &str = include_str!("../fixtures/bridge-contract.json");

    fn mode(value: Value) -> ArchiveReadMode {
        ArchiveReadMode::from_activity(&value).unwrap()
    }

    #[test]
    fn missing_capability_means_serial_reads_not_singleton_batches() {
        let legacy = mode(json!({"matches":[],"identities":[],"ranks":[],"connectionDays":[]}));
        assert_eq!(legacy, ArchiveReadMode::LegacySingles);
        assert_eq!(legacy.batch_limit(), None);
        let requested = [3, 0, 2];
        let available = [true, false, true, true];
        let pages = legacy
            .pages(&available, &requested)
            .unwrap()
            .collect::<Vec<_>>();
        assert_eq!(
            pages,
            [
                ArchivePage::Single(3),
                ArchivePage::Single(0),
                ArchivePage::Single(2)
            ]
        );
        let explicit = mode(json!({"matchBatchSize":1}));
        assert_eq!(explicit.batch_limit(), Some(1));
        assert_eq!(
            explicit.pages(&available, &requested).unwrap().next(),
            Some(ArchivePage::Batch(&[3]))
        );
    }

    #[test]
    fn advertised_batches_never_exceed_wire_limit_and_keep_last_partial_page() {
        let available = [true; 101];
        let requested: Vec<_> = (0..101).rev().collect();
        for advertised in [40, 41, u64::MAX] {
            let batching = mode(json!({"matchBatchSize":advertised}));
            assert_eq!(batching.batch_limit(), Some(40));
            let pages = batching.pages(&available, &requested).unwrap();
            assert_eq!(pages.len(), 3);
            assert_eq!(
                pages.collect::<Vec<_>>(),
                [
                    ArchivePage::Batch(&requested[..40]),
                    ArchivePage::Batch(&requested[40..80]),
                    ArchivePage::Batch(&requested[80..]),
                ]
            );
        }
        let smaller = mode(json!({"matchBatchSize":3}));
        let pages = smaller
            .pages(&available, &requested[..4])
            .unwrap()
            .collect::<Vec<_>>();
        assert_eq!(
            pages,
            [
                ArchivePage::Batch(&requested[..3]),
                ArchivePage::Batch(&requested[3..4])
            ]
        );
    }

    #[test]
    fn malformed_explicit_capability_is_not_silently_admitted() {
        for malformed in [
            json!(0),
            json!(-1),
            json!(1.5),
            json!(true),
            json!("40"),
            json!(null),
            json!([]),
        ] {
            assert_eq!(
                ArchiveReadMode::from_activity(&json!({"matchBatchSize":malformed})),
                Err(BridgeError::InvalidResponse)
            );
        }
        assert_eq!(
            ArchiveReadMode::from_activity(&json!([])),
            Err(BridgeError::InvalidResponse)
        );
    }

    #[test]
    fn unknown_disabled_or_repeated_positions_reject_every_page() {
        for m in [
            ArchiveReadMode::LegacySingles,
            mode(json!({"matchBatchSize":40})),
        ] {
            let available = [true, false, true, true];
            for requested in [
                vec![2, 0, 1],
                vec![2, 0, 2],
                vec![2, 0, 4],
                vec![2, usize::MAX],
            ] {
                assert!(matches!(
                    m.pages(&available, &requested),
                    Err(BridgeError::InvalidRequest)
                ));
            }
            assert_eq!(m.pages(&available, &[]).unwrap().len(), 0);
            let huge = vec![true; MAX_SLOTS + 1];
            assert!(matches!(
                m.pages(&huge, &[0]),
                Err(BridgeError::InvalidRequest)
            ));
        }
    }

    #[test]
    fn local_peer_activity_fixture_never_invents_batch_capabilities() {
        // Read a published test case from the existing fake bridge contract.
        let contract: Value = serde_json::from_str(CONTRACT).unwrap();
        let case = contract["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["request"]["command"] == "account_activity")
            .expect("existing synthetic activity reply");
        let activity = &case["response"]["result"];
        assert!(activity["connectionDays"].is_array());
        assert_eq!(
            ArchiveReadMode::from_activity(activity),
            Ok(ArchiveReadMode::LegacySingles)
        );
    }
}
