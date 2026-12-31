//! Accounts launch chooser and fixture-only wire contract. No launcher, vault,
//! Riot session, clipboard, browser, OS state, or background task lives here.
//! The caller owns request correlation/generation across lock or navigation.

use peaks_rune::{bridge_client::BridgeError, bridge_commands::BridgeCommand};
use serde_json::{Value, json};

const ACCOUNTS: [&str; 3] = ["account-a", "account-b", "account-c"];
const PREVIEW_NOTICE: &str = "Game launch is unavailable in preview mode.";
const CONNECT_NOTICE: &str = "Riot Client connected to the selected identity";

pub(crate) fn wire_account(account: usize) -> Option<&'static str> {
    ACCOUNTS.get(account).copied()
}
pub(crate) fn parse_account(wire: &str) -> Option<usize> {
    ACCOUNTS.iter().position(|key| *key == wire)
}
pub(crate) fn fixture_can_connect(account: usize) -> bool {
    matches!(account, 0 | 2)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    Favorite,
    #[default]
    Ask,
    Off,
}
impl Mode {
    /// Account preference Ask overrides the global setting; older clients
    /// derive Favorite/Off from the launch-favorite toggle if mode is absent.
    pub fn from_settings(account_asks: bool, global: Option<Self>, legacy_auto: bool) -> Self {
        if account_asks {
            return Self::Ask;
        }
        global.unwrap_or(if legacy_auto {
            Self::Favorite
        } else {
            Self::Off
        })
    }
    pub const fn as_wire(self) -> &'static str {
        match self {
            Self::Favorite => "favorite",
            Self::Ask => "ask",
            Self::Off => "off",
        }
    }
    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "favorite" => Some(Self::Favorite),
            "ask" => Some(Self::Ask),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Game {
    Valorant,
    League,
    Tft,
}
impl Game {
    pub const ALL: [Self; 3] = [Self::Valorant, Self::League, Self::Tft];
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT",
            Self::League => "League of Legends",
            Self::Tft => "Teamfight Tactics",
        }
    }
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|game| game.as_wire() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    Game(Game),
    Skip,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub account: usize,
    pub launch_only: bool,
}
impl Choice {
    pub fn can_skip(self) -> bool {
        !self.launch_only
    }
    /// Fullscreen overlay uses dismissal as Skip only for connecting a
    /// saved account. Its explicit Cancel button never submits anything.
    pub fn dismiss(self) -> Selection {
        if self.can_skip() {
            Selection::Skip
        } else {
            Selection::Cancel
        }
    }
    pub fn resolve(self, selection: Selection, active: Option<usize>, can_connect: bool) -> Intent {
        if selection == Selection::Cancel {
            return Intent::None;
        }
        if wire_account(self.account).is_none() {
            return Intent::Unavailable;
        }
        let game = match selection {
            Selection::Game(game) => Some(game),
            _ => None,
        };
        let now_active = active == Some(self.account);
        if self.launch_only || now_active {
            if game.is_none() {
                return Intent::None;
            }
            // The profile can change while the chooser is open.
            if !now_active {
                return Intent::Unavailable;
            }
            return Intent::Request(Request::Launch {
                account: self.account,
                game,
            });
        }
        if !can_connect {
            return Intent::NeedsSession(self.account);
        }
        Intent::Request(Request::Connect {
            account: self.account,
            game,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
    None,
    Unavailable,
    NeedsSession(usize),
    Choose(Choice),
    Request(Request),
}

pub(crate) fn begin_use(
    account: usize,
    active: Option<usize>,
    can_connect: bool,
    mode: Mode,
) -> Intent {
    if wire_account(account).is_none() {
        return Intent::Unavailable;
    }
    if active == Some(account) {
        return if mode == Mode::Favorite {
            Intent::Request(Request::Launch {
                account,
                game: None,
            })
        } else {
            Intent::Choose(Choice {
                account,
                launch_only: true,
            })
        };
    }
    if !can_connect {
        return Intent::NeedsSession(account);
    }
    if mode == Mode::Ask {
        return Intent::Choose(Choice {
            account,
            launch_only: false,
        });
    }
    Intent::Request(Request::Connect {
        account,
        game: None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Connected {
        account: usize,
        launch_unavailable: bool,
    },
    LaunchUnavailable {
        account: usize,
    },
}

impl Outcome {
    pub fn account(self) -> usize {
        match self {
            Self::Connected { account, .. } | Self::LaunchUnavailable { account } => account,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Launch { account: usize, game: Option<Game> },
    Connect { account: usize, game: Option<Game> },
}
impl Request {
    pub fn account(self) -> usize {
        match self {
            Self::Launch { account, .. } | Self::Connect { account, .. } => account,
        }
    }
    pub fn request(self) -> (BridgeCommand, Value) {
        let (command, game) = match self {
            Self::Launch { game, .. } => (BridgeCommand::LaunchFavoriteGame, game),
            Self::Connect { game, .. } => (BridgeCommand::ConnectRiotClient, game),
        };
        // Unsupported account indices cannot make a fixture operation succeed.
        // Never allow synthesized QR data or arbitrary endpoints from the chooser.
        let mut payload = json!({"accountId":wire_account(self.account()).unwrap_or_default()});
        if let Some(game) = game {
            payload["game"] = json!(game.as_wire());
        }
        (command, payload)
    }

    /// Build a small presentation outcome only after the backend confirms
    /// the selected account. Arbitrary reply data is never forwarded to UI.
    pub fn project(self, result: Value) -> Result<Outcome, BridgeError> {
        let invalid = BridgeError::InvalidResponse;
        let account = self.account();
        let wanted = wire_account(account).ok_or(invalid)?;
        if result["locked"].as_bool() != Some(false)
            || result["activeAccountId"].as_str() != Some(wanted)
            || result["gameLaunchPending"].as_bool() != Some(false)
            || result.get("gameLaunchUpdate") != Some(&Value::Null)
            || result.get("operationWarning").is_some()
        {
            return Err(invalid);
        }
        let notice = result["operationNotice"].as_str().ok_or(invalid)?;
        match self {
            Self::Launch { .. }
                if notice == PREVIEW_NOTICE && result.get("openedAccountId").is_none() =>
            {
                Ok(Outcome::LaunchUnavailable { account })
            }
            Self::Connect { game, .. } if result["openedAccountId"].as_str() == Some(wanted) => {
                let unavailable = notice.strip_prefix(CONNECT_NOTICE).ok_or(invalid)?;
                let launch_unavailable = match unavailable {
                    "" if game.is_none() => false,
                    suffix if suffix.strip_prefix(" · ") == Some(PREVIEW_NOTICE) => true,
                    _ => return Err(invalid),
                };
                Ok(Outcome::Connected {
                    account,
                    launch_unavailable,
                })
            }
            _ => Err(invalid),
        }
    }
}

fn rejected(id: u64, error_type: &'static str, text: &'static str) -> Value {
    json!({"id":id,"errorType":error_type,"error":text})
}

/// Caller supplies *worker-side* state, not the UI's requested account.
/// 'mode' is the effective worker-side setting for this fixture account:
/// account-level Ask overrides Favorite or Off in the global settings.
/// Chooser cancellation never sends a worker command.
/// Emits an ordinary correlated NDJSON envelope; all actions are simulations.
pub(crate) fn fixture_reply(
    id: u64,
    command: &str,
    payload: &Value,
    locked: bool,
    active: Option<usize>,
    mode: Mode,
) -> Option<Value> {
    let command = match BridgeCommand::from_wire(command) {
        Some(command @ (BridgeCommand::LaunchFavoriteGame | BridgeCommand::ConnectRiotClient)) => {
            command
        }
        _ => return None,
    };
    if locked {
        return Some(rejected(id, "PermissionError", "Unlock Peaks to continue"));
    }
    let invalid = || rejected(id, "ValueError", "Invalid fixture account operation");
    let Some(fields) = payload.as_object() else {
        return Some(invalid());
    };
    let Some(account) = payload["accountId"].as_str().and_then(parse_account) else {
        return Some(invalid());
    };
    let game = match payload.get("game") {
        None => None,
        Some(game) => match game.as_str().and_then(Game::from_wire) {
            Some(game) => Some(game),
            None => return Some(invalid()),
        },
    };
    let launch = command == BridgeCommand::LaunchFavoriteGame;
    if fields.keys().any(|key| {
        !matches!(key.as_str(), "accountId" | "game") && (launch || key != "qrCaptureState")
    }) {
        return Some(invalid());
    }
    if launch && active != Some(account) {
        return Some(rejected(
            id,
            "ValueError",
            "The selected Riot account is no longer signed in",
        ));
    }
    if !launch
        && (active == Some(account)
            || payload["qrCaptureState"].as_str() != Some("automatic")
            || !fixture_can_connect(account))
    {
        return Some(invalid());
    }
    let request_launch = launch || game.is_some() || mode == Mode::Favorite;
    let mut result = json!({
        "locked":false,
        "activeAccountId":ACCOUNTS[account],
        "gameLaunchPending":false,
        "gameLaunchUpdate":null,
        "operationNotice": if launch { PREVIEW_NOTICE.into() }
        else if request_launch { format!("{CONNECT_NOTICE} · {PREVIEW_NOTICE}") }
        else { CONNECT_NOTICE.into() },
    });
    if !launch {
        result["openedAccountId"] = json!(ACCOUNTS[account]);
    }
    Some(json!({"id":id,"result":result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use peaks_rune::{
        bridge_client::{BridgeCodec, RemoteError},
        bridge_json::JsonBridgeCodec,
    };

    fn request(intent: Intent) -> Request {
        if let Intent::Request(request) = intent {
            request
        } else {
            panic!("expected a request");
        }
    }
    fn choice(intent: Intent) -> Choice {
        if let Intent::Choose(choice) = intent {
            choice
        } else {
            panic!("expected the chooser");
        }
    }
    fn fixture_round_trip(
        result: Request,
        locked: bool,
        active: Option<usize>,
        mode: Mode,
    ) -> Result<Outcome, BridgeError> {
        let (command, payload) = result.request();
        let serialized = JsonBridgeCodec
            .encode_request(7, command, &payload)
            .unwrap();
        let wire: Value = serde_json::from_str(&serialized).unwrap();
        let response = fixture_reply(
            7,
            wire["command"].as_str().unwrap(),
            &wire["payload"],
            locked,
            active,
            mode,
        )
        .unwrap();
        let response_line = serde_json::to_string(&response).unwrap();
        assert!(!response_line.contains('\n'));
        let reply = JsonBridgeCodec
            .decode_reply(&response_line)
            .unwrap()
            .unwrap();
        assert_eq!(reply.id, 7);
        result.project(reply.result.map_err(BridgeError::Remote)?)
    }

    #[test]
    fn favorite_and_legacy_rules_preserve_electron_decisions() {
        assert_eq!(Mode::from_settings(true, Some(Mode::Off), false), Mode::Ask);
        assert_eq!(Mode::from_settings(false, None, true), Mode::Favorite);
        assert_eq!(Mode::from_settings(false, None, false), Mode::Off);
        for mode in [Mode::Off, Mode::Ask, Mode::Favorite] {
            assert_eq!(Mode::from_wire(mode.as_wire()), Some(mode));
        }
        let launch = request(begin_use(0, Some(0), true, Mode::Favorite));
        assert_eq!(
            launch.request(),
            (
                BridgeCommand::LaunchFavoriteGame,
                json!({"accountId":"account-a"})
            )
        );
        assert_eq!(
            fixture_round_trip(launch, false, Some(0), Mode::Favorite),
            Ok(Outcome::LaunchUnavailable { account: 0 })
        );
        let switch = request(begin_use(2, Some(0), true, Mode::Favorite));
        assert_eq!(
            fixture_round_trip(switch, false, Some(0), Mode::Favorite),
            Ok(Outcome::Connected {
                account: 2,
                launch_unavailable: true
            })
        );
    }

    #[test]
    fn start_for_active_account_cannot_be_skipped() {
        for mode in [Mode::Off, Mode::Ask] {
            let choice = choice(begin_use(0, Some(0), true, mode));
            assert!(!choice.can_skip());
            assert_eq!(choice.dismiss(), Selection::Cancel);
            assert_eq!(
                choice.resolve(Selection::Cancel, Some(0), true),
                Intent::None
            );
            assert_eq!(choice.resolve(Selection::Skip, Some(0), true), Intent::None);
            for game in Game::ALL {
                let launch = request(choice.resolve(Selection::Game(game), Some(0), true));
                assert_eq!(
                    launch.request(),
                    (
                        BridgeCommand::LaunchFavoriteGame,
                        json!({"accountId":"account-a","game":game.as_wire()})
                    )
                );
                assert_eq!(
                    fixture_round_trip(launch, false, Some(0), mode),
                    Ok(Outcome::LaunchUnavailable { account: 0 })
                );
            }
        }
    }

    #[test]
    fn saved_account_skip_connects_no_game_cancel_does_not_send() {
        let choice = choice(begin_use(2, Some(0), true, Mode::Ask));
        assert!(choice.can_skip());
        assert_eq!(choice.dismiss(), Selection::Skip);
        assert_eq!(
            choice.resolve(Selection::Cancel, Some(0), true),
            Intent::None
        );
        let skip = request(choice.resolve(Selection::Skip, Some(0), true));
        assert_eq!(
            skip.request(),
            (
                BridgeCommand::ConnectRiotClient,
                json!({"accountId":"account-c"})
            )
        );
        assert_eq!(
            fixture_round_trip(skip, false, Some(0), Mode::Ask),
            Ok(Outcome::Connected {
                account: 2,
                launch_unavailable: false
            })
        );
        let choose = request(choice.resolve(Selection::Game(Game::Tft), Some(0), true));
        assert_eq!(
            fixture_round_trip(choose, false, Some(0), Mode::Ask),
            Ok(Outcome::Connected {
                account: 2,
                launch_unavailable: true
            })
        );
    }

    #[test]
    fn missing_session_change_or_invalid_account_never_sends_a_dangerous_command() {
        assert!(!fixture_can_connect(1));
        assert_eq!(
            begin_use(1, Some(0), false, Mode::Ask),
            Intent::NeedsSession(1)
        );
        assert_eq!(begin_use(8, Some(0), true, Mode::Ask), Intent::Unavailable);
        let active = choice(begin_use(0, Some(0), true, Mode::Ask));
        assert_eq!(
            active.resolve(Selection::Game(Game::Valorant), Some(2), true),
            Intent::Unavailable
        );
        let other = choice(begin_use(2, Some(0), true, Mode::Ask));
        assert_eq!(
            other.resolve(Selection::Game(Game::Valorant), Some(0), false),
            Intent::NeedsSession(2)
        );
        assert_eq!(other.resolve(Selection::Skip, Some(2), true), Intent::None);
        assert!(matches!(
            other.resolve(Selection::Game(Game::Valorant), Some(2), true),
            Intent::Request(Request::Launch { .. })
        ));
    }

    #[test]
    fn locked_wrong_identity_and_wire_shape_fail_closed() {
        let launch = Request::Launch {
            account: 0,
            game: Some(Game::Valorant),
        };
        assert_eq!(
            fixture_round_trip(launch, true, Some(0), Mode::Ask),
            Err(BridgeError::Remote(RemoteError::PermissionDenied))
        );
        assert_eq!(
            fixture_round_trip(launch, false, Some(2), Mode::Ask),
            Err(BridgeError::Remote(RemoteError::InvalidInput))
        );
        assert_eq!(
            fixture_round_trip(
                Request::Connect {
                    account: 1,
                    game: None
                },
                false,
                Some(0),
                Mode::Ask
            ),
            Err(BridgeError::Remote(RemoteError::InvalidInput))
        );
        for data in [
            json!({"accountId":"account-c","qrCaptureState":"ready"}),
            json!({"accountId":"account-c","qrCaptureState":"automatic","qr":"unexpected"}),
            json!({"accountId":"account-c","qrCaptureState":"automatic","game":null}),
            json!({"accountId":"unknown","qrCaptureState":"automatic"}),
        ] {
            assert_eq!(
                fixture_reply(9, "connect_riot_client", &data, false, Some(0), Mode::Ask).unwrap()
                    ["errorType"],
                "ValueError"
            );
        }
        assert!(
            fixture_reply(9, "import_session", &json!({}), false, Some(0), Mode::Ask).is_none()
        );
    }

    #[test]
    fn projection_rejects_stale_unknown_or_misleading_launch_replies() {
        let connect = Request::Connect {
            account: 2,
            game: None,
        };
        let good = fixture_reply(
            7,
            "connect_riot_client",
            &json!({"accountId":"account-c","qrCaptureState":"automatic"}),
            false,
            Some(0),
            Mode::Ask,
        )
        .unwrap()["result"]
            .clone();
        for (field, wrong) in [
            ("locked", json!(true)),
            ("activeAccountId", json!("account-a")),
            ("openedAccountId", json!("account-b")),
            ("gameLaunchPending", json!(true)),
            ("gameLaunchUpdate", json!({"phase":"launched"})),
            ("operationNotice", json!("Game launched")),
        ] {
            let mut answer = good.clone();
            answer[field] = wrong;
            assert_eq!(connect.project(answer), Err(BridgeError::InvalidResponse));
        }
    }

    #[test]
    fn mode_off_switch_does_not_start_a_game() {
        let connect = request(begin_use(2, Some(0), true, Mode::Off));
        assert_eq!(
            fixture_round_trip(connect, false, Some(0), Mode::Off),
            Ok(Outcome::Connected {
                account: 2,
                launch_unavailable: false
            })
        );
    }
}
