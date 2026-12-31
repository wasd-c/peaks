//! Safe projections; no raw identity or JSON leaves the production worker.
use crate::product_account_readiness::AccountReadiness;
#[cfg(feature = "product-read-ui")]
use crate::product_account_card::AccountCard;
use crate::product_game_launch::{self, GameLaunchProgress};
use crate::product_reduce_motion::ReduceMotionPreference;
use crate::product_watchlist::{self, FollowedPlayer};
use crate::{
    bridge_client::BridgeError, identity_projection::WireIdentity, product_match_contract::MatchId,
};
use serde_json::Value;

const MAX_ACCOUNTS: usize = 256;
const MAX_ROWS: usize = 20_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Vault {
    Locked,
    Unlocked,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PinMode {
    Create,
    Confirm,
    Unlock,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActivitySummary {
    pub matches: usize,
    pub connection_days: usize,
    pub identity_observations: usize,
    pub rank_observations: usize,
}

pub(super) struct Model {
    #[cfg(feature="dev-vault")]
    pub(super) desktop:super::dev::Desktop,
    #[cfg(feature = "dev-vault")]
    pub(super) dev_status: &'static str,
    #[cfg(feature = "dev-vault")]
    pub(super) dev_busy: bool,
    pub(super) vault: Vault,
    pub(super) pin_mode: PinMode,
    pub(super) streamer: bool,
    pub(super) accounts: Vec<WireIdentity>,
    #[cfg(feature = "product-read-ui")]
    pub(super) account_cards: Vec<Option<AccountCard>>,
    pub(super) reduce_motion: ReduceMotionPreference,
    #[cfg(feature = "product-read-ui")]
    pub(super) game_preferences: crate::product_game_preferences::GamePreferences,
    #[cfg(feature = "product-read-ui")]
    pub(super) settings_preferences: crate::product_settings_snapshot::SettingsSnapshot,
    // Same positions as accounts; no readiness for an unowned/hidden row.
    pub(super) readiness: Vec<AccountReadiness>,
    pub(super) active: Option<usize>,
    pub(super) game_launch: Option<GameLaunchProgress>,
    pub(super) watchlist: Option<Vec<FollowedPlayer>>,
    #[cfg(feature = "product-read-ui")]
    pub(super) recent_searches: Option<Vec<String>>,
    #[cfg(feature = "product-read-ui")]
    pub(super) live: crate::product_live_snapshot::LiveState,
}

fn minted(value: &Value) -> Result<WireIdentity, BridgeError> {
    let id = value.as_str().ok_or(BridgeError::InvalidResponse)?;
    let uuid = id
        .strip_prefix("account-")
        .ok_or(BridgeError::InvalidResponse)?;
    if uuid.len() != 36
        || uuid.bytes().enumerate().any(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b != b'-'
            } else {
                !(b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            }
        })
    {
        return Err(BridgeError::InvalidResponse);
    }
    WireIdentity::parse(id).ok_or(BridgeError::InvalidResponse)
}

pub(super) fn project_state(value: &Value) -> Result<Model, BridgeError> {
    let invalid = BridgeError::InvalidResponse;
    let vault = match value["locked"].as_bool().ok_or(invalid)? {
        true => Vault::Locked,
        false => Vault::Unlocked,
    };
    let pin_mode = match value["pinMode"].as_str() {
        Some("create") => PinMode::Create,
        Some("confirm") => PinMode::Confirm,
        Some("unlock") => PinMode::Unlock,
        _ => return Err(invalid),
    };
    let has_passcode = value["hasPasscode"].as_bool().ok_or(invalid)?;
    if pin_mode == PinMode::Unlock && !has_passcode {
        return Err(invalid);
    }
    let streamer = value["settings"]["streamerMode"].as_bool().ok_or(invalid)?;
    // Only the daily redacted transport may display a streamed roster. Other
    // transports retain the full privacy curtain. Fail closed on mixed payloads.
    #[cfg(feature="daily")]
    let streamer=streamer && !(value["dailyAliases"]==true &&
        value["followed"].as_array().is_some_and(Vec::is_empty) &&
        value["searchHistory"].as_array().is_some_and(Vec::is_empty) &&
        value["accounts"].as_array().is_some_and(|rows|rows.iter().enumerate().all(|(i,r)|
            r.get("riotId").is_none() && r.get("accountIcon").is_none() && r["nickname"]==format!("Joueur {}",i+1))));
    // A bad optional preference doesn't prevent a user from seeing lock
    // state, nor does it become permission to persist a replacement value.
    let reduce_motion =
        ReduceMotionPreference::project_state(value).unwrap_or(ReduceMotionPreference::Missing);
    let rows = value["accounts"].as_array().ok_or(invalid)?;
    if rows.len() > MAX_ACCOUNTS {
        return Err(invalid);
    }
    let active = value.get("activeAccountId").ok_or(invalid)?;
    if vault == Vault::Locked {
        if !rows.is_empty()
            || !active.is_null()
            || value["currentMatch"]
                .as_object()
                .is_none_or(|m| !m.is_empty())
            || ["followed", "searchHistory"]
                .iter()
                .any(|k| value[*k].as_array().is_none_or(|rows| !rows.is_empty()))
        {
            return Err(invalid);
        }
        return Ok(Model {
            #[cfg(feature = "dev-vault")]
            dev_status: if value["devStatus"] == "current_pin" { "current_pin" } else { "" },
            #[cfg(feature = "dev-vault")]
            dev_busy: false,
            #[cfg(feature="dev-vault")]
            desktop: Default::default(),
            vault,
            pin_mode,
            streamer,
            accounts: vec![],
            #[cfg(feature = "product-read-ui")]
            account_cards: vec![],
            reduce_motion,
            #[cfg(feature = "product-read-ui")]
            game_preferences: Default::default(),
            #[cfg(feature = "product-read-ui")]
            settings_preferences: Default::default(),
            readiness: vec![],
            active: None,
            game_launch: None,
            watchlist: None,
            #[cfg(feature = "product-read-ui")]
            recent_searches: None,
            #[cfg(feature = "product-read-ui")]
            live: Default::default(),
        });
    }
    if pin_mode != PinMode::Unlock || !has_passcode {
        return Err(invalid);
    }
    let mut seen = std::collections::HashSet::with_capacity(rows.len());
    let mut accounts = Vec::with_capacity(rows.len());
    #[cfg(feature = "product-read-ui")]
    let mut account_cards = Vec::with_capacity(rows.len());
    let mut readiness = Vec::with_capacity(rows.len());
    for row in rows {
        let id = minted(&row["id"])?;
        if !seen.insert(id.clone()) {
            return Err(invalid);
        }
        match row.get("owned") {
            None | Some(Value::Bool(true)) => {
                accounts.push(id);
                if !streamer {
                    readiness.push(AccountReadiness::project(row));
                    #[cfg(feature = "product-read-ui")]
                    account_cards.push(AccountCard::project(row));
                }
            }
            Some(Value::Bool(false)) => {}
            _ => return Err(invalid),
        }
    }
    let active = if active.is_null() {
        None
    } else {
        let id = minted(active)?;
        if !seen.contains(&id) {
            return Err(invalid);
        }
        accounts.iter().position(|v| v == &id)
    };
    // Legacy rows may carry an account handle without confirming ownership.
    // They can still appear anonymously in Accounts, but never expose Live.
    #[cfg(feature = "product-read-ui")]
    let live = if !streamer && active.and_then(|i| account_cards.get(i)).is_some_and(Option::is_some) {
        crate::product_live_snapshot::LiveState::project(value)
    } else if cfg!(feature="daily") && !streamer && value["desktop"].is_object()
        && value["gameDetected"] == false && value["currentMatch"].as_object().is_some_and(|m| m.is_empty()) {
        crate::product_live_snapshot::LiveState::Empty
    } else {
        Default::default()
    };
    Ok(Model {
        #[cfg(feature = "dev-vault")]
        dev_status: super::dev::status(value),
        #[cfg(feature="dev-vault")]
        desktop:if streamer{Default::default()}else{super::dev::Desktop::project(value)},
        #[cfg(feature = "dev-vault")]
        dev_busy: matches!(value["devStatus"].as_str(),Some("busy"|"switch"|"browser"|"checking_client"|"mfa"|"mfa_browser")),
        vault,
        pin_mode,
        streamer,
        accounts,
        #[cfg(feature = "product-read-ui")]
        account_cards,
        reduce_motion,
        #[cfg(feature = "product-read-ui")]
        game_preferences: if streamer { Default::default() } else { crate::product_game_preferences::GamePreferences::project(value) },
        #[cfg(feature = "product-read-ui")]
        settings_preferences: if streamer { Default::default() } else { crate::product_settings_snapshot::SettingsSnapshot::project(value) },
        readiness,
        active,
        game_launch: if streamer {
            None
        } else {
            product_game_launch::project(value)
        },
        watchlist: if streamer { None } else { product_watchlist::project(value) },
        #[cfg(feature = "product-read-ui")]
        recent_searches: if streamer { None } else { super::search::project_recent(value) },
        #[cfg(feature = "product-read-ui")]
        live,
    })
}

/// The lock response must be state for the still-configured, concealed
/// vault. The sidecar may keep a game launch pending after a lock; this
/// neither means launch nor indicates a failed lock.
pub(super) fn project_vault_lock(value: &Value) -> Result<Model, BridgeError> {
    let model = project_state(value)?;
    if model.vault != Vault::Locked
        || model.pin_mode != PinMode::Unlock
        || value["gameDetected"] != false
        || value.get("gameLaunchUpdate") != Some(&Value::Null)
        || value["settings"]["riotApiConfigured"] != false
        || value["riotClient"]["detected"] != false
    {
        return Err(BridgeError::InvalidResponse);
    }
    Ok(model)
}

// Board ordering comes from profile_history.py. Preserve each index even
// when a legacy row has no valid recorded-match ID. These strings are never
// part of an Observation or returned by a receipt.
use crate::product_history_paging::ArchiveReadMode;

pub(super) struct ActivityData {
    #[cfg(feature="daily")]
    pub(super) metrics:[super::HistoryMetrics;4],
    #[cfg(feature="dev-vault")]
    pub(super) ranks:Vec<(u64,crate::product_watchlist::Rank)>,
    pub(super) summary: ActivitySummary,
    pub(super) recorded: Vec<Option<MatchId>>,
    pub(super) recorded_games: Vec<Option<crate::product_match_contract::MatchGame>>,
    pub(super) activity_summaries: Vec<Option<Box<super::ArchiveSummary>>>,
    pub(super) archive_mode: ArchiveReadMode,
}

pub(super) fn project_activity(value: &Value) -> Result<ActivityData, BridgeError> {
    let count = |key| {
        value[key]
            .as_array()
            .map(Vec::len)
            .filter(|n| *n <= MAX_ROWS)
            .ok_or(BridgeError::InvalidResponse)
    };
    let summary = ActivitySummary {
        matches: count("matches")?,
        connection_days: count("connectionDays")?,
        identity_observations: count("identities")?,
        rank_observations: count("ranks")?,
    };
    let matches = value["matches"]
        .as_array()
        .ok_or(BridgeError::InvalidResponse)?;
    let mut ids = std::collections::HashSet::with_capacity(summary.matches);
    let mut recorded = Vec::with_capacity(summary.matches);
    let mut recorded_games = Vec::with_capacity(summary.matches);
    let mut activity_summaries = Vec::with_capacity(summary.matches);
    use crate::product_match_contract::MatchGame;
    #[cfg(feature="daily")]
    let mut metrics=[super::HistoryMetrics::default();4];
    for row in matches {
        let text = row["id"].as_str();
        let id = text.and_then(|id| MatchId::parse(id).ok());
        if let (Some(_), Some(text)) = (&id, text)
            && !ids.insert(text)
        {
            return Err(BridgeError::InvalidResponse);
        }
        let lightweight = id.as_ref()
            .and_then(|_| super::activity_summary::project(row))
            .map(Box::new);
        activity_summaries.push(lightweight);
        #[cfg(feature="daily")]
        if id.is_some() {
            let i=match row["game"].as_str(){
                Some("VALORANT")=>1,Some("League of Legends")=>2,Some("Teamfight Tactics")=>3,_=>0
            };
            let duration=row["durationSeconds"].as_u64().filter(|n|*n<=86400).unwrap_or_default();
            metrics[0].seconds+=duration;
            if i!=0 {
                let m=&mut metrics[i];
                m.seconds+=duration;
                match row["result"].as_str(){
                    Some("win"|"top_2"|"top_4")=>{m.wins+=1;m.outcomes+=1;}
                    Some("loss"|"draw"|"placement")=>m.outcomes+=1,
                    _=>{}
                }
                if let Some(n)=row["delta"].as_str().and_then(|v|v.parse::<i64>().ok()).filter(|n|n.unsigned_abs()<=1_000_000) {
                    *m.delta.get_or_insert(0)+=n;
                }
            }
        }
        recorded.push(id);
        // profile_history.py emits canonical game labels. Retain only the
        // typed classification alongside the opaque matching position;
        // never copy arbitrary row/provider values into the filter.
        recorded_games.push(match row["game"].as_str() {
            Some("VALORANT") => Some(MatchGame::Valorant),
            Some("League of Legends") => Some(MatchGame::League),
            Some("Teamfight Tactics") => Some(MatchGame::Tft),
            _ => None,
        });
    }
    let archive_mode = ArchiveReadMode::from_activity(value)?;
    Ok(ActivityData {
        #[cfg(feature="daily")]
        metrics,
        #[cfg(feature="dev-vault")]
        ranks:value["ranks"].as_array().into_iter().flatten().take(1200).filter_map(|row|{
            let at=row["observedAt"].as_f64()?;
            if !(1.0..=253402300799999.).contains(&at){return None;}
            let rank=crate::product_watchlist::project_rank(row,&[MatchGame::League,MatchGame::Tft,MatchGame::Valorant])?;
            (rank.tier>0 && rank.rating.is_some()).then_some((at as u64,rank))
        }).collect(),
        summary,
        recorded,
        recorded_games,
        activity_summaries,
        archive_mode,
    })
}
