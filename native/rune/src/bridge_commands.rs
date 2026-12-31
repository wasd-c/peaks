//! Allowed UI commands. The native host, not a view or later plugin, chooses
//! whether the call crosses the PeaksBridge boundary.

macro_rules! define_commands {
    ($name:ident { $($variant:ident => $wire:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn from_wire(command: &str) -> Option<Self> {
                match command {
                    $( $wire => Some(Self::$variant), )+
                    _ => None,
                }
            }

            pub const fn as_wire(self) -> &'static str {
                match self { $(Self::$variant => $wire),+ }
            }
        }
    };
}

define_commands!(BridgeCommand {
    AccountActivity => "account_activity",
    AccountMatch => "account_match",
    Activity => "activity",
    AddAccount => "add_account",
    ApiKey => "api_key",
    CancelConnection => "cancel_connection",
    CancelTotpSetup => "cancel_totp_setup",
    ChangePin => "change_pin",
    CloseLockedGame => "close_locked_game",
    ConfirmTotpSetup => "confirm_totp_setup",
    ConnectRiotClient => "connect_riot_client",
    ConnectRiotQrImage => "connect_riot_qr_image",
    CopyTotp => "copy_totp",
    EnableRiotMfa => "enable_riot_mfa",
    ImportSession => "import_session",
    LaunchFavoriteGame => "launch_favorite_game",
    LaunchLockedGame => "launch_locked_game",
    Lock => "lock",
    LockedRiotStatus => "locked_riot_status",
    OpenRiotAccount => "open_riot_account",
    Pin => "pin",
    PrepareTotpSetup => "prepare_totp_setup",
    Refresh => "refresh",
    RefreshEquippedIcons => "refresh_equipped_icons",
    RemoveAccount => "remove_account",
    ResetApplication => "reset_application",
    Search => "search",
    SetAccountIcon => "set_account_icon",
    Settings => "settings",
    SignOutRiot => "sign_out_riot",
    State => "state",
    ToggleFollow => "toggle_follow",
    ToggleWatchlist => "toggle_watchlist",
});

define_commands!(NativeAction {
    CopyMatchImage => "copy_match_image",
    DiscordPresence => "discord_presence",
    ReleaseHistory => "release_history",
    ReleaseHistoryAck => "release_history_ack",
    TelemetrySettings => "telemetry_settings",
    UpdateCheck => "update_check",
    UpdateInstall => "update_install",
    UpdateStatus => "update_status",
    WindowBehavior => "window_behavior",
});

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    // The independently validated JSON fixture remains the canonical
    // comparison point. These arrays contain only JSON string literals and
    // no nested structure, so match their quoted strings without accepting
    // or interpreting JSON at the actual IPC boundary.
    fn fixture_commands(array: &str) -> BTreeSet<&'static str> {
        include_str!("../fixtures/bridge-contract.json")
            .split_once(array)
            .unwrap()
            .1
            .split_once('[')
            .unwrap()
            .1
            .split_once(']')
            .unwrap()
            .0
            .split('"')
            .skip(1)
            .step_by(2)
            .collect()
    }

    #[test]
    fn bridge_allowlist_is_identical_to_electron_contract() {
        let wire: BTreeSet<_> = BridgeCommand::ALL.iter().map(|cmd| cmd.as_wire()).collect();
        assert_eq!(wire.len(), BridgeCommand::ALL.len());
        assert_eq!(wire, fixture_commands("\"bridgeCommands\""));
        for command in BridgeCommand::ALL {
            assert_eq!(BridgeCommand::from_wire(command.as_wire()), Some(*command));
            assert_eq!(NativeAction::from_wire(command.as_wire()), None);
        }
    }

    #[test]
    fn native_only_actions_are_identical_to_electron_contract_and_excluded_from_bridge() {
        let wire: BTreeSet<_> = NativeAction::ALL.iter().map(|cmd| cmd.as_wire()).collect();
        assert_eq!(wire.len(), NativeAction::ALL.len());
        assert_eq!(wire, fixture_commands("\"nativeCommands\""));
        for command in NativeAction::ALL {
            assert_eq!(NativeAction::from_wire(command.as_wire()), Some(*command));
            assert_eq!(BridgeCommand::from_wire(command.as_wire()), None);
        }
    }

    #[test]
    fn unknown_and_diagnostic_only_commands_are_not_ui_accessible() {
        for command in ["scan_qr", "peaks:invoke", " STATE ", "State", "state\n", ""] {
            assert!(BridgeCommand::from_wire(command).is_none());
            assert!(NativeAction::from_wire(command).is_none());
        }
    }
}
