//! Shared text for a not-yet-loaded demo snapshot.
use crate::{AccountPhase, Operation, Shell};

const SNAPSHOT_WAIT: [&str; 3] = [
    "Reading demo state…",
    "Chargement de l’état fictif…",
    "가상 상태 불러오는 중…",
];
const SNAPSHOT_FAILED: [&str; 3] = [
    "Could not read the demo state.",
    "État fictif indisponible.",
    "가상 상태를 확인할 수 없습니다.",
];

pub(crate) fn snapshot_status(s: &Shell) -> &'static str {
    if matches!(s.account_phase, AccountPhase::Failed(job) if matches!(job.operation,Operation::Snapshot|Operation::LiveSnapshot(_)))
    {
        SNAPSHOT_FAILED[s.language]
    } else {
        SNAPSHOT_WAIT[s.language]
    }
}
