//! Synthetic auto-lock preference and timing. No settings file, clock source,
//! desktop idle observer, clipboard integration, or real vault authority.

use serde_json::{Map, Value, json};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Interval {
    #[default]
    OnClose,
    One,
    Five,
    Fifteen,
    Thirty,
    Sixty,
}

impl Interval {
    /// SettingsScreen.tsx's order. Zero means "On app close", not "Never lock".
    pub const OPTIONS: [Self; 6] = [
        Self::OnClose,
        Self::One,
        Self::Five,
        Self::Fifteen,
        Self::Thirty,
        Self::Sixty,
    ];

    pub const fn minutes(self) -> u8 {
        match self {
            Self::OnClose => 0,
            Self::One => 1,
            Self::Five => 5,
            Self::Fifteen => 15,
            Self::Thirty => 30,
            Self::Sixty => 60,
        }
    }

    pub const fn from_minutes(minutes: u64) -> Option<Self> {
        match minutes {
            0 => Some(Self::OnClose),
            1 => Some(Self::One),
            5 => Some(Self::Five),
            15 => Some(Self::Fifteen),
            30 => Some(Self::Thirty),
            60 => Some(Self::Sixty),
            _ => None,
        }
    }

    pub const fn inactivity(self) -> Option<Duration> {
        match self {
            Self::OnClose => None,
            _ => Some(Duration::from_secs(self.minutes() as u64 * 60)),
        }
    }

    /// Settings strings, following the preview's EN / FR / KO language order.
    pub const fn label(self, locale: usize) -> &'static str {
        let labels = match self {
            Self::OnClose => ["On app close", "À la fermeture", "앱을 닫을 때"],
            Self::One => ["1 minute", "1 minute", "1분"],
            Self::Five => ["5 minutes", "5 minutes", "5분"],
            Self::Fifteen => ["15 minutes", "15 minutes", "15분"],
            Self::Thirty => ["30 minutes", "30 minutes", "30분"],
            Self::Sixty => ["60 minutes", "60 minutes", "60분"],
        };
        labels[if locale < labels.len() { locale } else { 0 }]
    }

    pub fn payload(self) -> Value {
        json!({"autoLockMinutes": self.minutes()})
    }

    /// The bridge emits an integer in the AppState (not a raw preference
    /// value, error reply, or the whole NDJSON response).
    pub fn project(state: &Value) -> Result<Self, Error> {
        state["settings"]["autoLockMinutes"]
            .as_u64()
            .and_then(Self::from_minutes)
            .ok_or(Error::InvalidState)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidInterval,
    InvalidState,
    Locked,
}

impl Error {
    pub fn wire_error(self, id: u64) -> Value {
        let (kind, message) = match self {
            Self::InvalidInterval => ("ValueError", "Choose a valid automatic lock interval"),
            Self::InvalidState => ("ValueError", "Invalid settings state"),
            Self::Locked => ("PermissionError", "Unlock Peaks to continue"),
        };
        json!({"id": id, "errorType": kind, "error": message})
    }
}

// The real selector sends one integer. Python int(value) also accepts finite
// floats (truncate toward zero) and integer strings, but explicitly rejects
// booleans. Keep that compatibility for ordinary inputs; a synthetic peer
// deliberately caps non-canonical string scalars at 256 UTF-8 bytes.
const MAX_SCALAR_BYTES: usize = 256;

// Unicode 15.1 decimal zero codepoints, as used by Python 3.13's int(str).
// Only Nd digits are accepted; e.g. Roman numerals and superscripts aren't.
const DECIMAL_STARTS: &[u32] = &[
    0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66,
    0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
    0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0, 0xff10,
    0x104a0, 0x10d30, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450, 0x114d0, 0x11650,
    0x116c0, 0x11730, 0x118e0, 0x11950, 0x11c50, 0x11d50, 0x11da0, 0x11f50, 0x16a60, 0x16ac0,
    0x16b50, 0x1d7ce, 0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e950,
    0x1fbf0,
];

fn decimal(c: char) -> Option<u16> {
    if c.is_ascii_digit() {
        return Some(c as u16 - u16::from(b'0'));
    }
    let code = u32::from(c);
    let at = DECIMAL_STARTS
        .partition_point(|zero| *zero <= code)
        .checked_sub(1)?;
    let digit = code - DECIMAL_STARTS[at];
    (digit <= 9).then_some(digit as u16)
}

