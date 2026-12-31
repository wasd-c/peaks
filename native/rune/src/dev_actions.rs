//! Typed requests available only to the separate developer workspace.
use super::{
    BridgeCommand, BridgeError, ProductGate, Request, SnapshotReceipt, Ticket, WireIdentity, lock,
};
use crate::native_portrait_catalog::{Game, Id};
use serde_json::{Value, json};
use std::time::Duration;

#[path = "account_collections.rs"]
pub(crate) mod collections;

#[cfg(feature = "daily")]
#[derive(Default, Clone, PartialEq, Eq)]
pub(crate) enum Update {
    #[default]
    Idle,
    Checking,
    Current,
    Unpublished,
    Available(String),
    Offline,
}

#[cfg(feature = "daily")]
impl Update {
    fn project(d: &Value) -> Self {
        match d["updateStatus"].as_str() {
            Some("checking") => Self::Checking,
            Some("current") => Self::Current,
            Some("unpublished") => Self::Unpublished,
            Some("available") => {
                let version = d["updateVersion"].as_str().unwrap_or_default();
                if version.len() <= 17 && version.split('.').count() == 3
                    && version.split('.').all(|part| part.parse::<u16>()
                        .is_ok_and(|number| number.to_string() == part)) {
                    Self::Available(version.into())
                } else { Self::Offline }
            }
            Some("offline") => Self::Offline,
            _ => Self::Idle,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Desktop {
    pub collections: Option<std::sync::Arc<collections::Catalog>>,
    #[cfg(feature = "daily")]
    pub optimization: Option<crate::optimization_settings::Snapshot>,
    pub saved: Vec<String>,
    pub recent: Vec<(usize, String, String)>,
    pub open_live: bool,
    pub live_generation: Option<u64>,
    #[cfg(feature = "daily")]
    pub live_deadline: Option<std::time::Instant>,
    pub diagnostics: bool,
    pub report_origin: Option<crate::product_reader::Page>,
    #[cfg(feature = "daily")]
    pub update: Update,
    pub login: bool,
    pub minimized: bool,
    pub tray: Option<bool>,
    pub sharing: bool,
    pub discord: &'static str,
    pub aliases: bool,
    pub riot_signed_out: bool,
    pub riot_detected: bool,
    pub game_detected: bool,
    pub confirm_logout: bool,
    pub review: Option<super::MatchSlot>,
}
impl Desktop {
    pub(super) fn project(value: &Value) -> Self {
        let d = &value["desktop"];
        let discord = match d["discordStatus"].as_str() {
            Some("connected") => "connected",
            Some("connecting") => "connecting",
            Some("offline") => "offline",
            Some("idle") => "idle",
            _ => "disabled",
        };
        Self{
            collections: collections::Catalog::project(value).map(std::sync::Arc::new),
            #[cfg(feature = "daily")]
            optimization: crate::optimization_settings::Snapshot::project(&value["optimization"]),
            report_origin:None,
            #[cfg(feature = "daily")]
            update:Update::project(d),
            diagnostics:d["shareDiagnostics"]==true,
            open_live:value["dailyOpenLive"]==true,
            live_generation:value["liveRosterGeneration"].as_u64(),
            #[cfg(feature = "daily")]
            live_deadline: (value["gameDetected"] == true).then(|| {
                let remaining = value["liveFreshForMs"].as_u64().unwrap_or(8_000).min(8_000);
                std::time::Instant::now() + std::time::Duration::from_millis(remaining)
            }),
            recent:if value["settings"]["streamerMode"]==false && value["locked"]==false{
                value["dailyShortcuts"].as_array().into_iter().flatten().take(3).filter_map(|v|{
                    let token=v["token"].as_str()?;
                    if token.len()!=32 || !token.bytes().all(|b|b.is_ascii_hexdigit()){return None;}
                    Some((usize::try_from(v["index"].as_u64()?).ok()?,token.to_owned(),crate::product_watchlist::player_label(&v["label"])?.to_owned()))
                }).collect()
            }else{Vec::new()},
            saved:value["followed"].as_array().into_iter().flatten().take(100)
                .filter_map(|row|crate::product_watchlist::player_label(&row["riotId"]).map(str::to_owned)).collect(),
            login:d["startAtLogin"]==true,minimized:d["startMinimized"]==true,
            tray:d["minimizeOnClose"].as_bool(),sharing:d["shareDiscord"]==true,discord,
            aliases:value["dailyAliases"]==true,
            riot_signed_out: value["riotClient"]["sessionState"] == "signed_out",
            riot_detected: value["riotClient"]["detected"] == true,
            game_detected: value["gameDetected"] == true,
            confirm_logout: value["devStatus"] == "confirm_logout",
            review:value["dailyReview"].as_object().and_then(|row|super::MatchDetail::project(row).ok())
                .filter(|r|matches!(&r.details.teams,super::MatchField::Value(teams) if teams.iter().any(|team|
                    matches!(&team.players,super::MatchField::Value(players) if players.iter().any(|p|p.is_self && !p.hidden)))))
                .map(super::MatchSlot::Found),
        }
    }
}

pub(crate) enum Action {
    Collections { index: Option<usize>, changes: Value },
    #[cfg(feature = "daily")]
    ReadOptimization,
    #[cfg(feature = "daily")]
    WindowsSetting { revision: String, key: &'static str },
    #[cfg(feature = "daily")]
    SaveOptimization { index: usize, revision: String, sync: bool, values: Value },
    ApiKey(String),
    Preference(&'static str, bool),
    Remove(usize),
    Manage(usize),
    Follow(String, bool),
    Poll,
    Add,
    ChangePin,
    EnableMfa(usize),
    CopyCode(usize),
    #[cfg(feature = "daily")]
    Qr(usize, Option<String>),
    Local(Option<usize>),
    Cancel,
    Refresh,
    RefreshAccount(usize),
    RefreshIcons(usize),
    Timeout(u8),
    Motion(bool),
    Mode(&'static str),
    DefaultGame(&'static str),
    Connect(usize),
    Browser(usize),
    SignOut(usize, bool),
    Launch(usize, &'static str),
    LaunchActive(usize, &'static str),
    Save {
        index: usize,
        collections: Option<Value>,
        alias: String,
        favorite: Option<&'static str>,
        icon: Option<Option<Id>>,
        equipped: Option<Game>,
    },
}

impl ProductGate {
    pub(crate) fn dev_ticket(
        &self,
        receipt: &SnapshotReceipt,
        action: Action,
    ) -> Result<Ticket, BridgeError> {
        use Action::*;
        let mut gate = lock(&self.0)?;
        let model = self
            .public_snapshot_model(&gate, receipt)
            .ok_or(BridgeError::InvalidRequest)?;
        let id = match &action {
            Collections { index, .. } => {
                if model.desktop.aliases || model.desktop.collections.is_none() {
                    return Err(BridgeError::InvalidRequest);
                }
                if let Some(i) = index {
                    if model.account_cards.get(*i).and_then(Option::as_ref).is_none() {
                        return Err(BridgeError::InvalidRequest);
                    }
                    Some(model.accounts[*i].clone())
                } else {
                    None
                }
            }
            #[cfg(feature = "daily")]
            ReadOptimization | WindowsSetting { .. } => None,
            #[cfg(feature = "daily")]
            SaveOptimization { index, .. } => {
                if model.account_cards.get(*index).and_then(Option::as_ref).is_none() {
                    return Err(BridgeError::InvalidRequest);
                }
                Some(model.accounts[*index].clone())
            }
            ApiKey(_) | Preference(..) | Follow(..) | Poll | Add | ChangePin | Local(None)
            | Cancel | Refresh | Timeout(_) | Motion(_) | Mode(_) | DefaultGame(_) => None,
            #[cfg(feature = "daily")]
            Qr(i, _) => {
                if model.desktop.aliases
                    || model.account_cards.get(*i).and_then(Option::as_ref).is_none() {
                    return Err(BridgeError::InvalidRequest);
                }
                Some(model.accounts[*i].clone())
            }
            LaunchActive(i, _) => {
                if model.active != Some(*i) || model.account_cards.get(*i).and_then(Option::as_ref).is_none() {
                    return Err(BridgeError::InvalidRequest);
                }
                Some(model.accounts[*i].clone())
            }
            Remove(i)
            | Manage(i)
            | RefreshAccount(i)
            | RefreshIcons(i)
            | CopyCode(i)
            | EnableMfa(i)
            | Local(Some(i))
            | Connect(i)
            | Browser(i)
            | SignOut(i, _)
            | Launch(i, _)
            | Save { index: i, .. } => {
                if model
                    .account_cards
                    .get(*i)
                    .and_then(Option::as_ref)
                    .is_none()
                {
                    return Err(BridgeError::InvalidRequest);
                }
                Some(model.accounts[*i].clone())
            }
        };
        self.ticket(&mut gate, Request::Dev(action, id))
    }
}
impl Action {
    pub(super) fn wire(&self, id: Option<&WireIdentity>) -> (BridgeCommand, Value, Duration) {
        use Action::*;
        let (command, mut body) = match self {
            Collections { changes, .. } => (
                BridgeCommand::Settings,
                json!({"accountCollections":changes}),
            ),
            #[cfg(feature = "daily")]
            ReadOptimization => (BridgeCommand::Settings, json!({"valorantOptimization":"read"})),
            #[cfg(feature = "daily")]
            WindowsSetting { revision, key } => (BridgeCommand::Settings,
                json!({"valorantOptimization":{"revision":revision,"windows":key}})),
            #[cfg(feature = "daily")]
            SaveOptimization { revision, sync, values, .. } => (
                BridgeCommand::Settings,
                json!({"valorantOptimization":{"revision":revision,"sync":sync,"values":values}}),
            ),
            ApiKey(key) => (BridgeCommand::ApiKey, json!({"key":key})),
            Preference(name, on) => (BridgeCommand::Settings, json!({(*name):on})),
            Remove(_) => (BridgeCommand::RemoveAccount, json!({})),
            Manage(_) => (BridgeCommand::OpenRiotAccount, json!({})),
            Follow(label, follow) => (
                BridgeCommand::ToggleFollow,
                json!({"riotId":label,"follow":follow}),
            ),
            ChangePin => (BridgeCommand::ChangePin, json!({})),
            #[cfg(feature = "daily")]
            Qr(_, path) => (BridgeCommand::ConnectRiotQrImage, match path {
                Some(path) => json!({"source":"file","path":path}),
                None => json!({"source":"clipboard"}),
            }),
            CopyCode(_) => (BridgeCommand::CopyTotp, json!({})),
            EnableMfa(_) => (BridgeCommand::EnableRiotMfa, json!({})),
            Add => (BridgeCommand::AddAccount, json!({"source":"browser"})),
            Local(_) => (BridgeCommand::AddAccount, json!({"source":"local_client"})),
            Mode(mode) => (BridgeCommand::Settings, json!({"gameLaunchMode":mode})),
            DefaultGame(game) => (BridgeCommand::Settings, json!({"favoriteGame":game})),
            Poll => (BridgeCommand::Activity, json!({})),
            Cancel => (BridgeCommand::CancelConnection, json!({})),
            Timeout(minutes) => (BridgeCommand::Settings, json!({"autoLockMinutes":minutes})),
            Motion(on) => (BridgeCommand::Settings, json!({"reduceMotion":on})),
            RefreshIcons(_) => (BridgeCommand::RefreshEquippedIcons, json!({})),
            Refresh | RefreshAccount(_) => (BridgeCommand::Refresh, json!({})),
            Browser(_) => (BridgeCommand::ImportSession, json!({"forceSignIn":true})),
            SignOut(_, true) => (BridgeCommand::SignOutRiot, json!({"closeGame":true})),
            SignOut(_, false) => (BridgeCommand::SignOutRiot, json!({})),
            Connect(_) => (BridgeCommand::ConnectRiotClient, json!({})),
            Launch(_, game) => (BridgeCommand::LaunchFavoriteGame, json!({"game":game})),
            LaunchActive(_, game) => (BridgeCommand::LaunchFavoriteGame, json!({"game":game,"activeOnly":true})),
            Save {
                alias,
                collections,
                favorite,
                icon,
                equipped,
                ..
            } => {
                let mut value = json!({"nickname":alias,"favoriteGame":favorite});
                if let Some(changes) = collections {
                    value["accountCollections"] = changes.clone();
                }
                if let Some(game) = equipped {
                    let name = match game {
                        Game::League => "League of Legends",
                        Game::Valorant => "VALORANT",
                    };
                    value["icon"] = json!({"game":name,"characterId":"@equipped"});
                } else if let Some(choice) = icon {
                    value["icon"] = choice.map_or(Value::Null, |portrait| {
                        let entry = portrait.entry();
                        let game = match entry.game {
                            Game::Valorant => "VALORANT",
                            Game::League => "League of Legends",
                        };
                        json!({"game":game,"characterId":entry.id})
                    });
                }
                (BridgeCommand::SetAccountIcon, value)
            }
        };
        if let Some(handle) = id {
            body["accountId"] = json!(handle.as_wire());
        }
        (command, body, Duration::from_secs(60))
    }
}

#[path = "daily_messages.rs"]
mod messages;
pub(crate) use messages::{ADDED, CONNECTED, LAUNCHED, RENEWED, SAVED, message};

pub(super) fn status(value: &Value) -> &'static str {
    messages::status_key(value["devStatus"].as_str())
}
