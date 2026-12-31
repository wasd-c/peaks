//! Daily lock-screen capabilities are separate from unlocked account actions.
//! The opaque target is issued for the currently observed session only.
use super::{
    Acquired, BridgeCommand, BridgeError, Duration, GameLaunchProgress, LaunchGame, LaunchPhase,
    LockedStatus, Model, PinMode, ProductGate, Request, Ticket, Value, Vault, json, lock,
};
use crate::{locked_session::RiotSession, product_live_snapshot::LiveState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LockedAction {
    Launch(LaunchGame),
    Close(LaunchGame),
    SignOut { close_game: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LockedNotice {
    Changed,
    Failed,
    Launched,
    Closed,
    LoggedOut,
    ConfirmClose,
}

impl LaunchGame {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT",
            Self::League => "League of Legends",
            Self::Tft => "Teamfight Tactics",
        }
    }
}

impl LockedAction {
    pub(super) fn wire(self, token: &str) -> (BridgeCommand, Value, Duration) {
        let (command, mut body) = match self {
            Self::Launch(game) => (
                BridgeCommand::LaunchLockedGame,
                json!({"game":game.label()}),
            ),
            Self::Close(game) => (BridgeCommand::CloseLockedGame, json!({"game":game.label()})),
            Self::SignOut { close_game } => {
                (BridgeCommand::SignOutRiot, json!({"closeGame":close_game}))
            }
        };
        body["lockTarget"] = json!(token);
        (command, body, Duration::from_secs(5))
    }
}

pub struct LockPreview {
    pub(crate) riot_id: Option<String>,
    pub(crate) board: Option<crate::product_live_snapshot::Board>,
    pub(crate) recognized: bool,
    pub(crate) busy: bool,
    pub(crate) closing: bool,
    pub(crate) progress: Option<GameLaunchProgress>,
    pub(crate) notice: Option<LockedNotice>,
    token: Option<String>,
    running: Vec<LaunchGame>,
}

impl LockPreview {
    pub(crate) fn has_controls(&self) -> bool {
        !self.busy && self.token.is_some() && (self.recognized || !self.running.is_empty())
    }

    pub(crate) fn running(&self, game: LaunchGame) -> bool {
        self.running.contains(&game)
    }

    pub(crate) fn allows(&self, action: LockedAction) -> bool {
        self.has_controls()
            && match action {
                LockedAction::Launch(game) => {
                    self.recognized
                        && !self.running(game)
                        && self
                            .progress
                            .is_none_or(|p| p.phase != LaunchPhase::Waiting)
                }
                LockedAction::Close(game) => self.running(game),
                LockedAction::SignOut { close_game } => {
                    self.recognized && close_game == self.closing
                }
            }
    }
}

impl ProductGate {
    pub(crate) fn locked_action(
        &self,
        preview: &LockPreview,
        action: LockedAction,
    ) -> Result<Ticket, BridgeError> {
        let mut gate = lock(&self.0)?;
        if gate.shutdown
            || !gate.lock_preview_permit
            || gate.host_private
            || !matches!(
                &gate.model,
                Some(Model {
                    vault: Vault::Locked,
                    pin_mode: PinMode::Unlock,
                    streamer: false,
                    ..
                })
            )
            || !preview.allows(action)
        {
            return Err(BridgeError::InvalidRequest);
        }
        let token = preview.token.clone().ok_or(BridgeError::InvalidRequest)?;
        self.ticket(&mut gate, Request::LockedAction(action, token))
    }
}

pub(super) fn project(value: &Value) -> Result<Acquired, BridgeError> {
    let status = LockedStatus::project(value)?;
    if value["lockPreview"] != true {
        return Ok(Acquired::Locked(status));
    }
    let active = status.session == RiotSession::Active;
    let board = if active {
        match LiveState::project(value) {
            LiveState::Ready(board) if !board.stale => Some(board),
            _ => None,
        }
    } else {
        None
    };
    let riot_id = active
        .then(|| crate::product_watchlist::player_label(&value["riotId"]))
        .flatten()
        .map(str::to_owned);
    let running: Vec<_> = [LaunchGame::Valorant, LaunchGame::League, LaunchGame::Tft]
        .into_iter()
        .filter(|game| {
            value["runningGames"]
                .as_array()
                .is_some_and(|games| games.iter().any(|entry| entry == game.label()))
        })
        .collect();
    let token = value["lockTarget"]
        .as_str()
        .filter(|t| {
            t.len() == 32
                && t.bytes().all(|b| b.is_ascii_hexdigit())
                && running.len() == status.running_games
        })
        .map(str::to_owned);
    let notice = match value["lockNotice"].as_str() {
        Some("changed") => Some(LockedNotice::Changed),
        Some("failed") => Some(LockedNotice::Failed),
        Some("closed") => Some(LockedNotice::Closed),
        Some("launched") => Some(LockedNotice::Launched),
        Some("logout") => Some(LockedNotice::LoggedOut),
        Some("confirm_close") => Some(LockedNotice::ConfirmClose),
        _ => None,
    };
    Ok(Acquired::LockPreview(
        status,
        Box::new(LockPreview {
            riot_id,
            board,
            token,
            busy: value["lockBusy"] == true,
            recognized: active && value["recognized"] == true,
            closing: !running.is_empty()
                || value["signOutClosesGame"] == true
                || notice == Some(LockedNotice::ConfirmClose),
            running,
            notice,
            progress: crate::product_game_launch::project(value),
        }),
    ))
}