fn python_decimal_string(value: &str) -> Option<u8> {
    if value.len() > MAX_SCALAR_BYTES {
        return None;
    }
    let text = value.trim();
    let (text, negative) = if let Some(rest) = text.strip_prefix('-') {
        (rest, true)
    } else {
        (text.strip_prefix('+').unwrap_or(text), false)
    };
    let mut magnitude = 0u16;
    let mut after_digit = false;
    for c in text.chars() {
        if c == '_' && after_digit {
            after_digit = false;
            continue;
        }
        magnitude = magnitude * 10 + decimal(c)?;
        if magnitude > 60 || (negative && magnitude != 0) {
            return None;
        }
        after_digit = true;
    }
    after_digit.then_some(magnitude as u8)
}

fn parse(value: &Value) -> Result<Interval, Error> {
    let minutes = match value {
        Value::Number(number) => number.as_f64().and_then(|n| {
            let n = n.trunc();
            (0.0..=60.0).contains(&n).then_some(n as u8)
        }),
        Value::String(value) => python_decimal_string(value),
        _ => None,
    };
    minutes
        .map(u64::from)
        .and_then(Interval::from_minutes)
        .ok_or(Error::InvalidInterval)
}

/// One in-memory preference per synthetic worker session.
#[derive(Default)]
pub(crate) struct Fixture {
    interval: Interval,
}

impl Fixture {
    /// Call from settings dispatch, after reading the synthetic vault gate.
    /// The unrelated settings keys are for their own fixtures to handle.
    pub fn update(&mut self, locked: bool, payload: &Value) -> Result<(), Error> {
        if locked {
            return Err(Error::Locked);
        }
        let map = payload.as_object().ok_or(Error::InvalidInterval)?;
        if let Some(value) = map.get("autoLockMinutes") {
            self.interval = parse(value)?;
        }
        Ok(())
    }

