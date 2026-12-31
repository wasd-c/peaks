//! Add account and automatic QR demonstrations. These commands are executed
//! only against the in-memory worker, never an actual QR/browser/launcher.
use crate::demo_search::Job;
use crate::preview_account_enrollment::{Outcome, Phase, Source, Ticket};
use crate::{Route, Shell, action, body, subdued};
use peaks_rune::bridge_client::BridgeError;
use peaks_rune::bridge_commands::BridgeCommand;
use rune::{El, Tx, row};
use serde_json::Value;

const DETAILS: &str = "enrolled-account-details";
const CANCEL_TASK: &str = "preview-session-cancel";

#[derive(Default)]
pub(crate) struct QrState {
    serial: u64,
    status: QrStatus,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    VerifyQr,
    SaveSession,
}
impl Kind {
    fn trigger(self) -> &'static str {
        match self {
            Self::VerifyQr => "preview-qr-verify",
            Self::SaveSession => "preview-session-save",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SessionTask {
    pub serial: u64,
    pub epoch: u64,
    pub kind: Kind,
}
impl SessionTask {
    pub fn request(self) -> (BridgeCommand, Value) {
        use crate::preview_account_enrollment::{connect_new_request, import_new_request};
        match self.kind {
            Kind::VerifyQr => connect_new_request(),
            Kind::SaveSession => import_new_request(),
        }
    }
    pub fn project(self, value: &Value) -> Result<(), BridgeError> {
        use crate::preview_account_enrollment::{project_connected_new, project_imported_new};
        match self.kind {
            Kind::VerifyQr => project_connected_new(value),
            Kind::SaveSession => project_imported_new(value),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum QrStatus {
    #[default]
    Ready,
    Pending(SessionTask),
    Cancelling(SessionTask),
    Uncertain,
    Accepted,
    Failed(Kind),
}
impl Shell {
    #[cfg(test)]
    pub(crate) fn preview_enrollment_phase(&self) -> Phase {
        self.enrollment.phase()
    }
    pub(crate) fn request_preview_enrollment(&mut self, source: Source) {
        if self.route != Route::Accounts || self.is_locked() || self.accounts.private_mode() {
            return;
        }
        let Some(ticket) = self.enrollment.start(source, self.vault_epoch) else {
            return;
        };
        if let Err(error) = self.dispatch(Job::Enroll(ticket)) {
            self.complete_preview_enrollment(ticket, Err(error));
        }
    }
    pub(crate) fn request_preview_enrollment_cancel(&mut self) {
        if let Some(ticket) = self.enrollment.cancel() {
            if let Err(error) = self.dispatch(Job::EnrollCancel(ticket)) {
                self.enrollment.cancel_ack(ticket, Err(error));
            }
        } else if matches!(self.enrollment.phase(), Phase::Idle) {
            self.accounts.finish_preview_enrollment_cancel();
        }
    }
    pub(crate) fn complete_preview_enrollment(
        &mut self,
        ticket: Ticket,
        result: Result<serde_json::Value, BridgeError>,
    ) -> bool {
        let before = self.enrollment.phase();
        let outcome = self.enrollment.complete(ticket, self.vault_epoch, result);
        if matches!(self.enrollment.phase(), Phase::Idle) {
            self.accounts.finish_preview_enrollment_cancel();
        }
        if let Some(outcome @ Outcome::Added { .. }) = outcome {
            if self.route == Route::Accounts && !self.is_locked() && !self.accounts.private_mode() {
                self.accounts.complete_preview_enrollment(outcome);
            }
            self.enrollment.cancel(); // terminal, no network/worker operation to cancel
        }
        before != self.enrollment.phase() || outcome.is_some()
    }
    pub(crate) fn complete_preview_enrollment_cancel(
        &mut self,
        ticket: Ticket,
        result: Result<serde_json::Value, BridgeError>,
    ) -> bool {
        let before = self.enrollment.phase();
        self.enrollment.cancel_ack(ticket, result);
        before != self.enrollment.phase()
    }
    fn request_session_task(&mut self, kind: Kind) {
        if self.route != Route::Accounts
            || self.is_locked()
            || self.accounts.private_mode()
            || !self.accounts.in_preview_enrolled_details()
            || matches!(
                self.preview_qr.status,
                QrStatus::Pending(_) | QrStatus::Cancelling(_) | QrStatus::Uncertain
            )
            || (kind == Kind::VerifyQr) != self.accounts.enrolled_reusable()
        {
            return;
        }
        let Some(serial) = self.preview_qr.serial.checked_add(1) else {
            return;
        };
        self.preview_qr.serial = serial;
        let task = SessionTask {
            serial,
            epoch: self.vault_epoch,
            kind,
        };
        self.preview_qr.status = QrStatus::Pending(task);
        if self.dispatch(Job::SessionTask(task)).is_err() {
            self.preview_qr.status = QrStatus::Failed(kind);
        }
    }
    pub(crate) fn stop_session_task(&mut self) {
        match self.preview_qr.status {
            QrStatus::Pending(task) => {
                self.preview_qr.status = QrStatus::Cancelling(task);
                // The original command retains ownership until its terminal
                // result. A cancel ACK is deliberately not a completion.
                let _ = self.dispatch(Job::SessionTaskCancel);
            }
            QrStatus::Cancelling(_) | QrStatus::Uncertain => {}
            _ => self.preview_qr.status = QrStatus::Ready,
        }
    }
    pub(crate) fn complete_preview_session_task(
        &mut self,
        task: SessionTask,
        result: Result<(), BridgeError>,
        tx: &mut Tx,
    ) -> bool {
        // Only hand focus over when the replaced Cancel button still owns it.
        // Another interaction, a route change, or a lock must win over the ACK.
        let owns_focus = tx.focused() == Some(CANCEL_TASK) && tx.focus_within(DETAILS);
        let dirty = self.finish_preview_session_task(task, result);
        if dirty
            && owns_focus
            && self.route == Route::Accounts
            && !self.is_locked()
            && !self.accounts.private_mode()
            && self.accounts.in_preview_enrolled_details()
        {
            let target = match self.preview_qr.status {
                QrStatus::Ready if self.accounts.enrolled_reusable() => Kind::VerifyQr.trigger(),
                QrStatus::Ready => task.kind.trigger(),
                QrStatus::Failed(kind) => kind.trigger(),
                QrStatus::Accepted | QrStatus::Uncertain => "accounts-back",
                _ => return dirty,
            };
            tx.focus_when_shown_in(DETAILS, target, tx.focus_visible());
        }
        dirty
    }

    fn finish_preview_session_task(
        &mut self,
        task: SessionTask,
        result: Result<(), BridgeError>,
    ) -> bool {
        let cancelled = self.preview_qr.status == QrStatus::Cancelling(task);
        if !cancelled && self.preview_qr.status != QrStatus::Pending(task) {
            return false;
        }
        if matches!(
            result,
            Err(BridgeError::TimedOut | BridgeError::InvalidResponse | BridgeError::Closed)
        ) {
            // Unknown outcome: avoid replaying a potentially committed save.
            self.preview_qr.status = QrStatus::Uncertain;
            return !self.is_locked() && self.route == Route::Accounts;
        }
        if cancelled
            || task.epoch != self.vault_epoch
            || self.is_locked()
            || self.accounts.private_mode()
            || self.route != Route::Accounts
            || !self.accounts.in_preview_enrolled_details()
        {
            self.preview_qr.status = QrStatus::Ready;
            return cancelled && !self.is_locked() && self.route == Route::Accounts;
        }
        self.preview_qr.status = match task.kind {
            Kind::VerifyQr if result.is_ok() && self.accounts.complete_preview_new_qr() => {
                self.account_projection_dirty = false;
                QrStatus::Accepted
            }
            Kind::SaveSession
                if result.is_ok() && self.accounts.complete_preview_saved_session() =>
            {
                QrStatus::Ready
            }
            kind => QrStatus::Failed(kind),
        };
        true
    }
}
pub(crate) fn qr_button(s: &Shell) -> El {
    let l = s.language;
    let label = ["Check demo QR", "Vérifier le QR (démo)", "데모 QR 확인"][l];
    match s.preview_qr.status {
        QrStatus::Pending(_) | QrStatus::Cancelling(_) | QrStatus::Uncertain => {
            task_progress(s, Kind::VerifyQr)
        }
        QrStatus::Accepted => subdued(
            [
                "Demo QR accepted. No game launched.",
                "QR fictif accepté. Aucun jeu lancé.",
                "데모 QR 승인. 게임이 실행되지 않음.",
            ][l],
        )
        .role("status")
        .key("preview-qr-ready"),
        _ => task_button(s, Kind::VerifyQr, "preview-qr-verify", label),
    }
}
pub(crate) fn save_session_button(s: &Shell) -> El {
    let label = [
        "Save demo session",
        "Enregistrer la session (démo)",
        "데모 세션 저장",
    ][s.language];
    match s.preview_qr.status {
        QrStatus::Pending(_) | QrStatus::Cancelling(_) | QrStatus::Uncertain => {
            task_progress(s, Kind::SaveSession)
        }
        _ => task_button(s, Kind::SaveSession, "preview-session-save", label),
    }
}

fn task_button(s: &Shell, kind: Kind, key: &'static str, label: &'static str) -> El {
    let mut view = row()
        .gap(12.)
        .center_y()
        .child(action(key, label).child(body(label)).on_press(
            move |s: &mut Shell, tx: &mut Tx| {
                s.request_session_task(kind);
                if matches!(s.preview_qr.status, QrStatus::Pending(task) if task.kind == kind) {
                    tx.focus_when_shown_in(DETAILS, CANCEL_TASK, tx.focus_visible());
                }
            },
        ));
    if s.preview_qr.status == QrStatus::Failed(kind) {
        view = view.child(
            subdued(
                [
                    "Demo operation unavailable",
                    "Action fictive indisponible",
                    "데모 작업을 사용할 수 없음",
                ][s.language],
            )
            .role("status"),
        );
    }
    view
}

fn task_progress(s: &Shell, kind: Kind) -> El {
    let l = s.language;
    let key = match kind {
        Kind::VerifyQr => "preview-qr-pending",
        Kind::SaveSession => "preview-session-pending",
    };
    let running = matches!(s.preview_qr.status, QrStatus::Pending(_));
    let msg = match s.preview_qr.status {
        QrStatus::Uncertain => [
            "Result unknown. Reopen this preview before trying again.",
            "Résultat inconnu. Rouvrez l’aperçu avant de réessayer.",
            "결과를 알 수 없음. 다시 시도하기 전에 미리보기를 다시 여세요.",
        ][l],
        QrStatus::Cancelling(_) => [
            "Waiting for the operation to stop",
            "Attente de l’arrêt de l’opération",
            "작업이 중지되길 기다리는 중",
        ][l],
        _ if kind == Kind::VerifyQr => [
            "Simulating the QR response",
            "Vérification QR simulée",
            "QR 응답을 시뮬레이션하는 중",
        ][l],
        _ => [
            "Saving the demo session",
            "Enregistrement de la session fictive",
            "데모 세션 저장 중",
        ][l],
    };
    let mut view = row()
        .gap(12.)
        .center_y()
        .child(subdued(msg).role("status").key(key));
    if running {
        let cancel = ["Cancel", "Annuler", "취소"][l];
        view = view.child(action(CANCEL_TASK, cancel).child(body(cancel)).on_press(
            move |s: &mut Shell, tx: &mut Tx| {
                s.stop_session_task();
                // Cancel only returns to the source after the original task
                // settles. A later key or pointer action drops this request.
                tx.focus_when_shown_in(DETAILS, kind.trigger(), tx.focus_visible());
            },
        ));
    }
    view
}
