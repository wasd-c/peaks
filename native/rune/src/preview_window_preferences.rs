//! Synthetic Windows preference authority and UI acknowledgements.
//! Native window_behavior only; never send it over the Python bridge,
//! persist a profile, register startup, or operate the tray from this module.

use serde_json::{Value, json};

pub(crate) const NATIVE_COMMAND: &str = "window_behavior";
const TITLE: [&str; 3] = ["Startup & window", "Démarrage et fenêtre", "시작 및 창"];

fn localized(locales: [&'static str; 3], language: usize) -> &'static str {
    locales.get(language).copied().unwrap_or(locales[0])
}

pub(crate) fn title(language: usize) -> &'static str {
    localized(TITLE, language)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    StartAtLogin,
    StartMinimized,
    MinimizeOnClose,
}

impl Key {
    pub const ALL: [Self; 3] = [
        Self::StartAtLogin,
        Self::StartMinimized,
        Self::MinimizeOnClose,
    ];

    pub const fn wire(self) -> &'static str {
        match self {
            Self::StartAtLogin => "startAtLogin",
            Self::StartMinimized => "startMinimized",
            Self::MinimizeOnClose => "minimizeOnClose",
        }
    }

    pub fn label(self, language: usize) -> &'static str {
        localized(
            match self {
                Self::StartAtLogin => [
                    "Start with the computer",
                    "Lancer au démarrage de l’ordinateur",
                    "컴퓨터를 시작할 때 실행",
                ],
                Self::StartMinimized => [
                    "Start minimized",
                    "Démarrer en mode réduit",
                    "최소화 상태로 시작",
                ],
                Self::MinimizeOnClose => [
                    "Minimize on close",
                    "Réduire à la fermeture",
                    "창을 닫을 때 최소화",
                ],
            },
            language,
        )
    }

    pub fn description(self, language: usize) -> Option<&'static str> {
        Some(localized(
            match self {
                Self::StartAtLogin => return None,
                Self::StartMinimized => [
                    "Open in the system tray at sign-in.",
                    "L’application s’ouvre dans la zone de notification à l’ouverture de session.",
                    "로그인할 때 시스템 트레이에서 실행합니다.",
                ],
                Self::MinimizeOnClose => [
                    "Keep running in the system tray when the window closes.",
                    "L’application reste active dans la zone de notification après la fermeture de la fenêtre.",
                    "창을 닫아도 시스템 트레이에서 계속 실행합니다.",
                ],
            },
            language,
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Read,
    Set(Key, bool),
}

impl Request {
    /// Match Electron: absent or {} is a read. Null is not absent, and a
    /// write contains exactly one known key with a real boolean.
    pub fn parse(payload: Option<&Value>) -> Result<Self, Error> {
        let Some(payload) = payload else {
            return Ok(Self::Read);
        };
        let settings = payload.as_object().ok_or(Error::InvalidPayload)?;
        match settings.len() {
            0 => Ok(Self::Read),
            1 => {
                let (name, value) = settings.iter().next().expect("single setting");
                let key = Key::ALL
                    .into_iter()
                    .find(|k| k.wire() == name)
                    .ok_or(Error::InvalidPayload)?;
                let value = value.as_bool().ok_or(Error::InvalidPayload)?;
                Ok(Self::Set(key, value))
            }
            _ => Err(Error::InvalidPayload),
        }
    }

    pub fn payload(self) -> Value {
        match self {
            Self::Read => json!({}),
            Self::Set(key, value) => json!({key.wire(): value}),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub startup_available: bool,
    pub start_at_login: bool,
    pub start_minimized: bool,
    pub minimize_on_close: bool,
}

impl State {
    pub const fn value(self, key: Key) -> bool {
        match key {
            Key::StartAtLogin => self.start_at_login,
            Key::StartMinimized => self.start_minimized,
            Key::MinimizeOnClose => self.minimize_on_close,
        }
    }

    pub const fn shown(self, key: Key) -> bool {
        match key {
            Key::StartAtLogin => self.startup_available,
            Key::StartMinimized => self.startup_available && self.start_at_login,
            Key::MinimizeOnClose => true,
        }
    }

    pub fn to_wire(self) -> Value {
        json!({
            "startupAvailable": self.startup_available,
            "startAtLogin": self.start_at_login,
            "startMinimized": self.start_minimized,
            "minimizeOnClose": self.minimize_on_close,
        })
    }

    pub fn project(reply: &Value) -> Result<Self, Error> {
        let flag = |key| {
            reply
                .get(key)
                .and_then(Value::as_bool)
                .ok_or(Error::InvalidReply)
        };
        let projected = Self {
            startup_available: flag("startupAvailable")?,
            start_at_login: flag("startAtLogin")?,
            start_minimized: flag("startMinimized")?,
            minimize_on_close: flag("minimizeOnClose")?,
        };
        if !projected.startup_available && projected.start_at_login {
            return Err(Error::InvalidReply);
        }
        Ok(projected)
    }

    /// The persisted shape never contains login-item capability or status.
    /// Returned only for compatibility tests; this module never writes it.
    pub fn saved_options(self) -> Value {
        json!({"startMinimized":self.start_minimized,"minimizeOnClose":self.minimize_on_close})
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidPayload,
    StartupUnavailable,
    LoginNotApplied,
    LoadFailed,
    SaveFailed,
    InvalidReply,
    Cancelled,
}

impl Error {
    /// Stable host messages, never a payload, file path, or raw native error.
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidPayload => "Choose a valid window behavior",
            Self::StartupUnavailable => "Startup settings are unavailable",
            Self::LoginNotApplied => "Could not update the login item",
            Self::LoadFailed | Self::InvalidReply => "Could not load window behavior",
            Self::SaveFailed => "Could not save window behavior",
            Self::Cancelled => "Window preference request cancelled",
        }
    }
}

/// Optional failure injection for the fake native authority only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Outcome {
    #[default]
    Apply,
    Fail,
    Cancelled,
    /// Simulate settings re-read not matching a requested login-item change.
    LoginUnchanged,
}

pub(crate) struct Fixture {
    state: State,
}

impl Fixture {
    /// The caller sets capability explicitly; no OS is consulted.
    pub fn new(startup_available: bool) -> Self {
        Self::from_saved(startup_available, false, None)
    }

    /// Simulated prior data: defaults per field to true; login status comes
    /// from a separate authority, never the saved JSON.
    pub fn from_saved(
        startup_available: bool,
        verified_start_at_login: bool,
        saved: Option<&Value>,
    ) -> Self {
        let read = |key| {
            saved
                .and_then(|v| v.get(key))
                .and_then(Value::as_bool)
                .unwrap_or(true)
        };
        Self {
            state: State {
                startup_available,
                start_at_login: startup_available && verified_start_at_login,
                start_minimized: read("startMinimized"),
                minimize_on_close: read("minimizeOnClose"),
            },
        }
    }

    pub fn invoke(&mut self, payload: Option<&Value>) -> Result<State, Error> {
        self.invoke_with(payload, Outcome::Apply)
    }

    pub fn invoke_with(
        &mut self,
        payload: Option<&Value>,
        outcome: Outcome,
    ) -> Result<State, Error> {
        let request = Request::parse(payload)?;
        if matches!(request, Request::Set(Key::StartAtLogin, _)) && !self.state.startup_available {
            return Err(Error::StartupUnavailable);
        }
        match outcome {
            Outcome::Cancelled => return Err(Error::Cancelled),
            Outcome::Fail => {
                return Err(if request == Request::Read {
                    Error::LoadFailed
                } else {
                    Error::SaveFailed
                });
            }
            _ => {}
        }

        match request {
            Request::Read => {}
            Request::Set(Key::StartAtLogin, wanted) => {
                if outcome != Outcome::LoginUnchanged {
                    self.state.start_at_login = wanted;
                }
                if self.state.start_at_login != wanted {
                    return Err(Error::LoginNotApplied);
                }
            }
            Request::Set(Key::StartMinimized, wanted) => self.state.start_minimized = wanted,
            Request::Set(Key::MinimizeOnClose, wanted) => self.state.minimize_on_close = wanted,
        }
        Ok(self.state)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiError {
    Load,
    Save,
}

impl UiError {
    pub fn label(self, language: usize) -> &'static str {
        localized(
            match self {
                Self::Load => [
                    "Could not load this preference. Reopen Settings to retry.",
                    "Impossible de charger ce réglage. Rouvre les paramètres pour réessayer.",
                    "설정을 불러오지 못했어요. 설정 화면을 다시 여세요.",
                ],
                Self::Save => [
                    "Could not save window preference. Try again.",
                    "Impossible d’enregistrer ce réglage. Réessaie.",
                    "창 설정을 저장하지 못했습니다. 다시 시도하세요.",
                ],
            },
            language,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ticket {
    serial: u64,
    pub request: Request,
}

/// A view's last confirmed reply plus one bounded request. When leaving a
/// page, cancel the ticket; if its write reached the host already, only a new
/// read can discover its effect. No optimistic toggle or late UI restoration.
#[derive(Default)]
pub(crate) struct Controls {
    state: Option<State>,
    flight: Option<Ticket>,
    error: Option<UiError>,
    serial: u64,
}

impl Controls {
    pub fn begin(&mut self, request: Request) -> Option<Ticket> {
        if self.flight.is_some() || matches!(request, Request::Set(key, _) if self.is_disabled(key))
        {
            return None;
        }
        self.serial = self.serial.checked_add(1)?;
        let ticket = Ticket {
            serial: self.serial,
            request,
        };
        self.flight = Some(ticket);
        self.error = None;
        Some(ticket)
    }

    /// False means stale/unmounted. A displayed value changes only after
    /// a legitimate, matching reply from the native authority.
    pub fn complete(&mut self, ticket: Ticket, outcome: Result<State, Error>) -> bool {
        if self.flight != Some(ticket) {
            return false;
        }
        self.flight = None;
        let error = if ticket.request == Request::Read {
            UiError::Load
        } else {
            UiError::Save
        };
        match outcome {
            Ok(state) if !state.startup_available && state.start_at_login => {
                self.error = Some(error);
            }
            Ok(state) if matches!(ticket.request, Request::Set(key, wanted) if state.value(key) != wanted) =>
            {
                self.error = Some(error);
            }
            Ok(state) => self.state = Some(state),
            Err(Error::Cancelled) => {}
            Err(_) => self.error = Some(error),
        }
        true
    }

    pub fn cancel(&mut self) {
        self.flight = None;
        self.error = None;
    }

    pub const fn state(&self) -> Option<State> {
        self.state
    }

    pub fn pending(&self) -> Option<Request> {
        self.flight.map(|ticket| ticket.request)
    }

    pub const fn is_pending(&self) -> bool {
        self.flight.is_some()
    }

    pub const fn error(&self) -> Option<UiError> {
        self.error
    }

    pub fn shown(&self, key: Key) -> bool {
        self.state
            .map_or(key == Key::MinimizeOnClose, |s| s.shown(key))
    }

    pub fn value(&self, key: Key) -> bool {
        self.state
            .map_or(key != Key::StartAtLogin, |s| s.value(key))
    }

    pub fn is_disabled(&self, key: Key) -> bool {
        !self.shown(key) || self.state.is_none() || self.is_pending()
    }

    pub fn is_loading(&self, key: Key) -> bool {
        matches!(self.pending(), Some(Request::Set(pending, _)) if pending == key)
            || (self.state.is_none() && self.error.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_wire_accepts_only_absence_empty_or_one_boolean_preference() {
        assert_eq!(NATIVE_COMMAND, "window_behavior");
        assert_eq!(Request::parse(None), Ok(Request::Read));
        assert_eq!(
            Request::parse(Some(&Request::Read.payload())),
            Ok(Request::Read)
        );
        for key in Key::ALL {
            for value in [true, false] {
                let request = Request::Set(key, value);
                assert_eq!(request.payload(), json!({key.wire(): value}));
                assert_eq!(Request::parse(Some(&request.payload())), Ok(request));
            }
        }
        for invalid in [
            json!(null),
            json!([]),
            json!(false),
            json!("read"),
            json!({"path":"other.exe"}),
            json!({"minimizeOnClose": "false"}),
            json!({"startAtLogin": true, "startMinimized": true}),
            json!({"startupAvailable": true}),
        ] {
            assert_eq!(Request::parse(Some(&invalid)), Err(Error::InvalidPayload));
        }
        assert_eq!(
            Error::InvalidPayload.message(),
            "Choose a valid window behavior"
        );
    }

    #[test]
    fn migration_defaults_per_field_and_does_not_restore_login_from_json() {
        let mut fixture = Fixture::from_saved(
            true,
            false,
            Some(&json!({"minimizeOnClose":false,"startMinimized":"broken","startAtLogin":true})),
        );
        let state = fixture.invoke(None).unwrap();
        assert_eq!(
            state.to_wire(),
            json!({
                "startupAvailable":true,"startAtLogin":false,"startMinimized":true,"minimizeOnClose":false,
            })
        );
        assert_eq!(
            state.saved_options(),
            json!({"startMinimized":true,"minimizeOnClose":false})
        );
        assert_eq!(State::project(&state.to_wire()), Ok(state));
        let state = Fixture::from_saved(true, true, Some(&json!(null)))
            .invoke(None)
            .unwrap();
        assert!(state.start_minimized && state.start_at_login && state.minimize_on_close);
    }

    #[test]
    fn unsupported_startup_stays_hidden_and_login_writes_fail() {
        let mut fixture = Fixture::new(false);
        let state = fixture.invoke(None).unwrap();
        assert!(!state.shown(Key::StartAtLogin) && !state.shown(Key::StartMinimized));
        assert!(state.shown(Key::MinimizeOnClose));
        assert_eq!(
            fixture.invoke(Some(&Request::Set(Key::StartAtLogin, true).payload())),
            Err(Error::StartupUnavailable)
        );
        assert!(
            !fixture
                .invoke(Some(&Request::Set(Key::MinimizeOnClose, false).payload()))
                .unwrap()
                .minimize_on_close
        );
        let mut invalid = state.to_wire();
        invalid["startAtLogin"] = json!(true);
        assert_eq!(State::project(&invalid), Err(Error::InvalidReply));
    }

    #[test]
    fn login_is_only_committed_after_verification_and_does_not_change_subsetting() {
        let mut fixture = Fixture::new(true);
        let minimize = Request::Set(Key::StartMinimized, false).payload();
        let login = Request::Set(Key::StartAtLogin, true).payload();
        assert!(!fixture.invoke(Some(&minimize)).unwrap().start_minimized);
        assert_eq!(
            fixture.invoke_with(Some(&login), Outcome::LoginUnchanged),
            Err(Error::LoginNotApplied)
        );
        assert!(!fixture.invoke(None).unwrap().start_at_login);
        let state = fixture.invoke(Some(&login)).unwrap();
        assert!(state.shown(Key::StartMinimized) && !state.start_minimized);
        let off = Request::Set(Key::StartAtLogin, false).payload();
        let state = fixture.invoke(Some(&off)).unwrap();
        assert!(!state.shown(Key::StartMinimized) && !state.start_minimized);
    }

    fn load(fixture: &mut Fixture, controls: &mut Controls) {
        let load = controls.begin(Request::Read).unwrap();
        assert!(controls.complete(load, fixture.invoke(Some(&load.request.payload()))));
    }

    #[test]
    fn view_value_changes_only_on_ack_and_only_one_update_is_in_flight() {
        let mut fixture = Fixture::new(true);
        let mut controls = Controls::default();
        assert!(controls.shown(Key::MinimizeOnClose));
        assert!(
            controls.is_loading(Key::MinimizeOnClose) && controls.is_disabled(Key::MinimizeOnClose)
        );
        assert!(
            controls
                .begin(Request::Set(Key::MinimizeOnClose, false))
                .is_none()
        );
        load(&mut fixture, &mut controls);
        assert_eq!(controls.state(), Some(fixture.invoke(None).unwrap()));
        assert!(controls.shown(Key::StartAtLogin) && !controls.shown(Key::StartMinimized));
        let save = controls
            .begin(Request::Set(Key::StartAtLogin, true))
            .unwrap();
        assert!(controls.is_pending() && controls.is_loading(Key::StartAtLogin));
        assert!(
            controls.is_disabled(Key::MinimizeOnClose) && controls.begin(Request::Read).is_none()
        );
        assert!(!controls.value(Key::StartAtLogin) && !controls.shown(Key::StartMinimized));
        assert!(controls.complete(save, fixture.invoke(Some(&save.request.payload()))));
        assert!(controls.value(Key::StartAtLogin) && controls.shown(Key::StartMinimized));
    }

    #[test]
    fn load_and_save_failures_use_fixed_local_labels_and_can_retry() {
        let mut fixture = Fixture::new(true);
        let mut controls = Controls::default();
        let load_ticket = controls.begin(Request::Read).unwrap();
        assert!(controls.complete(load_ticket, fixture.invoke_with(None, Outcome::Fail)));
        assert_eq!(controls.error(), Some(UiError::Load));
        assert!(!controls.is_loading(Key::MinimizeOnClose));
        load(&mut fixture, &mut controls);
        let toggle = Request::Set(Key::MinimizeOnClose, false);
        let save = controls.begin(toggle).unwrap();
        assert!(controls.complete(
            save,
            fixture.invoke_with(Some(&toggle.payload()), Outcome::Fail)
        ));
        assert!(controls.value(Key::MinimizeOnClose));
        assert_eq!(controls.error(), Some(UiError::Save));
        assert!(controls.error().unwrap().label(1).contains("ce réglage"));
        let retry = controls.begin(toggle).unwrap();
        assert!(controls.complete(retry, fixture.invoke(Some(&toggle.payload()))));
        assert!(!controls.value(Key::MinimizeOnClose) && controls.error().is_none());
    }

    #[test]
    fn cancel_ignores_late_ack_and_a_fresh_read_adopts_the_authority() {
        let mut fixture = Fixture::new(true);
        let mut controls = Controls::default();
        load(&mut fixture, &mut controls);
        let save = controls
            .begin(Request::Set(Key::StartAtLogin, true))
            .unwrap();
        assert_eq!(controls.pending(), Some(save.request));
        controls.cancel();
        let already_written = fixture.invoke(Some(&save.request.payload()));
        assert!(!controls.complete(save, already_written));
        assert!(!controls.value(Key::StartAtLogin));
        load(&mut fixture, &mut controls);
        assert!(controls.value(Key::StartAtLogin));
        let save = controls
            .begin(Request::Set(Key::StartAtLogin, false))
            .unwrap();
        assert!(controls.complete(
            save,
            fixture.invoke_with(Some(&save.request.payload()), Outcome::Cancelled)
        ));
        assert!(controls.value(Key::StartAtLogin) && controls.error().is_none());
    }

    #[test]
    fn mismatched_ack_never_overwrites_confirmed_flags() {
        let mut fixture = Fixture::new(true);
        let mut controls = Controls::default();
        load(&mut fixture, &mut controls);
        let ticket = controls
            .begin(Request::Set(Key::StartAtLogin, true))
            .unwrap();
        assert!(controls.complete(ticket, fixture.invoke(None)));
        assert_eq!(controls.error(), Some(UiError::Save));
        assert!(!controls.value(Key::StartAtLogin));
        assert_eq!(Key::MinimizeOnClose.label(1), "Réduire à la fermeture");
        assert!(Key::StartMinimized.description(2).is_some());
        assert_eq!(Key::StartAtLogin.description(0), None);
        assert_eq!(title(10), "Startup & window");
    }
}
