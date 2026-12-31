//! Credential-free Search wiring tested only with a synthetic pipe.
//! B7 search can write a cache and hold the Python command loop. A receipt
//! cancellation is not a remote rollback; quarantine that transport.
use super::{
    Acquired, BridgeCommand, BridgeError, Completion, ProductGate, ProductWorker, RemoteError,
    Request, Slot, SnapshotReceipt, Ticket, lock,
};
use crate::product_watchlist::{FollowedPlayer, bounded_riot_label, project_public_player};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub struct SearchHit(pub(crate) FollowedPlayer);

// The legacy history can grow for the life of a bridge. Render only a
// bounded recent prefix, never arbitrary backend strings or profile IDs.
#[cfg(feature = "product-read-ui")]
pub(super) fn project_recent(snapshot: &Value) -> Option<Vec<String>> {
    const MAX_SCAN: usize = 256;
    const MAX_ROWS: usize = 100;
    let rows = snapshot.get("searchHistory")?.as_array()?;
    let mut unique = std::collections::HashSet::new();
    let names = rows
        .iter()
        .take(MAX_SCAN)
        .filter_map(|row| {
            let name = row.as_str()?;
            if !name.contains('#') || bounded_riot_label(name).is_none() {
                return None;
            }
            unique.insert(name.to_lowercase()).then(|| name.to_owned())
        })
        .take(MAX_ROWS)
        .collect::<Vec<_>>();
    (rows.is_empty() || !names.is_empty()).then_some(names)
}

/// The UI captures only an opaque snapshot revision and a row index. A list
/// refresh cannot retarget an earlier callback to a different player.
#[cfg(feature = "product-read-ui")]
#[derive(Clone)]
pub(crate) struct RecentSearchReceipt {
    owner: std::sync::Weak<std::sync::Mutex<super::Gate>>,
    revision: u64,
}

pub(super) struct SearchQuery(String);

impl SearchQuery {
    fn parse(query: &str) -> Result<Self, BridgeError> {
        // Validate controls before trim, and limit before allocating.
        if query.len() > 512
            || query
                .chars()
                .any(|c| !crate::product_watchlist::safe_display_char(c))
        {
            return Err(BridgeError::InvalidRequest);
        }
        let query = query.trim();
        if !query.contains('#') || bounded_riot_label(query).is_none() {
            return Err(BridgeError::InvalidRequest);
        }
        Ok(Self(query.to_owned()))
    }

    fn wire(&self) -> Value {
        json!({ "query": &self.0 })
    }

    fn project(&self, value: &Value) -> Result<Vec<SearchHit>, BridgeError> {
        let rows = value
            .as_array()
            .filter(|rows| rows.len() <= 8)
            .ok_or(BridgeError::InvalidResponse)?;
        let requested = self.0.to_lowercase();
        rows.iter()
            .map(|row| {
                let player = project_public_player(row).ok_or(BridgeError::InvalidResponse)?;
                // Never replace a typed query by the result for a different identity.
                if player.label.to_lowercase() != requested {
                    return Err(BridgeError::InvalidResponse);
                }
                Ok(SearchHit(player))
            })
            .collect()
    }
}

pub(super) struct SearchWork {
    serial: u64,
    detached: Arc<AtomicBool>,
    pub(super) wire_unsettled: bool,
}

impl SearchWork {
    pub(super) fn detach(self) -> bool {
        self.detached.store(true, Ordering::Release);
        self.wire_unsettled
    }
}

impl ProductGate {
    #[cfg(test)]
    pub(crate) fn fixture_search(timeout: std::time::Duration) -> Self {
        Self(Arc::new(std::sync::Mutex::new(super::Gate {
            search_permit: Some(timeout),
            ..Default::default()
        })))
    }

    pub(crate) fn permits_search(&self, receipt: &SnapshotReceipt) -> bool {
        lock(&self.0).is_ok_and(|gate| {
            gate.search_permit.is_some() && self.public_snapshot_model(&gate, receipt).is_some()
        })
    }

    pub(crate) fn search(
        &self,
        receipt: &SnapshotReceipt,
        text: &str,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        if gate.search_permit.is_none() || self.public_snapshot_model(&gate, receipt).is_none() {
            return Err(BridgeError::Remote(RemoteError::PermissionDenied));
        }
        self.admit_search(&mut gate, SearchQuery::parse(text)?)
    }

