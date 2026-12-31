//! Settings' native Discord Rich Presence contract, for the Rune demo only.
//! The preference never enables communication. No Discord client, IPC peer,
//! OS process, match data, watchdog, clock, file, or publication exists here.
//! The UI exposes one switch and must show Label::PreviewNotice beside it.

use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const NATIVE_COMMAND: &str = "discord_presence";
// This is the shipped PUBLIC identifier from electron/discordPresence.ts, not
// a token. It is only data here, never a connection target or UI field.
const DEFAULT_APPLICATION_ID: &str = "1549634813756178503";
const STATUS: &str = "preview";
const NOTICE: &str = "Preview only. Demo matches are never shared to Discord.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ApplicationId {
    bytes: [u8; 20],
    len: usize,
}

impl ApplicationId {
    pub fn parse(raw: &str) -> Option<Self> {
        // Do not process arbitrarily large padding even on an in-memory demo
        // request. Electron's persisted config has the same 4096-byte cap.
        if raw.len() > 4096 {
            return None;
        }
        let digits = raw.trim_matches(|c| {
            matches!(
                c,
                '\u{0009}'..='\u{000D}' | ' ' | '\u{00A0}' | '\u{1680}'
                    | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}'
                    | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
            )
        });
        if !digits.is_empty()
            && (!(17..=20).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let mut bytes = [0; 20];
        let len = digits.len();
        bytes[..len].copy_from_slice(digits.as_bytes());
        Some(Self { bytes, len })
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).expect("validated ASCII ID")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    enabled: Option<bool>,
    application_id: Option<ApplicationId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Read,
    Write(Change),
}

fn supplied_object(
    payload: Option<&Value>,
) -> Result<Option<&serde_json::Map<String, Value>>, Error> {
    match payload {
        // The native Electron dispatcher applies payload ?? {} before handle.
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(obj)) if obj.is_empty() => Ok(None),
        Some(Value::Object(obj)) => Ok(Some(obj)),
        _ => Err(Error::InvalidPayload),
    }
}

impl Request {
    pub const fn set_enabled(enabled: bool) -> Self {
        Self::Write(Change {
            enabled: Some(enabled),
            application_id: None,
        })
    }

    pub fn parse(payload: Option<&Value>) -> Result<Self, Error> {
        let Some(obj) = supplied_object(payload)? else {
            return Ok(Self::Read);
        };
        if obj.len() > 2
            || obj
                .keys()
                .any(|key| !matches!(key.as_str(), "enabled" | "applicationId"))
        {
            return Err(Error::InvalidPayload);
        }
        let enabled = obj
            .get("enabled")
            .map(|enabled| enabled.as_bool().ok_or(Error::InvalidEnabled))
            .transpose()?;
        let application_id = obj
            .get("applicationId")
            .map(|id| {
                id.as_str()
                    .and_then(ApplicationId::parse)
                    .ok_or(Error::InvalidApplicationId)
            })
            .transpose()?;
        Ok(Self::Write(Change {
            enabled,
            application_id,
        }))
    }

    pub fn payload(self) -> Value {
        let mut payload = serde_json::Map::new();
        if let Self::Write(change) = self {
            if let Some(enabled) = change.enabled {
                payload.insert("enabled".into(), json!(enabled));
            }
            if let Some(id) = change.application_id {
                payload.insert("applicationId".into(), json!(id.as_str()));
            }
        }
        Value::Object(payload)
    }