    /// Overlay the setting on a successful AppState result, also while
    /// locked as Python does. Ignore errors, lists, and unrelated snapshots.
    pub fn append_state(&self, reply: &mut Value) {
        let Some(result) = reply.get_mut("result").and_then(Value::as_object_mut) else {
            return;
        };
        if !result.get("locked").is_some_and(Value::is_boolean) {
            return;
        }
        if let Some(settings) = result
            .entry("settings")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
        {
            settings.insert("autoLockMinutes".into(), json!(self.interval.minutes()));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    Inactivity,
    Manual,
}

/// Match the actual renderer's pause list. Ordinary activity, data refresh
/// and settings inspection must not extend or pause inactivity.
pub(crate) fn pauses_auto_lock_command(command: &str) -> bool {
    matches!(
        command,
        "add_account"
            | "change_pin"
            | "confirm_totp_setup"
            | "enable_riot_mfa"
            | "connect_riot_client"
            | "connect_riot_qr_image"
            | "import_session"
            | "prepare_totp_setup"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PauseToken(u64);

const MAX_PAUSES: usize = 16;

/// A renderer-only copy of autoLock.ts's timing rules. Durations are caller's
/// monotonic sample times. No periodic task: the host may schedule the next
/// due instant or use a deterministic fake clock. Not a real vault authority.
pub(crate) struct IdleClock {
    last_activity: Duration,
    pending: bool,
    pauses: [Option<PauseToken>; MAX_PAUSES],
    serial: u64,
}

impl IdleClock {
    pub fn new(now: Duration) -> Self {
        Self {
            last_activity: now,
            pending: false,
            pauses: [None; MAX_PAUSES],
            serial: 0,
        }
    }

    pub fn record_activity(&mut self, now: Duration) {
        self.last_activity = self.last_activity.max(now);
    }

    pub fn is_paused(&self) -> bool {
        self.pauses.iter().any(Option::is_some)
    }

    pub const fn has_lock_pending(&self) -> bool {
        self.pending
    }

    /// Duration until timeout; zero is already due. None means don't arm:
    /// close-only mode, an operation pause, or a request already in flight.
    pub fn remaining(&self, interval: Interval, now: Duration) -> Option<Duration> {
        if self.is_paused() || self.pending {
            return None;
        }
        let delay = interval.inactivity()?;
        Some(delay.saturating_sub(now.saturating_sub(self.last_activity)))
    }

    /// A bounded, idempotent nested pause. If capacity is exhausted, the
    /// caller must not start another protected operation without a token.
    pub fn pause(&mut self) -> Option<PauseToken> {
        let slot = self.pauses.iter_mut().find(|p| p.is_none())?;
        self.serial = self.serial.checked_add(1)?;
        let token = PauseToken(self.serial);
        *slot = Some(token);
        Some(token)
    }

    pub fn resume(&mut self, token: PauseToken, now: Duration) {
        if let Some(slot) = self.pauses.iter_mut().find(|p| **p == Some(token)) {
            *slot = None;
            self.record_activity(now);
        }
    }

    pub fn try_begin(&mut self, reason: Reason, interval: Interval, now: Duration) -> bool {
        if self.pending || self.is_paused() {
            return false;
        }
        if reason == Reason::Inactivity && self.remaining(interval, now) != Some(Duration::ZERO) {
            return false;
        }
        self.pending = true;
        true
    }

    pub fn failed(&mut self, now: Duration) {
        self.pending = false;
        self.record_activity(now);
    }

    /// Workspace reopened after unlock. Old pause tokens must remain stale.
    pub fn after_unlock(&mut self, now: Duration) {
        self.pending = false;
        self.pauses.fill(None);
        self.record_activity(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration as D;

    #[test]
    fn exact_order_default_and_numeric_wire_contract() {
        let observed = Interval::OPTIONS.map(Interval::minutes);
        assert_eq!(observed, [0, 1, 5, 15, 30, 60]);
        assert_eq!(Interval::default(), Interval::OnClose);
        for (interval, minutes) in Interval::OPTIONS.into_iter().zip(observed) {
            assert_eq!(Interval::from_minutes(u64::from(minutes)), Some(interval));
            assert_eq!(interval.payload(), json!({"autoLockMinutes": minutes}));
            assert_eq!(
                Interval::project(&json!({"settings":interval.payload()})),
                Ok(interval)
            );
        }
        assert_eq!(Interval::from_minutes(2), None);
        assert_eq!(Interval::OnClose.label(0), "On app close");
        assert_eq!(Interval::OnClose.label(1), "À la fermeture");
        assert_eq!(Interval::OnClose.label(2), "앱을 닫을 때");
        assert_eq!(Interval::OnClose.label(3), "On app close");
        assert_eq!(Interval::Five.label(2), "5분");
        for malformed in [
            json!({}),
            json!({"settings":{"autoLockMinutes":"15"}}),
            json!({"settings":{"autoLockMinutes":2}}),
        ] {
            assert_eq!(Interval::project(&malformed), Err(Error::InvalidState));
        }
    }

    #[test]
    fn python_int_compatibility_and_safe_error_envelopes() {
        for (raw, expected) in [
            (json!(15.9), Interval::Fifteen),
            (json!(-0.9), Interval::OnClose),
            (json!(60.001), Interval::Sixty),
            (json!(" \t+0_15\u{00a0}"), Interval::Fifteen),
            (json!("１５"), Interval::Fifteen),
            (json!("\u{0663}\u{0660}"), Interval::Thirty),
            (json!("-0_0"), Interval::OnClose),
        ] {
            assert_eq!(parse(&raw), Ok(expected));
        }
        for bad in [
            json!(true),
            json!(false),
            json!(null),
            json!([]),
            json!({}),
            json!(2),
            json!(-1),
            json!(1e80),
            json!("1.0"),
            json!("_15"),
            json!("15_"),
            json!("1__5"),
            json!("ⅩⅤ"),
            json!("-15"),
            json!("0x0F"),
            json!(""),
            json!("0".repeat(257)),
        ] {
            assert_eq!(parse(&bad), Err(Error::InvalidInterval));
        }
        assert_eq!(
            Error::InvalidInterval.wire_error(4),
            json!({
                "id":4,"errorType":"ValueError","error":"Choose a valid automatic lock interval"
            })
        );
        assert_eq!(
            Error::Locked.wire_error(5),
            json!({
                "id":5,"errorType":"PermissionError","error":"Unlock Peaks to continue"
            })
        );
    }

    #[test]
    fn fixture_preserves_sibling_settings_and_denies_writes_while_locked() {
        let mut fixture = Fixture::default();
        let reply =
            |locked| json!({"id":1, "result":{"locked":locked,"settings":{"streamerMode":false}}});
        assert_eq!(fixture.update(false, &Interval::Thirty.payload()), Ok(()));
        assert_eq!(
            fixture.update(true, &Interval::OnClose.payload()),
            Err(Error::Locked)
        );
        assert_eq!(
            fixture.update(false, &json!({"autoLockMinutes": "two"})),
            Err(Error::InvalidInterval)
        );
        assert_eq!(
            fixture.update(false, &json!({"streamerMode": true})),
            Ok(())
        );
        assert_eq!(fixture.update(false, &json!({})), Ok(()));
        for locked in [true, false] {
            let mut state = reply(locked);
            fixture.append_state(&mut state);
            assert_eq!(Interval::project(&state["result"]), Ok(Interval::Thirty));
            assert_eq!(state["result"]["settings"]["streamerMode"], false);
        }
        let mut search = json!({"id":2,"result":[1,2,3]});
        fixture.append_state(&mut search);
        assert_eq!(search["result"], json!([1, 2, 3]));
        let mut error = Error::Locked.wire_error(2);
        fixture.append_state(&mut error);
        assert!(error.get("result").is_none());
    }

    #[test]
    fn deadlines_reset_by_interaction_do_not_drift_or_overflow() {
        let mut clock = IdleClock::new(D::ZERO);
        clock.record_activity(D::from_secs(59));
        clock.record_activity(D::from_secs(58)); // an old event cannot make a newer event stale
        assert_eq!(
            clock.remaining(Interval::One, D::from_secs(60)),
            Some(D::from_secs(59))
        );
        assert!(!clock.try_begin(Reason::Inactivity, Interval::One, D::from_millis(118_999)));
        assert!(clock.try_begin(Reason::Inactivity, Interval::One, D::from_secs(119)));
        assert!(clock.has_lock_pending());
        assert_eq!(clock.remaining(Interval::One, D::from_secs(120)), None);
        assert!(!clock.try_begin(Reason::Manual, Interval::One, D::MAX));
        clock.failed(D::MAX);
        assert!(!clock.has_lock_pending());
        assert_eq!(
            clock.remaining(Interval::Sixty, D::MAX),
            Some(D::from_secs(3600))
        );
    }

    #[test]
    fn time_setting_changes_reuse_last_activity_without_fake_input() {
        let mut clock = IdleClock::new(D::from_secs(10));
        assert!(!clock.try_begin(Reason::Inactivity, Interval::Fifteen, D::from_secs(220)));
        assert!(clock.try_begin(Reason::Inactivity, Interval::One, D::from_secs(220)));
        clock.after_unlock(D::from_secs(235));
        assert_eq!(
            clock.remaining(Interval::One, D::from_secs(236)),
            Some(D::from_secs(59))
        );
    }

    #[test]
    fn close_only_has_no_inactivity_wake_and_still_allows_manual_lock() {
        let mut clock = IdleClock::new(D::ZERO);
        assert_eq!(clock.remaining(Interval::OnClose, D::MAX), None);
        assert!(!clock.try_begin(Reason::Inactivity, Interval::OnClose, D::MAX));
        assert!(clock.try_begin(Reason::Manual, Interval::OnClose, D::MAX));
    }

    #[test]
    fn pause_tokens_are_bounded_idempotent_and_stale_after_unlock() {
        let mut clock = IdleClock::new(D::ZERO);
        let tokens: [_; MAX_PAUSES] = std::array::from_fn(|_| clock.pause().unwrap());
        assert!(clock.is_paused());
        assert_eq!(clock.pause(), None);
        clock.resume(tokens[0], D::from_secs(60));
        clock.resume(tokens[0], D::from_secs(70));
        assert!(!clock.try_begin(Reason::Manual, Interval::One, D::from_secs(80)));
        for &token in &tokens[1..] {
            clock.resume(token, D::from_secs(120));
        }
        assert!(!clock.is_paused());
        assert_eq!(
            clock.remaining(Interval::One, D::from_secs(179)),
            Some(D::from_secs(1))
        );
        assert!(clock.try_begin(Reason::Inactivity, Interval::One, D::from_secs(180)));
        clock.after_unlock(D::from_secs(200));
        let next = clock.pause().unwrap();
        clock.resume(tokens[0], D::from_secs(201));
        assert!(clock.is_paused());
        clock.resume(next, D::from_secs(203));
        assert_eq!(
            clock.remaining(Interval::One, D::from_secs(204)),
            Some(D::from_secs(59))
        );
    }

    #[test]
    fn only_a_protected_flow_pauses_the_clock() {
        for action in [
            "add_account",
            "change_pin",
            "confirm_totp_setup",
            "enable_riot_mfa",
            "connect_riot_client",
            "connect_riot_qr_image",
            "import_session",
            "prepare_totp_setup",
        ] {
            assert!(pauses_auto_lock_command(action));
        }
        for action in [
            "settings",
            "refresh",
            "activity",
            "state",
            "search",
            "cancel_connection",
        ] {
            assert!(!pauses_auto_lock_command(action));
        }
    }
}