    fn admit_search(
        &self,
        gate: &mut super::Gate,
        query: SearchQuery,
    ) -> Result<Ticket, BridgeError> {
        if gate.pending.iter().any(Option::is_some) || gate.search_work.is_some() {
            return Err(BridgeError::Overloaded);
        }
        let ticket = self.ticket(gate, Request::Search(query))?;
        gate.search_work = Some(SearchWork {
            serial: ticket.serial,
            detached: Arc::new(AtomicBool::new(false)),
            wire_unsettled: false,
        });
        Ok(ticket)
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn with_recent_searches<R>(
        &self,
        snapshot: &SnapshotReceipt,
        read: impl FnOnce(RecentSearchReceipt, Option<&[String]>) -> R,
    ) -> Option<R> {
        let gate = lock(&self.0).ok()?;
        gate.search_permit?;
        let model = self.public_snapshot_model(&gate, snapshot)?;
        Some(read(
            RecentSearchReceipt {
                owner: Arc::downgrade(&self.0),
                revision: gate.recent_search_revision,
            },
            model.recent_searches.as_deref(),
        ))
    }

    #[cfg(feature = "product-read-ui")]
    pub(crate) fn search_recent(
        &self,
        snapshot: &SnapshotReceipt,
        receipt: &RecentSearchReceipt,
        index: usize,
    ) -> Result<(Ticket, String), BridgeError> {
        let mut gate = lock(&self.0)?;
        let denied = BridgeError::Remote(RemoteError::PermissionDenied);
        if gate.search_permit.is_none()
            || receipt.revision != gate.recent_search_revision
            || !std::sync::Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
        {
            return Err(denied);
        }
        let text = self
            .public_snapshot_model(&gate, snapshot)
            .and_then(|model| model.recent_searches.as_ref()?.get(index))
            .ok_or(denied)?
            .clone();
        let ticket = self.admit_search(&mut gate, SearchQuery::parse(&text)?)?;
        Ok((ticket, text))
    }

    /// False means the old transport may be busy and is never reusable.
    pub(crate) fn leave_search(&self) -> bool {
        let Ok(mut gate) = lock(&self.0) else {
            return false;
        };
        gate.pending[Slot::Search as usize] = None;
        if gate.search_work.take().is_some_and(SearchWork::detach) {
            gate.search_unconfirmed = true;
            gate.revoke();
        }
        !gate.search_unconfirmed
    }

    pub(crate) fn search_unconfirmed(&self) -> bool {
        lock(&self.0)
            .map(|state| state.search_unconfirmed)
            .unwrap_or(true)
    }
}

impl ProductWorker {
    pub(super) fn run_search(&self, ticket: Ticket) -> Completion {
        let Request::Search(query) = &ticket.request else {
            return Completion {
                ticket,
                result: Err(BridgeError::InvalidRequest),
            };
        };
        let read = lock(&self.gate.0).and_then(|mut gate| {
            let timeout = gate.search_permit.ok_or(BridgeError::Closed)?;
            if !self.gate.matches(&gate, &ticket) {
                return Err(BridgeError::Closed);
            }
            let work = gate
                .search_work
                .as_mut()
                .filter(|work| work.serial == ticket.serial)
                .ok_or(BridgeError::Closed)?;
            let call = self
                .client
                .enqueue(BridgeCommand::Search, &query.wire(), timeout)?;
            work.wire_unsettled = true;
            Ok((call, work.detached.clone()))
        });
        let (call, detached) = match read {
            Ok(value) => value,
            Err(error) => {
                return Completion {
                    ticket,
                    result: Err(error),
                };
            }
        };
        let result = call
            .wait_interruptible(|| detached.load(Ordering::Acquire))
            .and_then(|value| query.project(&value))
            .map(Acquired::Search);
        let terminal = matches!(
            result,
            Ok(_)
                | Err(BridgeError::Remote(
                    RemoteError::Cancelled
                        | RemoteError::Busy
                        | RemoteError::InvalidInput
                        | RemoteError::NotSupported
                        | RemoteError::Other
                ))
        );
        let still_current = lock(&self.gate.0).is_ok_and(|mut gate| {
            if !self.gate.matches(&gate, &ticket) {
                return false;
            }
            if let Some(work) = &mut gate.search_work {
                work.wire_unsettled = false;
            }
            if !terminal {
                gate.search_unconfirmed = true;
            }
            true
        });
        if !terminal || !still_current {
            // Disposal stays off the UI/dispatcher admission lock. A timeout,
            // unacknowledged cancellation or mismatched response isn't reusable.
            self.client.shutdown();
        }
        Completion {
            ticket,
            result: if still_current {
                result
            } else {
                Err(BridgeError::Closed)
            },
        }
    }
}