    fn matches(self, state: State) -> bool {
        match self {
            Self::Read => true,
            Self::Write(change) => {
                change.enabled.is_none_or(|value| state.enabled == value)
                    && change
                        .application_id
                        .is_none_or(|id| state.application_id == id)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub enabled: bool,
    application_id: ApplicationId,
}

impl Default for State {
    fn default() -> Self {
        Self {
            enabled: true,
            application_id: ApplicationId::parse(DEFAULT_APPLICATION_ID)
                .expect("shipped public ID"),
        }
    }
}

impl State {
    pub const fn status(self) -> &'static str {
        STATUS
    }
    pub const fn detail(self) -> &'static str {
        NOTICE
    }

    pub fn to_wire(self) -> Value {
        json!({
            "enabled": self.enabled,
            "applicationId": self.application_id.as_str(),
            "status": self.status(),
            "detail": self.detail(),
        })
    }

    /// Reject a real connected/connecting status, arbitrary status text, and
    /// any activity-bearing envelope in a demo view. The switch uses enabled.
    pub fn project(reply: &Value) -> Result<Self, Error> {
        let obj = reply.as_object().ok_or(Error::InvalidReply)?;
        if obj.len() != 4
            || reply["status"].as_str() != Some(STATUS)
            || reply["detail"].as_str() != Some(NOTICE)
        {
            return Err(Error::InvalidReply);
        }
        let enabled = reply["enabled"].as_bool().ok_or(Error::InvalidReply)?;
        let id = reply["applicationId"].as_str().ok_or(Error::InvalidReply)?;
        let application_id = ApplicationId::parse(id).ok_or(Error::InvalidReply)?;
        if application_id.as_str() != id {
            return Err(Error::InvalidReply);
        }
        Ok(Self {
            enabled,
            application_id,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidPayload,
    InvalidEnabled,
    InvalidApplicationId,
    Locked,
    InvalidReply,
    LoadFailed,
    SaveFailed,
    Cancelled,
}

impl Error {
    pub fn message(self, language: usize) -> &'static str {
        match self {
            Self::InvalidPayload => "Invalid Discord preferences",
            Self::InvalidEnabled => "Invalid Discord preference",
            Self::InvalidApplicationId => {
                "Use the public Discord Application ID: 17–20 digits, not a token or secret."
            }
            Self::Locked => "Unlock Peaks to change Discord preferences",
            Self::InvalidReply | Self::LoadFailed => Label::LoadError.text(language),
            Self::SaveFailed => Label::SaveError.text(language),
            Self::Cancelled => "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Outcome {
    #[default]
    Apply,
    Fail,
    Cancelled,
}

#[derive(Default)]
pub(crate) struct Fixture {
    state: State,
    unlocked: bool,
}

impl Fixture {
    pub const fn state(&self) -> State {
        self.state
    }

    /// Call from a trusted native lock/unlock transition. Neither activity
    /// samples nor a request payload may act as that authority.
    pub fn set_unlocked(&mut self, unlocked: bool) {
        self.unlocked = unlocked;
    }

    pub const fn can_refresh_activity(&self) -> bool {
        false
    }

    pub fn invoke(&mut self, payload: Option<&Value>) -> Result<State, Error> {
        self.invoke_with(payload, Outcome::Apply)
    }

    pub fn invoke_with(
        &mut self,
        payload: Option<&Value>,
        outcome: Outcome,
    ) -> Result<State, Error> {
        // Electron validates object shape first, then the write lock gate,
        // then individual keys/types. Read-only calls are allowed when locked.
        if supplied_object(payload)?.is_some() && !self.unlocked {
            return Err(Error::Locked);
        }
        let request = Request::parse(payload)?;
        match outcome {
            Outcome::Cancelled => return Err(Error::Cancelled),
            Outcome::Fail if request == Request::Read => return Err(Error::LoadFailed),
            // The real handler avoids a write when nothing changed.
            Outcome::Fail if request.matches(self.state) => return Ok(self.state),
            Outcome::Fail => return Err(Error::SaveFailed),
            Outcome::Apply => {}
        }
        if let Request::Write(change) = request {
            if let Some(enabled) = change.enabled {
                self.state.enabled = enabled;
            }
            if let Some(id) = change.application_id {
                self.state.application_id = id;
            }
        }
        Ok(self.state)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Label {
    Discord,
    Share,
    Description,
    PreviewNotice,
    LoadError,
    RetryManually,
    SaveError,
}

impl Label {
    pub fn text(self, language: usize) -> &'static str {
        let strings = match self {
            Self::Discord => ["Discord", "Discord", "Discord"],
            Self::Share => [
                "Share Discord activity",
                "Partage de l’activité Discord",
                "Discord 활동 공유",
            ],
            Self::Description => [
                "Show your game activity on your Discord profile.",
                "Affiche votre activité de jeu sur votre profil Discord.",
                "Discord 프로필에 게임 활동을 표시해요.",
            ],
            Self::PreviewNotice => [
                NOTICE,
                "Aperçu uniquement. Les parties de démo ne sont jamais partagées sur Discord.",
                "미리 보기 전용이에요. 데모 경기는 Discord에 공유되지 않아요.",
            ],
            Self::LoadError => [
                "Could not load this preference. Retrying.",
                "Impossible de charger ce réglage. Nouvelle tentative en cours.",
                "설정을 불러오지 못했어요. 다시 시도 중이에요.",
            ],
            Self::RetryManually => [
                "Could not load this preference. Reopen Settings to retry.",
                "Impossible de charger ce réglage. Rouvre les paramètres pour réessayer.",
                "설정을 불러오지 못했어요. 설정 화면을 다시 여세요.",
            ],
            Self::SaveError => [
                "Could not save this preference. Please try again.",
                "Impossible d’enregistrer ce réglage. Réessaie.",
                "설정을 저장하지 못했어요. 다시 시도하세요.",
            ],
        };
        strings.get(language).copied().unwrap_or(strings[0])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiError {
    Load,
    Save,
}

impl UiError {
    pub fn label(self, language: usize) -> &'static str {
        match self {
            Self::Load => Label::RetryManually.text(language),
            Self::Save => Label::SaveError.text(language),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ticket {
    serial: u64,
    pub request: Request,
}

impl Ticket {
    fn new(request: Request) -> Option<Self> {
        // A ticket cannot acknowledge a different instance after remount.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let mut serial = COUNTER.load(Ordering::Relaxed);
        loop {
            let next = serial.checked_add(1)?;
            match COUNTER.compare_exchange_weak(serial, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => {
                    return Some(Self {
                        serial: next,
                        request,
                    });
                }
                Err(current) => serial = current,
            }
        }
    }
}

/// One acknowledged switch. No renderer poll/task: the pure native fixture
/// has no independent updater. Retry reads explicitly after a failure.
#[derive(Default)]
pub(crate) struct Controls {
    state: Option<State>,
    flight: Option<Ticket>,
    error: Option<UiError>,
}

impl Controls {
    pub fn begin(&mut self, request: Request) -> Option<Ticket> {
        if self.flight.is_some() || (request != Request::Read && self.state.is_none()) {
            return None;
        }
        let ticket = Ticket::new(request)?;
        self.flight = Some(ticket);
        self.error = None;
        Some(ticket)
    }

    pub fn complete(&mut self, ticket: Ticket, outcome: Result<State, Error>) -> bool {
        if self.flight != Some(ticket) {
            return false;
        }
        self.flight = None;
        match outcome {
            Ok(state) if ticket.request.matches(state) => self.state = Some(state),
            Err(Error::Cancelled) => {}
            _ => {
                self.error = Some(if ticket.request == Request::Read {
                    UiError::Load
                } else {
                    UiError::Save
                })
            }
        }
        true
    }

    pub fn cancel(&mut self) {
        self.flight = None;
        self.error = None;
    }

    pub fn reset(&mut self) {
        self.cancel();
        self.state = None;
    }

    pub const fn pending(&self) -> Option<Ticket> {
        self.flight
    }

    pub const fn is_pending(&self) -> bool {
        self.flight.is_some()
    }
    pub const fn error(&self) -> Option<UiError> {
        self.error
    }
    pub const fn state(&self) -> Option<State> {
        self.state
    }
    pub fn value(&self) -> bool {
        self.state.is_some_and(|s| s.enabled)
    }
    pub const fn is_disabled(&self) -> bool {
        self.state.is_none() || self.is_pending()
    }
    pub const fn is_loading(&self) -> bool {
        matches!(
            self.flight,
            Some(Ticket {
                request: Request::Write(_),
                ..
            })
        ) || (self.state.is_none() && self.error.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_wire_is_exact_with_safe_status_even_when_disabled() {
        let mut fixture = Fixture::default();
        assert_eq!(NATIVE_COMMAND, "discord_presence");
        let initial = fixture.invoke(None).unwrap();
        assert_eq!(initial, fixture.state());
        assert_eq!(
            initial.to_wire(),
            json!({
                "enabled": true, "applicationId": DEFAULT_APPLICATION_ID,
                "status": STATUS, "detail": NOTICE
            })
        );
        assert_eq!(State::project(&initial.to_wire()), Ok(initial));
        assert_eq!(fixture.invoke(Some(&Value::Null)), Ok(initial));
        assert_eq!(fixture.invoke(Some(&json!({}))), Ok(initial));
        fixture.set_unlocked(true);
        assert_eq!(
            Request::set_enabled(false).payload(),
            json!({"enabled":false})
        );
        let off = fixture
            .invoke(Some(&Request::set_enabled(false).payload()))
            .unwrap();
        assert!(!off.enabled);
        assert_eq!(off.status(), "preview");
        assert_eq!(off.detail(), NOTICE);
        assert!(!fixture.can_refresh_activity());
        fixture.set_unlocked(false);
        assert_eq!(fixture.invoke(None), Ok(off));
        // A new fixture receives default memory-only state.
        assert!(Fixture::default().state().enabled);
    }

    #[test]
    fn accepts_only_known_public_fields_and_updates_atomically() {
        let mut fixture = Fixture::default();
        fixture.set_unlocked(true);
        let before = fixture.state();
        assert_eq!(
            fixture.invoke(Some(
                &json!({"enabled":false,"applicationId":"not-a-public-id"})
            )),
            Err(Error::InvalidApplicationId),
        );
        assert_eq!(fixture.state(), before);
        for bad in [
            json!({"details":"match"}),
            json!({"activity":{"state":"external"}}),
            json!({"peer":"local"}),
            json!({"locked":false}),
            json!({"token":"secret"}),
            json!([]),
            json!(""),
        ] {
            assert_eq!(fixture.invoke(Some(&bad)), Err(Error::InvalidPayload));
        }
        for bad in [
            json!({"enabled":"true"}),
            json!({"enabled":null}),
            json!({"enabled":1}),
        ] {
            assert_eq!(fixture.invoke(Some(&bad)), Err(Error::InvalidEnabled));
        }
        let request = Request::parse(Some(&json!({
            "enabled":false,"applicationId":"\u{feff} 00000000000000000\t"
        })))
        .unwrap();
        assert_eq!(
            request.payload(),
            json!({"enabled":false,"applicationId":"00000000000000000"})
        );
        let changed = fixture.invoke(Some(&request.payload())).unwrap();
        assert_eq!(changed.to_wire()["applicationId"], "00000000000000000");
        assert!(!changed.enabled);
        assert_eq!(fixture.invoke(Some(&request.payload())), Ok(changed));
        let cleared = fixture
            .invoke(Some(&json!({"applicationId":"  "})))
            .unwrap();
        assert_eq!(cleared.to_wire()["applicationId"], "");
        assert_eq!(cleared.status(), "preview");
        assert!(!fixture.can_refresh_activity());
    }

    #[test]
    fn application_id_keeps_ascii_digits_and_trim_semantics_bounded() {
        for good in [
            "",
            " ",
            "00000000000000000",
            "00000000000000000000",
            "\u{00a0}00000000000000000\r\n",
        ] {
            assert!(ApplicationId::parse(good).is_some());
        }
        for bad in [
            "0000000000000000",
            "000000000000000000000",
            "0000000000000000٢",
            "+00000000000000000",
            "\u{0085}00000000000000000",
        ] {
            assert_eq!(ApplicationId::parse(bad), None);
        }
        assert_eq!(ApplicationId::parse(&" ".repeat(4097)), None);
        assert!(
            Error::InvalidApplicationId
                .message(0)
                .contains("17–20 digits")
        );
    }

    #[test]
    fn lock_order_and_cancel_failure_do_not_mutate() {
        let mut fixture = Fixture::default();
        let initial = fixture.state();
        assert_eq!(
            fixture.invoke(Some(&json!("no member"))),
            Err(Error::InvalidPayload)
        );
        assert_eq!(
            fixture.invoke(Some(&json!({"peer":"no"}))),
            Err(Error::Locked)
        );
        assert_eq!(
            fixture.invoke(Some(&Request::set_enabled(true).payload())),
            Err(Error::Locked)
        );
        assert_eq!(
            fixture.invoke_with(None, Outcome::Fail),
            Err(Error::LoadFailed)
        );
        fixture.set_unlocked(true);
        assert_eq!(
            fixture.invoke_with(Some(&Request::set_enabled(true).payload()), Outcome::Fail),
            Ok(initial),
        );
        let payload = Request::set_enabled(false).payload();
        assert_eq!(
            fixture.invoke_with(Some(&payload), Outcome::Fail),
            Err(Error::SaveFailed)
        );
        assert_eq!(
            fixture.invoke_with(Some(&payload), Outcome::Cancelled),
            Err(Error::Cancelled)
        );
        assert_eq!(fixture.state(), initial);
        assert!(fixture.invoke(Some(&payload)).is_ok());
    }

    #[test]
    fn cannot_project_real_remote_or_activity_state() {
        let good = State::default().to_wire();
        for (key, value) in [
            ("status", json!("connected")),
            ("detail", json!("private path")),
            ("applicationId", json!(" ")),
            ("enabled", json!(1)),
            ("activity", json!({"state":"never"})),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert_eq!(State::project(&bad), Err(Error::InvalidReply));
        }
        assert_eq!(
            State::project(&json!({"enabled":true})),
            Err(Error::InvalidReply)
        );
    }

    #[test]
    fn one_switch_ack_only_supports_retry_and_mismatched_response() {
        let mut controls = Controls::default();
        let mut host = Fixture::default();
        host.set_unlocked(true);
        assert!(controls.state().is_none());
        assert!(controls.is_disabled() && controls.is_loading());
        assert!(!controls.value());
        assert!(controls.begin(Request::set_enabled(true)).is_none());
        let read = controls.begin(Request::Read).unwrap();
        assert!(controls.complete(read, host.invoke_with(None, Outcome::Fail)));
        assert_eq!(controls.error(), Some(UiError::Load));
        assert!(controls.is_disabled() && !controls.is_loading());
        let retry = controls.begin(Request::Read).unwrap();
        assert!(controls.complete(retry, host.invoke(None)));
        assert!(!controls.is_disabled() && controls.value());
        let write = controls.begin(Request::set_enabled(false)).unwrap();
        assert!(controls.value());
        assert!(controls.is_disabled() && controls.is_pending() && controls.is_loading());
        assert!(controls.begin(Request::Read).is_none());
        assert!(controls.complete(write, Ok(host.state())));
        assert_eq!(controls.error(), Some(UiError::Save));
        assert!(controls.value());
        let write = controls.begin(Request::set_enabled(false)).unwrap();
        assert!(controls.complete(write, host.invoke(Some(&write.request.payload()))));
        assert!(!controls.value());
        assert!(!controls.is_pending() && controls.error().is_none());
    }

    #[test]
    fn late_or_foreign_ack_ignored_and_reopen_issues_a_fresh_read() {
        let mut host = Fixture::default();
        host.set_unlocked(true);
        let mut first = Controls::default();
        let r = first.begin(Request::Read).unwrap();
        assert!(first.complete(r, host.invoke(None)));
        let write = first.begin(Request::set_enabled(false)).unwrap();
        let saved = host.invoke(Some(&write.request.payload()));
        first.cancel();
        let mut next = Controls::default();
        let r = next.begin(Request::Read).unwrap();
        assert!(!next.complete(write, saved));
        assert!(!first.complete(write, saved));
        assert!(first.value());
        assert!(next.complete(r, host.invoke(None)));
        assert!(!next.value());
        next.reset();
        assert!(next.state().is_none());
        assert!(next.is_disabled());
    }

    #[test]
    fn match_renderer_strings_without_claiming_activity_is_shared() {
        assert_eq!(Label::Discord.text(0), "Discord");
        assert_eq!(Label::Share.text(1), "Partage de l’activité Discord");
        assert_eq!(Label::Share.text(2), "Discord 활동 공유");
        assert_eq!(
            Label::Description.text(0),
            "Show your game activity on your Discord profile."
        );
        assert_eq!(Label::PreviewNotice.text(100), NOTICE);
        assert!(UiError::Load.label(1).contains("Impossible de charger"));
        assert!(UiError::Save.label(1).contains("Impossible d’enregistrer"));
    }
}
