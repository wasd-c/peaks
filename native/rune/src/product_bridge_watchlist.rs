//! A separate list lease, so a reordered list cannot retarget an old row.
//! Borrowed rows are presentation-only. There is deliberately no command
//! constructor, account ID, or implicit fallback collection.
use super::{Gate, ProductGate, SnapshotReceipt, Weak, lock};
use crate::product_watchlist::FollowedPlayer;
use std::sync::{Arc, Mutex};

pub(crate) struct WatchlistReceipt {
    owner: Weak<Mutex<Gate>>,
    revision: u64,
}

impl ProductGate {
    pub(crate) fn watchlist(&self, snapshot: &SnapshotReceipt) -> Option<WatchlistReceipt> {
        let gate = lock(&self.0).ok()?;
        self.public_snapshot_model(&gate, snapshot)?;
        Some(WatchlistReceipt {
            owner: Arc::downgrade(&self.0),
            revision: gate.watchlist_revision,
        })
    }

    pub(crate) fn with_watchlist<R>(
        &self,
        snapshot: &SnapshotReceipt,
        receipt: &WatchlistReceipt,
        read: impl FnOnce(Option<&[FollowedPlayer]>) -> R,
    ) -> Option<R> {
        let gate = lock(&self.0).ok()?;
        let model = self.public_snapshot_model(&gate, snapshot)?;
        if receipt.revision != gate.watchlist_revision
            || !Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
        {
            return None;
        }
        Some(read(model.watchlist.as_deref()))
    }
}
