//! Read-only, identity-free readiness badge for an owned account.
//! Never use a badge to authorize a connection, vault read or mutation.
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AccountReadiness {
    /// The bridge reports a reusable sign-in session. Not a game login.
    ReusableSession,
    /// The identity is known locally but no reusable sign-in was saved.
    LocalOnly,
    /// The saved session is explicitly marked as needing reauthentication.
    SignInRequired,
    /// Not enough current, compatible evidence to report a badge.
    Unknown,
}

impl AccountReadiness {
    pub(crate) fn project(row: &Value) -> Self {
        Self::from_wire(row).unwrap_or(Self::Unknown)
    }

    fn from_wire(row: &Value) -> Option<Self> {
        let row = row.as_object()?;
        if optional_bool(row, "owned")? == Some(false) {
            return None;
        }
        let qr = optional_bool(row, "canConnectQr")?;
        let save = optional_bool(row, "canSaveRiotSession")?;
        let local = optional_bool(row, "localOnly")?;
        let connected = optional_bool(row, "connected")?;
        let requires_sign_in = match row.get("sessionStatus") {
            Some(value) => match value.as_str()? {
                "reauth_required" => true,
                "saved" | "ready" => false,
                _ => return None,
            },
            None => false,
        };

        // Python only advertises QR readiness when owned, complete, connected.
        // Tolerate missing legacy sibling flags, never explicit contradictions.
        if qr == Some(true) {
            return (save != Some(false)
                && local != Some(true)
                && connected != Some(false)
                && !requires_sign_in)
                .then_some(Self::ReusableSession);
        }
        if requires_sign_in {
            // Do not infer reauthentication from a missing or failed profile.
            return (save == Some(true)
                && qr == Some(false)
                && local != Some(true)
                && connected != Some(true))
            .then_some(Self::SignInRequired);
        }
        if local == Some(true) {
            return (save != Some(false) && connected != Some(true)).then_some(Self::LocalOnly);
        }
        // Electron's QR presentation falls back to connected when its
        // capability is absent. A false legacy bit alone proves no diagnosis.
        if qr.is_none() && save != Some(false) && connected == Some(true) {
            return Some(Self::ReusableSession);
        }
        None
    }
}

fn optional_bool(row: &Map<String, Value>, key: &str) -> Option<Option<bool>> {
    match row.get(key) {
        None => Some(None),
        Some(value) => value.as_bool().map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_nonsecret_bridge_categories_are_distinct() {
        for (row, label) in [
            (
                json!({"owned":true,"canConnectQr":true,"canSaveRiotSession":true,"localOnly":false,
                    "connected":true,"sessionStatus":"ready","canSetupMfa":true,"hasTotp":false}),
                AccountReadiness::ReusableSession,
            ),
            (
                json!({"owned":true,"canConnectQr":false,"canSaveRiotSession":true,"localOnly":true,
                    "connected":false,"sessionStatus":"saved","canSetupMfa":false}),
                AccountReadiness::LocalOnly,
            ),
            (
                json!({"owned":true,"canConnectQr":false,"canSaveRiotSession":true,"localOnly":false,
                    "connected":false,"sessionStatus":"reauth_required","hasTotp":true}),
                AccountReadiness::SignInRequired,
            ),
            (
                json!({"owned":true,"canConnectQr":false,"canSaveRiotSession":false,"localOnly":false,
                    "connected":false,"sessionStatus":"reauth_required"}),
                AccountReadiness::Unknown,
            ),
        ] {
            assert_eq!(AccountReadiness::project(&row), label);
        }
    }

    #[test]
    fn legacy_and_malformed_inputs_never_invent_missing_session_diagnoses() {
        for row in [
            json!({"connected":false}),
            json!({"canConnectQr":false,"connected":true}),
            json!({"owned":false,"connected":true}),
            json!({"connected":"true"}),
            json!({"canConnectQr":true,"canSaveRiotSession":false}),
            json!({"canConnectQr":true,"sessionStatus":"reauth_required"}),
            json!({"canConnectQr":false,"localOnly":true,"connected":true}),
            json!({"canConnectQr":false,"canSaveRiotSession":true,"localOnly":true,"sessionStatus":"reauth_required"}),
            json!({"canConnectQr":false,"canSaveRiotSession":true,"localOnly":false}),
            json!({"canConnectQr":true,"sessionStatus":{"scope":"unrecognized"}}),
            json!({"canConnectQr":true,"localOnly":null}),
            json!({"canSetupMfa":true,"hasTotp":true}),
        ] {
            assert_eq!(AccountReadiness::project(&row), AccountReadiness::Unknown);
        }
        assert_eq!(
            AccountReadiness::project(&json!({"connected":true})),
            AccountReadiness::ReusableSession
        );
        assert_eq!(
            AccountReadiness::project(&json!({"canConnectQr":false,"localOnly":true})),
            AccountReadiness::LocalOnly
        );
    }

    #[test]
    fn output_is_a_closed_category_and_cannot_retain_raw_identifiers_or_flags() {
        let row = json!({"canConnectQr":true,"id":"never-display","riotId":"never-display",
                         "accessToken":"never-display","hasTotp":true,"canSetupMfa":true});
        let output = AccountReadiness::project(&row);
        assert_eq!(output, AccountReadiness::ReusableSession);
        let debug = format!("{output:?}");
        assert_eq!(debug, "ReusableSession");
        assert!(!debug.contains("never-display"));
        assert!(!debug.contains("Totp"));
    }
}
