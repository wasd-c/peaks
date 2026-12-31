//! Bounded, read-only presentation values from an authorized AppState.
//! Never project developer API keys, credential strings or arbitrary JSON.
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SettingsSnapshot {
    pub auto_lock_minutes: Option<u8>,
    pub clipboard_clear_seconds: Option<u16>,
    pub riot_api_configured: Option<bool>,
}

impl SettingsSnapshot {
    pub(crate) fn project(state: &Value) -> Self {
        let settings = &state["settings"];
        Self {
            auto_lock_minutes: settings["autoLockMinutes"]
                .as_u64()
                .filter(|value| matches!(value, 0 | 1 | 5 | 15 | 30 | 60))
                .map(|value| value as u8),
            clipboard_clear_seconds: settings["clipboardClearSeconds"]
                .as_u64()
                .filter(|value| (1..=600).contains(value))
                .map(|value| value as u16),
            riot_api_configured: settings["riotApiConfigured"].as_bool(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_typed_settings_ignore_unknown_or_malformed_fields() {
        assert_eq!(
            SettingsSnapshot::project(&json!({"settings":{
                "autoLockMinutes":0,"clipboardClearSeconds":15,
                "riotApiConfigured":false,"apiKey":"private-marker"
            }})),
            SettingsSnapshot {
                auto_lock_minutes: Some(0),
                clipboard_clear_seconds: Some(15),
                riot_api_configured: Some(false),
            }
        );
        for value in [
            json!({}),
            json!({"settings":{"autoLockMinutes":"15","clipboardClearSeconds":false,"riotApiConfigured":"yes"}}),
            json!({"settings":{"autoLockMinutes":9999,"clipboardClearSeconds":601,"riotApiConfigured":1}}),
            json!({"settings":{"autoLockMinutes":-1,"clipboardClearSeconds":0}}),
        ] {
            assert_eq!(
                SettingsSnapshot::project(&value),
                SettingsSnapshot::default()
            );
        }
    }
}
