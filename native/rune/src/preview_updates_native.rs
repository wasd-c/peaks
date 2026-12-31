//! Offline native fixture for the Electron updater and changelog UI contract.
//! No feed, installer, signature, artifact, process, timer, telemetry or disk.
//! Callers must display Label::Demo. All versions and notes here are examples,
//! never the installed Peaks version or evidence of any release.

use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

const CURRENT: &str = "0.3.0";
const NEXT: &str = "0.4.0";
const PREVIOUS: &str = "0.2.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    ReleaseHistory,
    ReleaseHistoryAck,
    UpdateStatus,
    UpdateCheck,
    UpdateInstall,
}

impl Command {
    pub const fn wire(self) -> &'static str {
        match self {
            Self::ReleaseHistory => "release_history",
            Self::ReleaseHistoryAck => "release_history_ack",
            Self::UpdateStatus => "update_status",
            Self::UpdateCheck => "update_check",
            Self::UpdateInstall => "update_install",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "release_history" => Some(Self::ReleaseHistory),
            "release_history_ack" => Some(Self::ReleaseHistoryAck),
            "update_status" => Some(Self::UpdateStatus),
            "update_check" => Some(Self::UpdateCheck),
            "update_install" => Some(Self::UpdateInstall),
            _ => None,
        }
    }

    fn validate(self, payload: Option<&Value>) -> Result<(), Error> {
        let history = matches!(self, Self::ReleaseHistory | Self::ReleaseHistoryAck);
        match payload {
            None => Ok(()),
            // dispatchCommand coalesces null only for release history. Its
            // inner handler is stricter, as is appUpdater.handle directly.
            Some(Value::Null) if history => Ok(()),
            Some(Value::Object(map)) if map.is_empty() => Ok(()),
            _ if history => Err(Error::InvalidHistoryRequest),
            _ => Err(Error::InvalidUpdateRequest),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Unsupported,
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

impl Phase {
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::Available => "available",
            Self::Downloading => "downloading",
            Self::Ready => "ready",
            Self::Installing => "installing",
            Self::Error => "error",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "unsupported" => Some(Self::Unsupported),
            "idle" => Some(Self::Idle),
            "checking" => Some(Self::Checking),
            "available" => Some(Self::Available),
            "downloading" => Some(Self::Downloading),
            "ready" => Some(Self::Ready),
            "installing" => Some(Self::Installing),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    pub const fn busy(self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading | Self::Ready | Self::Installing
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Retry {
    Check,
    Install,
}

impl Retry {
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Install => "install",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "check" => Some(Self::Check),
            "install" => Some(Self::Install),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReleaseHistoryState {
    pub current_version: &'static str,
    pub previous_version: Option<&'static str>,
    pub pending: bool,
}

impl ReleaseHistoryState {
    pub fn to_wire(self) -> Value {
        let mut out = json!({"currentVersion": self.current_version, "pending": self.pending});
        if let Some(previous) = self.previous_version {
            out["previousVersion"] = json!(previous);
        }
        out
    }

    /// The automatic notes wait behind other dialogs and for unlock. A manual
    /// Settings opener is separate and must not consume this notification.
    pub const fn auto_notes_visible(self, unlocked: bool, blocked: bool) -> bool {
        self.pending && unlocked && !blocked
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UpdateState {
    pub phase: Phase,
    pub current_version: &'static str,
    pub version: Option<&'static str>,
    pub percent: Option<u8>,
    pub message: &'static str,
    pub retry: Option<Retry>,
}

impl UpdateState {
    const fn new(phase: Phase, message: &'static str) -> Self {
        Self {
            phase,
            current_version: CURRENT,
            version: None,
            percent: None,
            message,
            retry: None,
        }
    }

    pub fn to_wire(self) -> Value {
        let mut out = json!({
            "phase": self.phase.wire(),
            "currentVersion": self.current_version,
            "message": self.message,
        });
        if let Some(version) = self.version {
            out["version"] = json!(version);
        }
        if let Some(percent) = self.percent {
            out["percent"] = json!(percent);
        }
        if let Some(retry) = self.retry {
            out["retry"] = json!(retry.wire());
        }
        out
    }

    /// Settings' exact catalog label for each visible phase. The demo badge
    /// belongs beside this status. No initial green/up-to-date claim.
    pub fn settings_message(self, language: usize) -> String {
        match self.phase {
            Phase::Idle if self.message == INITIAL => String::new(),
            Phase::Available if let Some(version) = self.version => {
                Label::Available.format_version(language, version)
            }
            phase => {
                let key = match phase {
                    Phase::Unsupported => Label::Unsupported,
                    Phase::Idle => Label::UpToDate,
                    Phase::Checking => Label::Checking,
                    Phase::Available => return self.message.to_owned(),
                    Phase::Downloading => Label::Downloading,
                    Phase::Ready => Label::Verified,
                    Phase::Installing => Label::Restarting,
                    Phase::Error => Label::CheckError,
                };
                key.text(language).to_owned()
            }
        }
    }
}

const INITIAL: &str = "Check for updates";
const UNSUPPORTED: &str = "Updates are available in the installed Windows app.";
const CHECK_ERROR: &str = "Could not check for updates. Try again.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scenario {
    Unsupported,
    #[default]
    UpToDate,
    Available,
    CheckError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CheckTicket(u64);

fn next_ticket() -> Result<CheckTicket, Error> {
    static NEXT_TICKET: AtomicU64 = AtomicU64::new(0);
    let mut previous = NEXT_TICKET.load(Ordering::Relaxed);
    loop {
        let next = previous.checked_add(1).ok_or(Error::CheckUnavailable)?;
        match NEXT_TICKET.compare_exchange_weak(
            previous,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return Ok(CheckTicket(next)),
            Err(current) => previous = current,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    History(ReleaseHistoryState),
    Update(UpdateState),
    Checking(CheckTicket, UpdateState),
}

impl Reply {
    pub fn to_wire(self) -> Value {
        match self {
            Self::History(state) => state.to_wire(),
            Self::Update(state) | Self::Checking(_, state) => state.to_wire(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidHistoryRequest,
    InvalidUpdateRequest,
    AckFailed,
    CheckUnavailable,
    InstallDisabled,
}

impl Error {
    pub fn message(self, language: usize) -> &'static str {
        match self {
            Self::InvalidHistoryRequest => "Invalid changelog request",
            Self::InvalidUpdateRequest => "Invalid update request",
            Self::AckFailed => Label::AckError.text(language),
            Self::CheckUnavailable => Label::CheckError.text(language),
            Self::InstallDisabled => Label::InstallDisabled.text(language),
        }
    }
}

pub(crate) struct Fixture {
    scenario: Scenario,
    history: ReleaseHistoryState,
    update: UpdateState,
    ticket: Option<CheckTicket>,
    fail_ack: bool,
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new(Scenario::default(), false)
    }
}

impl Fixture {
    pub fn new(scenario: Scenario, unread_notes: bool) -> Self {
        let history = ReleaseHistoryState {
            current_version: CURRENT,
            previous_version: unread_notes.then_some(PREVIOUS),
            pending: unread_notes,
        };
        let update = if scenario == Scenario::Unsupported {
            UpdateState::new(Phase::Unsupported, UNSUPPORTED)
        } else {
            UpdateState::new(Phase::Idle, INITIAL)
        };
        Self {
            scenario,
            history,
            update,
            ticket: None,
            fail_ack: false,
        }
    }

    pub fn reference_notes_074() -> Self {
        let mut fixture = Self::new(Scenario::Unsupported, true);
        fixture.history.current_version = crate::preview_release_reference::VERSION;
        // The reference attests its current version, not an installed prior build.
        fixture.history.previous_version = None;
        fixture.update.current_version = fixture.history.current_version;
        fixture
    }

    pub const fn history(&self) -> ReleaseHistoryState {
        self.history
    }

    pub const fn update(&self) -> UpdateState {
        self.update
    }

    pub fn fail_next_ack(&mut self) {
        self.fail_ack = self.history.pending;
    }

    pub fn invoke(&mut self, command: Command, payload: Option<&Value>) -> Result<Reply, Error> {
        command.validate(payload)?;
        match command {
            Command::ReleaseHistory => Ok(Reply::History(self.history)),
            Command::ReleaseHistoryAck => {
                if self.history.pending && std::mem::take(&mut self.fail_ack) {
                    return Err(Error::AckFailed);
                }
                self.history.pending = false;
                Ok(Reply::History(self.history))
            }
            Command::UpdateStatus => Ok(Reply::Update(self.update)),
            Command::UpdateCheck => self.begin_check(),
            Command::UpdateInstall => Err(Error::InstallDisabled),
        }
    }

    fn begin_check(&mut self) -> Result<Reply, Error> {
        if self.scenario == Scenario::Unsupported {
            return Ok(Reply::Update(self.update));
        }
        if let Some(ticket) = self.ticket {
            return Ok(Reply::Checking(ticket, self.update));
        }
        let ticket = next_ticket()?;
        self.update = UpdateState::new(Phase::Checking, "Checking for updates.");
        self.ticket = Some(ticket);
        Ok(Reply::Checking(ticket, self.update))
    }

    /// Invoke only on a caller-driven synthetic completion. No internal timer,
    /// poll, server, download, or release verification is ever performed.
    pub fn complete_check(&mut self, ticket: CheckTicket) -> Option<UpdateState> {
        if self.ticket != Some(ticket) {
            return None;
        }
        self.ticket = None;
        self.update = match self.scenario {
            Scenario::Unsupported => return None,
            Scenario::UpToDate => UpdateState::new(Phase::Idle, "Peaks is up to date."),
            Scenario::Available => UpdateState {
                version: Some(NEXT),
                ..UpdateState::new(
                    Phase::Available,
                    "Peaks 0.4.0 is available. Update and restart.",
                )
            },
            Scenario::CheckError => UpdateState {
                retry: Some(Retry::Check),
                ..UpdateState::new(Phase::Error, CHECK_ERROR)
            },
        };
        Some(self.update)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Label {
    Demo,
    Updates,
    SoftwareUpdates,
    Check,
    Checking,
    UpToDate,
    Available,
    Unsupported,
    CheckError,
    Downloading,
    Verified,
    Restarting,
    InstallDisabled,
    WhatsNew,
    Version,
    Summary,
    NewFeatures,
    BugFixes,
    Changes,
    Removed,
    KnownIssues,
    GotIt,
    AckError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Localized([&'static str; 3]);

impl Localized {
    pub fn text(self, language: usize) -> &'static str {
        self.0.get(language).copied().unwrap_or(self.0[0])
    }
}

impl Label {
    pub fn text(self, language: usize) -> &'static str {
        Localized(match self {
            Self::Demo => ["Demo", "Démo", "데모"],
            Self::Updates => ["Updates", "Mises à jour", "업데이트"],
            Self::SoftwareUpdates => [
                "Software updates",
                "Mises à jour de l’application",
                "앱 업데이트",
            ],
            Self::Check => [
                "Check for updates",
                "Rechercher des mises à jour",
                "업데이트 확인",
            ],
            Self::Checking => [
                "Checking for updates…",
                "Recherche de mises à jour…",
                "업데이트 확인 중…",
            ],
            Self::UpToDate => ["Up to date", "À jour", "최신 버전이에요"],
            Self::Available => [
                "Version {{version}} is available.",
                "La version {{version}} est disponible.",
                "버전 {{version}}을(를) 사용할 수 있어요.",
            ],
            Self::Unsupported => [
                UNSUPPORTED,
                "Les mises à jour sont disponibles dans l’application Windows installée.",
                "설치된 Windows 앱에서 업데이트할 수 있어요.",
            ],
            Self::CheckError => [
                CHECK_ERROR,
                "Impossible de rechercher les mises à jour. Réessaie.",
                "업데이트를 확인하지 못했어요. 다시 시도하세요.",
            ],
            Self::Downloading => [
                "Downloading update…",
                "Téléchargement de la mise à jour…",
                "업데이트를 다운로드하는 중…",
            ],
            Self::Verified => [
                "Update verified. Restarting…",
                "Mise à jour vérifiée. Redémarrage…",
                "업데이트를 확인했어요. 다시 시작하는 중…",
            ],
            Self::Restarting => ["Restarting…", "Redémarrage…", "다시 시작 중…"],
            Self::InstallDisabled => [
                "Demo only. No update will be installed.",
                "Démo uniquement. Aucune mise à jour ne sera installée.",
                "데모 전용입니다. 업데이트는 설치되지 않아요.",
            ],
            Self::WhatsNew => ["What’s new", "Nouveautés", "새로운 소식"],
            Self::Version => [
                "Version {{version}}",
                "Version {{version}}",
                "버전 {{version}}",
            ],
            Self::Summary => ["Summary", "Résumé", "요약"],
            Self::NewFeatures => ["New features", "Nouveautés", "새 기능"],
            Self::BugFixes => ["Bug fixes", "Corrections", "버그 수정"],
            Self::Changes => ["Changes", "Changements", "변경 사항"],
            Self::Removed => ["Removed", "Suppressions", "삭제된 항목"],
            Self::KnownIssues => ["Known issues", "Problèmes connus", "알려진 문제"],
            Self::GotIt => ["Got it", "C’est noté", "확인"],
            Self::AckError => [
                "Could not save the changelog preference. Try again.",
                "Impossible d’enregistrer la lecture des nouveautés. Réessaie.",
                "변경 기록 확인 상태를 저장하지 못했어요. 다시 시도하세요.",
            ],
        })
        .text(language)
    }

    pub fn format_version(self, language: usize, version: &str) -> String {
        self.text(language).replace("{{version}}", version)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NoteSection {
    pub label: Label,
    pub lines: &'static [Localized],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Notes {
    pub summary: Localized,
    pub sections: &'static [NoteSection],
}

/// The layout, section order and omission of empty sections follow
/// ReleaseNotesDialog.tsx. These lines deliberately do not copy installed
/// release claims (Riot MFA, real startup settings or launching games).
pub(crate) const NOTES: Notes = Notes {
    summary: Localized([
        "Sample notes for the native Rune preview, its synthetic account flows, and a software update check that never goes online.",
        "Découvrez l’aperçu natif Rune, ses parcours de comptes fictifs et une vérification des mises à jour qui reste entièrement hors ligne.",
        "가상 계정으로 Rune 네이티브 미리보기와 오프라인 업데이트 확인을 살펴보세요.",
    ]),
    sections: &[
        NoteSection {
            label: Label::NewFeatures,
            lines: &[
                Localized([
                    "Open sample release notes from Settings or acknowledge the automatic fictional version once.",
                    "Ouvrez les notes de version d’exemple dans les paramètres ou acquittez une seule fois la version fictive affichée au lancement.",
                    "설정에서 예제 버전 정보를 열거나 자동으로 표시되는 가상 버전을 한 번 확인하세요.",
                ]),
                Localized([
                    "Add a demo account from a simulated browser or local source without signing in to Riot.",
                    "Ajoutez un compte fictif à partir d’un navigateur simulé ou d’une source locale, sans connexion à Riot.",
                    "Riot에 로그인하지 않고 모의 브라우저나 로컬 소스로 데모 계정을 추가하세요.",
                ]),
                Localized([
                    "Explore a saved session, then try the separate demo QR step without launching any game.",
                    "Essayez une session de démonstration enregistrée, puis vérifiez le QR fictif séparément, sans lancer de jeu.",
                    "저장된 데모 세션과 별도의 QR 단계는 게임을 실행하지 않습니다.",
                ]),
            ],
        },
        NoteSection {
            label: Label::BugFixes,
            lines: &[Localized([
                "Repeated check requests share the same simulated check.",
                "Les demandes répétées partagent la même vérification simulée.",
                "업데이트를 여러 번 확인해도 같은 시뮬레이션을 사용해요.",
            ])],
        },
        NoteSection {
            label: Label::Changes,
            lines: &[Localized([
                "No file is downloaded and no update is installed.",
                "Aucun fichier n’est téléchargé et aucune mise à jour n’est installée.",
                "파일이 다운로드되거나 업데이트가 설치되지 않아요.",
            ])],
        },
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    fn start(fixture: &mut Fixture) -> CheckTicket {
        let Reply::Checking(ticket, update) = fixture.invoke(Command::UpdateCheck, None).unwrap()
        else {
            panic!("expected simulation to start");
        };
        assert_eq!(update.phase, Phase::Checking);
        assert!(update.phase.busy());
        ticket
    }

    #[test]
    fn exact_command_phase_and_retry_wire_values() {
        for command in [
            Command::ReleaseHistory,
            Command::ReleaseHistoryAck,
            Command::UpdateStatus,
            Command::UpdateCheck,
            Command::UpdateInstall,
        ] {
            assert_eq!(Command::from_wire(command.wire()), Some(command));
        }
        for raw in [
            "unsupported",
            "idle",
            "checking",
            "available",
            "downloading",
            "ready",
            "installing",
            "error",
        ] {
            assert_eq!(Phase::from_wire(raw).map(Phase::wire), Some(raw));
        }
        assert_eq!(Retry::from_wire("check"), Some(Retry::Check));
        assert_eq!(Retry::from_wire("install"), Some(Retry::Install));
        assert_eq!(Retry::from_wire("retry"), None);
        assert_eq!(Command::from_wire("update_other"), None);
        assert_eq!(Phase::from_wire("finished"), None);
    }

    #[test]
    fn native_payload_contract_matches_outer_electron_boundary() {
        let mut fixture = Fixture::new(Scenario::Available, true);
        let history = fixture.history();
        let update = fixture.update();
        for bad in [
            json!({"version":"0.4.0"}),
            json!({"url":"example"}),
            json!(false),
            json!([]),
            json!(""),
        ] {
            assert_eq!(
                fixture.invoke(Command::ReleaseHistoryAck, Some(&bad)),
                Err(Error::InvalidHistoryRequest)
            );
            assert_eq!(
                fixture.invoke(Command::UpdateInstall, Some(&bad)),
                Err(Error::InvalidUpdateRequest)
            );
            assert_eq!(
                fixture.invoke(Command::UpdateCheck, Some(&bad)),
                Err(Error::InvalidUpdateRequest)
            );
        }
        assert_eq!(fixture.history(), history);
        assert_eq!(fixture.update(), update);
        assert_eq!(
            fixture.invoke(Command::ReleaseHistory, Some(&Value::Null)),
            Ok(Reply::History(history))
        );
        assert_eq!(
            fixture.invoke(Command::UpdateStatus, Some(&Value::Null)),
            Err(Error::InvalidUpdateRequest)
        );
        assert_eq!(
            fixture.invoke(Command::UpdateStatus, Some(&json!({}))),
            Ok(Reply::Update(update))
        );
    }

    #[test]
    fn acknowledged_only_once_in_this_session_and_explicit_notes_are_read_only() {
        let mut fixture = Fixture::new(Scenario::UpToDate, true);
        let before = fixture.invoke(Command::ReleaseHistory, None).unwrap();
        assert_eq!(
            before.to_wire(),
            json!({"currentVersion":"0.3.0", "previousVersion":"0.2.0", "pending":true})
        );
        assert!(!fixture.history().auto_notes_visible(false, false));
        assert!(!fixture.history().auto_notes_visible(true, true));
        assert!(fixture.history().auto_notes_visible(true, false));
        assert_eq!(
            fixture.invoke(Command::ReleaseHistory, None).unwrap(),
            before
        );
        fixture.fail_next_ack();
        assert_eq!(
            fixture.invoke(Command::ReleaseHistoryAck, None),
            Err(Error::AckFailed)
        );
        assert!(fixture.history().pending);
        let after = fixture
            .invoke(Command::ReleaseHistoryAck, Some(&json!({})))
            .unwrap();
        assert_eq!(
            after.to_wire(),
            json!({"currentVersion":"0.3.0", "previousVersion":"0.2.0", "pending":false})
        );
        assert_eq!(
            fixture.invoke(Command::ReleaseHistoryAck, None).unwrap(),
            after
        );
        assert_eq!(
            Fixture::default().history().to_wire(),
            json!({"currentVersion":"0.3.0", "pending":false})
        );
        assert!(Fixture::new(Scenario::UpToDate, true).history().pending);
    }

    #[test]
    fn checks_are_one_shot_and_stale_or_foreign_completions_ignored() {
        let mut fixture = Fixture::new(Scenario::UpToDate, false);
        assert_eq!(fixture.update().settings_message(0), "");
        let t1 = start(&mut fixture);
        assert_eq!(start(&mut fixture), t1);
        assert_eq!(
            fixture
                .invoke(Command::UpdateStatus, None)
                .unwrap()
                .to_wire(),
            json!({"phase":"checking","currentVersion":"0.3.0","message":"Checking for updates."})
        );
        let t2 = start(&mut Fixture::default());
        assert_ne!(t1, t2);
        assert_eq!(fixture.complete_check(t2), None);
        let result = fixture.complete_check(t1).unwrap();
        assert_eq!(result.settings_message(1), "À jour");
        assert_eq!(
            result.to_wire(),
            json!({"phase":"idle","currentVersion":"0.3.0","message":"Peaks is up to date."})
        );
        let t3 = start(&mut fixture);
        assert_eq!(fixture.complete_check(t1), None);
        assert!(fixture.complete_check(t3).is_some());
    }

    #[test]
    fn supported_error_unsupported_and_available_are_distinct() {
        let mut unsupported = Fixture::new(Scenario::Unsupported, false);
        let update = unsupported.invoke(Command::UpdateCheck, None).unwrap();
        assert_eq!(
            update.to_wire(),
            json!({"phase":"unsupported","currentVersion":"0.3.0","message": UNSUPPORTED})
        );
        let mut error = Fixture::new(Scenario::CheckError, false);
        let t = start(&mut error);
        assert_eq!(
            error.complete_check(t).unwrap().to_wire(),
            json!({"phase":"error","currentVersion":"0.3.0","message":CHECK_ERROR,"retry":"check"})
        );
        let mut available = Fixture::new(Scenario::Available, false);
        let ticket = start(&mut available);
        assert_eq!(
            available.complete_check(ticket).unwrap().to_wire(),
            json!({"phase":"available","currentVersion":"0.3.0","version":"0.4.0","message":"Peaks 0.4.0 is available. Update and restart."})
        );
        let again = start(&mut available);
        assert!(
            !available
                .update()
                .to_wire()
                .as_object()
                .unwrap()
                .contains_key("version")
        );
        assert!(available.complete_check(again).is_some());
    }

    #[test]
    fn no_install_or_progress_is_possible_even_after_available() {
        for scenario in [
            Scenario::Unsupported,
            Scenario::UpToDate,
            Scenario::Available,
            Scenario::CheckError,
        ] {
            let mut fixture = Fixture::new(scenario, false);
            let before = fixture.update();
            assert_eq!(
                fixture.invoke(Command::UpdateInstall, None),
                Err(Error::InstallDisabled)
            );
            assert_eq!(fixture.update(), before);
            if scenario != Scenario::Unsupported {
                let t = start(&mut fixture);
                assert_eq!(
                    fixture.invoke(Command::UpdateInstall, None),
                    Err(Error::InstallDisabled)
                );
                let settled = fixture.complete_check(t).unwrap();
                assert_eq!(
                    fixture.invoke(Command::UpdateInstall, Some(&json!({}))),
                    Err(Error::InstallDisabled)
                );
                assert_eq!(fixture.update(), settled);
                assert_eq!(settled.percent, None);
                assert!(!matches!(
                    settled.phase,
                    Phase::Downloading | Phase::Ready | Phase::Installing
                ));
            }
        }
    }

    #[test]
    fn exact_translated_ui_labels_and_non_empty_synthetic_sections() {
        assert_eq!(Label::WhatsNew.text(1), "Nouveautés");
        assert_eq!(Label::Updates.text(1), "Mises à jour");
        assert_eq!(Label::Summary.text(1), "Résumé");
        assert_eq!(Label::Removed.text(0), "Removed");
        assert_eq!(Label::KnownIssues.text(0), "Known issues");
        assert_eq!(Label::GotIt.text(1), "C’est noté");
        assert_eq!(Label::Check.text(2), "업데이트 확인");
        assert_eq!(
            Label::SoftwareUpdates.text(1),
            "Mises à jour de l’application"
        );
        assert_eq!(Label::Version.format_version(2, "0.3.0"), "버전 0.3.0");
        assert_eq!(
            Label::Available.format_version(1, "0.4.0"),
            "La version 0.4.0 est disponible."
        );
        assert_eq!(Label::Demo.text(99), "Demo");
        assert_eq!(
            NOTES
                .sections
                .iter()
                .map(|section| section.label)
                .collect::<Vec<_>>(),
            [Label::NewFeatures, Label::BugFixes, Label::Changes]
        );
        assert!(
            NOTES
                .sections
                .iter()
                .all(|section| !section.lines.is_empty())
        );
        assert!(NOTES.summary.text(0).contains("Sample"));
        assert!(
            Error::InstallDisabled
                .message(0)
                .contains("No update will be installed")
        );
        assert!(Error::AckFailed.message(1).contains("nouveautés"));
    }
}
