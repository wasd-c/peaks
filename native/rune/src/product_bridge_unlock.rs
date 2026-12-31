//! Credential entry only for an already provisioned, verified locked vault.
//! Shipping startup has no unlock capability. Tests mint a capability for
//! an isolated fake transport, not a way to start or open a real profile.
use super::{
    Acquired, BridgeCommand, BridgeError, Completion, Model, PinMode, ProductGate, ProductWorker,
    RemoteError, Request, SnapshotReceipt, Ticket, Vault, lock, project_state,
};
use crate::bridge_pin_frame::PinDigits;
use serde_json::json;
use std::{sync::Arc, time::Duration};

/// Until the UI admits the exact successful/verified reply, the backend
/// stays provisional. A stale or dropped completion tears down its pipe.
pub(super) struct UnlockReplyLease(Option<Box<dyn FnOnce() + Send>>);
impl UnlockReplyLease {
    pub(super) fn accept(mut self) {
        self.0 = None;
    }
}
impl Drop for UnlockReplyLease {
    fn drop(&mut self) {
        if let Some(abort) = self.0.take() {
            abort();
        }
    }
}

impl ProductGate {
    #[cfg(test)]
    pub(crate) fn fixture_unlock(timeout: Duration) -> Self {
        Self(Arc::new(std::sync::Mutex::new(super::Gate {
            unlock_permit: Some(timeout),
            ..Default::default()
        })))
    }

    fn setup_allowed(_gate: &super::Gate) -> bool {
        #[cfg(feature="daily")]
        { _gate.setup_permit }
        #[cfg(not(feature="daily"))]
        { false }
    }

    fn eligible_unlock(&self, gate: &super::Gate, receipt: &SnapshotReceipt) -> bool {
        gate.unlock_permit.is_some()
            && !gate.shutdown
            && !gate.host_private
            && !gate.lock_unconfirmed
            && !gate.unlock_unconfirmed
            && gate.pending.iter().all(Option::is_none)
            && receipt.revision == gate.revision
            && std::sync::Weak::ptr_eq(&receipt.owner, &Arc::downgrade(&self.0))
            && matches!(
                gate.model,
                Some(Model {
                    vault: Vault::Locked,
                    pin_mode: mode,
                    streamer: false,
                    ..
                }) if mode == PinMode::Unlock || Self::setup_allowed(gate)
            )
    }

    pub(crate) fn permits_unlock(&self, receipt: &SnapshotReceipt) -> bool {
        lock(&self.0).is_ok_and(|gate| self.eligible_unlock(&gate, receipt))
    }

    pub(crate) fn unlock_vault(
        &self,
        receipt: &SnapshotReceipt,
        pin: PinDigits,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        if !self.eligible_unlock(&gate, receipt) {
            return Err(BridgeError::Remote(RemoteError::PermissionDenied));
        }
        // Keep only the redacted state already in the gate. The new fence
        // blocks every other operation, and the old receipt becomes stale.
        let ticket = self.ticket(&mut gate, Request::Unlock(Some(pin)))?;
        gate.revision = ticket.serial;
        gate.unlock_unconfirmed = true;
        Ok(ticket)
    }

    pub(crate) fn unlock_unconfirmed(&self) -> bool {
        lock(&self.0).is_ok_and(|gate| gate.unlock_unconfirmed)
    }
}

impl ProductWorker {
    pub(super) fn run_unlock(&self, mut ticket: Ticket) -> Completion {
        let Request::Unlock(pin) = &mut ticket.request else {
            return Completion {
                ticket,
                result: Err(BridgeError::InvalidRequest),
            };
        };
        let Some(pin) = pin.take() else {
            return Completion {
                ticket,
                result: Err(BridgeError::InvalidRequest),
            };
        };
        let admitted = lock(&self.gate.0).and_then(|gate| {
            let time = gate.unlock_permit.ok_or(BridgeError::Closed)?;
            if !self.gate.matches(&gate, &ticket) || !gate.unlock_unconfirmed {
                return Err(BridgeError::Closed);
            }
            self.client.enqueue_pin(&pin, time)
        });
        drop(pin);
        let pending = match admitted {
            Ok(pending) => pending,
            Err(error) => {
                return Completion {
                    ticket,
                    result: Err(error),
                };
            }
        };
        let response = pending.wait();
        let reply = match response {
            Ok(value) => {
                if value["locked"] == true {
                    let gate_ok = lock(&self.gate.0).is_ok_and(|gate| ProductGate::setup_allowed(&gate)
                        && gate.model.as_ref().is_some_and(|m| matches!(m.pin_mode, PinMode::Create | PinMode::Confirm)));
                    project_state(&value).and_then(|model| {
                        if gate_ok && model.vault == Vault::Locked && !model.streamer {
                            Ok(model)
                        } else { Err(BridgeError::InvalidResponse) }
                    })
                } else {
                    project_state(&value).and_then(|model| {
                        if model.vault == Vault::Unlocked && model.pin_mode == PinMode::Unlock {
                            Ok(model)
                        } else {
                            Err(BridgeError::InvalidResponse)
                        }
                    })
                }
            }
            // ValueError may come after the actual transition. Never infer
            // that a credential failed from an error message or error type
            // alone. One state check, no replay of the PIN.
            Err(BridgeError::Remote(RemoteError::InvalidInput)) => {
                self.verify_still_locked(&ticket)
            }
            Err(error) => Err(error),
        };
        let current = lock(&self.gate.0)
            .is_ok_and(|gate| gate.unlock_unconfirmed && self.gate.matches(&gate, &ticket));
        if !current || reply.is_err() {
            // A child possibly holding an unlocked vault must not be used by
            // this UI. Stop its transport, but leave the fence for the UI's
            // own completion so an error isn't misrepresented as "locked".
            self.client.shutdown();
        }
        Completion {
            ticket,
            result: if current {
                reply.map(|model| {
                    Acquired::State(
                        model,
                        Some(UnlockReplyLease(Some(self.client.abort_handle()))),
                    )
                })
            } else {
                Err(BridgeError::Closed)
            },
        }
    }

    fn verify_still_locked(&self, ticket: &Ticket) -> Result<Model, BridgeError> {
        let check = {
            let gate = lock(&self.gate.0)?;
            if !gate.unlock_unconfirmed || !self.gate.matches(&gate, ticket) {
                return Err(BridgeError::Closed);
            }
            self.client
                .enqueue(BridgeCommand::State, &json!({}), Duration::from_secs(3))?
        };
        let value = check.wait()?;
        // Never project an unsolicited unlocked roster after a failed PIN.
        if value["locked"] != true {
            return Err(BridgeError::InvalidResponse);
        }
        let model = project_state(&value)?;
        if model.vault != Vault::Locked || model.streamer
            || (model.pin_mode != PinMode::Unlock && !lock(&self.gate.0).is_ok_and(|g| ProductGate::setup_allowed(&g))) {
            return Err(BridgeError::InvalidResponse);
        }
        Ok(model)
    }
}
