//! Synthetic bridge preferences. They keep the JSON contract of settings,
//! but never access the SQLite profile or Windows registry.
use crate::preview_account_launch::Mode;
use peaks_rune::bridge_client::BridgeError;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Preferences {
    pub mode: Mode,
    pub reduce_motion: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            reduce_motion: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Launch(Mode),
    ReduceMotion(bool),
}
pub(crate) const MODES: [Mode; 3] = [Mode::Favorite, Mode::Ask, Mode::Off];

fn parse(value: &Value) -> Option<Mode> {
    value.as_str().and_then(Mode::from_wire)
}
pub(crate) fn label(mode: Mode, language: usize) -> &'static str {
    match mode {
        Mode::Favorite => ["Favorite game", "Jeu favori", "즐겨찾는 게임"][language],
        Mode::Ask => ["Ask every time", "Demander à chaque fois", "매번 묻기"][language],
        Mode::Off => ["No game", "Aucun jeu", "게임 없음"][language],
    }
}
impl Change {
    pub fn payload(self) -> Value {
        match self {
            Self::Launch(mode) => json!({"gameLaunchMode":mode.as_wire()}),
            Self::ReduceMotion(value) => json!({"reduceMotion":value}),
        }
    }
    pub fn matches(self, preferences: Preferences) -> bool {
        match self {
            Self::Launch(mode) => preferences.mode == mode,
            Self::ReduceMotion(value) => preferences.reduce_motion == value,
        }
    }
}

impl Preferences {
    pub fn project(state: &Value) -> Result<Self, BridgeError> {
        let obj = state["settings"]
            .as_object()
            .ok_or(BridgeError::InvalidResponse)?;
        let legacy = obj
            .get("autoLaunchFavoriteGame")
            .map(|v| v.as_bool().ok_or(BridgeError::InvalidResponse))
            .transpose()?;
        let global = obj
            .get("gameLaunchMode")
            .map(|v| parse(v).ok_or(BridgeError::InvalidResponse))
            .transpose()?;
        let mode = Mode::from_settings(false, global, legacy.unwrap_or(false));
        let reduce_motion = obj
            .get("reduceMotion")
            .map(|v| v.as_bool().ok_or(BridgeError::InvalidResponse))
            .transpose()?
            .unwrap_or(false);
        Ok(Self {
            mode,
            reduce_motion,
        })
    }

    /// Apply to a draft before any sibling preference is mutated. Python
    /// validates the whole settings payload before committing it.
    pub fn updated(self, payload: &Value) -> Result<Self, ()> {
        let obj = payload.as_object().ok_or(())?;
        let mut next = self;
        if let Some(v) = obj.get("reduceMotion") {
            next.reduce_motion = v.as_bool().ok_or(())?;
        }
        if let Some(v) = obj.get("autoLaunchFavoriteGame") {
            next.mode = if v.as_bool().ok_or(())? {
                Mode::Favorite
            } else {
                Mode::Off
            };
        }
        if let Some(v) = obj.get("gameLaunchMode") {
            next.mode = parse(v).ok_or(())?;
        }
        Ok(next)
    }
    pub fn append(self, reply: &mut Value) {
        let Some(settings) = reply
            .get_mut("result")
            .and_then(|r| r.get_mut("settings"))
            .and_then(Value::as_object_mut)
        else {
            return;
        };
        settings.insert("gameLaunchMode".into(), json!(self.mode.as_wire()));
        settings.insert(
            "autoLaunchFavoriteGame".into(),
            json!(self.mode == Mode::Favorite),
        );
        settings.insert("reduceMotion".into(), json!(self.reduce_motion));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_authority_settings_and_legacy_flag() {
        let a = Preferences::default();
        for mode in MODES {
            let change = Change::Launch(mode);
            let mode_state = a.updated(&change.payload()).unwrap();
            let mut reply =
                json!({"result":{"settings":{"favoriteGame":"VALORANT","autoLockMinutes":15}}});
            mode_state.append(&mut reply);
            assert!(change.matches(Preferences::project(&reply["result"]).unwrap()));
            assert_eq!(reply["result"]["settings"]["favoriteGame"], "VALORANT");
            assert_eq!(
                reply["result"]["settings"]["autoLaunchFavoriteGame"],
                mode == Mode::Favorite
            );
        }
        assert_eq!(
            Preferences::project(&json!({"settings":{"autoLaunchFavoriteGame":true}}))
                .unwrap()
                .mode,
            Mode::Favorite
        );
        assert_eq!(
            a.updated(&json!({"autoLaunchFavoriteGame":true,"gameLaunchMode":"ask"}))
                .unwrap()
                .mode,
            Mode::Ask
        );
    }
    #[test]
    fn mixed_invalid_input_never_applies_either_preference() {
        let a = Preferences::default();
        assert_eq!(
            a.updated(&json!({"reduceMotion":true,"gameLaunchMode":"not-a-mode"})),
            Err(())
        );
        assert_eq!(a.updated(&json!({"reduceMotion":1})), Err(()));
        assert_eq!(a.updated(&json!({"autoLaunchFavoriteGame":1})), Err(()));
        assert_eq!(a.mode, Mode::Off);
        assert_eq!(
            Preferences::project(&json!({"settings":{"reduceMotion":"true"}})),
            Err(BridgeError::InvalidResponse)
        );
    }
}
