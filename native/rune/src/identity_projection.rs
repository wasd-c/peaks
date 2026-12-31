//! Bridge identities are opaque correlation handles, not UI labels, user
//! paths, command arguments, or log messages. Only typed display projections
//! should travel from the native host to a view.

use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct WireIdentity(String);

impl WireIdentity {
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty()
            || raw.trim() != raw
            || raw.len() > 512
            || raw.chars().count() > 128
            || raw.chars().any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        {
            return None;
        }
        Some(Self(raw.to_owned()))
    }

    /// The original identifier is only for a typed wire request after its
    /// caller checks the vault/streamer generation. Never show it to a user.
    pub fn as_wire(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for WireIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WireIdentity(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_unicode_fixture_round_trips_without_exposing_identity_in_debug() {
        let wire = "search-雪éclair#kr-kr";
        let id = WireIdentity::parse(wire).unwrap();
        assert_eq!(id.as_wire(), wire);
        assert_eq!(format!("{id:?}"), "WireIdentity(<redacted>)");
        assert_ne!(id, WireIdentity::parse("another-opaque-profile").unwrap());
    }

    #[test]
    fn identity_handles_reject_ambiguous_or_unbounded_envelopes() {
        for bad in ["", " ", " padded", "abc\nnext", "nul\0next", "id\u{202E}spoof"] {
            assert!(WireIdentity::parse(bad).is_none());
        }
        assert!(WireIdentity::parse(&"雪".repeat(129)).is_none());
    }
}
