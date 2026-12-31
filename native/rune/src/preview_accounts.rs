//! Fixture-only account operations. These use known PeaksBridge envelopes,
//! without starting Riot, reading a profile, or collecting an unlock code.

use peaks_rune::{bridge_client::BridgeError, bridge_commands::BridgeCommand};
use serde_json::{Value, json};
use crate::live_preview::{Live, Scene};
use crate::preview_privacy_settings::Interval;
use crate::preview_app_preferences::{Change,Preferences};
use crate::preview_account_launch::{Outcome,Request};

// The standard fixtures are unchanged. First-add starts with its own closed,
// process-local population and never reads the installed user's account store.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Population {
    #[default]
    Seeded,
    Empty,
}

impl Population {
    pub fn seeded(self) -> bool { self == Self::Seeded }

    pub fn owns(self, operation: Operation) -> bool {
        if self.seeded() { return true; }
        !matches!(operation, Operation::Activity(_) | Operation::DemoActivity(_)
            | Operation::DemoLaunch(_) | Operation::DemoSignOut(_) | Operation::PreviewLaunch
            | Operation::PreviewClose)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Operation {
    Snapshot,
    LiveSnapshot(Scene),
    Activity(&'static str),
    PrivacyInterval(Interval),
    AppPreference(Change),
    DemoLaunch(Request),
    DemoSignOut(usize),
    DemoActivity(crate::post_match_preview::Sample),
    LockedStatus,
    PreviewLaunch,
    PreviewClose,
}

impl Operation {
    pub fn allowed(self, locked: bool) -> bool {
        match self {
            Self::Snapshot => true,
            Self::Activity(_) | Self::LiveSnapshot(_) | Self::PrivacyInterval(_) | Self::AppPreference(_)
                | Self::DemoLaunch(_) | Self::DemoSignOut(_) | Self::DemoActivity(_) => !locked,
            _ => locked,
        }
    }

    pub fn request(self) -> (BridgeCommand, Value) {
        match self {
            Self::Snapshot | Self::LiveSnapshot(_) => (BridgeCommand::State, json!({})),
            Self::Activity(account) => (
                BridgeCommand::AccountActivity, json!({"accountId": account}),
            ),
            Self::PrivacyInterval(interval) => (BridgeCommand::Settings, interval.payload()),
            Self::AppPreference(change) => (BridgeCommand::Settings, change.payload()),
            Self::DemoLaunch(request) => request.request(),
            Self::DemoSignOut(account) => (BridgeCommand::SignOutRiot,
                json!({"accountId":crate::preview_account_launch::wire_account(account).unwrap_or_default(), "closeGame":false})),
            Self::DemoActivity(_) => (BridgeCommand::Activity,json!({})),
            Self::LockedStatus => (BridgeCommand::LockedRiotStatus, json!({})),
            Self::PreviewLaunch => (
                BridgeCommand::LaunchLockedGame,
                json!({"accountId":"account-synthetic","game":"VALORANT"}),
            ),
            Self::PreviewClose => (
                BridgeCommand::CloseLockedGame, json!({"game":"VALORANT"}),
            ),
        }
    }

    pub fn project(self, result: Value) -> Result<AccountResult, BridgeError> {
        fn count(value: &Value, key: &str) -> Result<usize, BridgeError> {
            let entries = value.get(key).and_then(Value::as_array).ok_or(BridgeError::InvalidResponse)?;
            (entries.len() <= 1000).then_some(entries.len()).ok_or(BridgeError::InvalidResponse)
        }
        let invalid = BridgeError::InvalidResponse;
        match self {
            Self::Snapshot | Self::PrivacyInterval(_) | Self::AppPreference(_) => {
                let locked = result["locked"].as_bool().ok_or(invalid)?;
                let interval = Interval::project(&result).map_err(|_| invalid)?;
                if matches!(self, Self::PrivacyInterval(expected) if locked || expected != interval) {
                    return Err(invalid);
                }
                let minutes = u64::from(interval.minutes());
                let seconds = result["settings"]["clipboardClearSeconds"].as_u64().ok_or(invalid)?;
                let launcher = result["riotClient"]["detected"].as_bool().ok_or(invalid)?;
                let game = result["gameDetected"].as_bool().ok_or(invalid)?;
                if minutes > 1440 || seconds > 3600 {
                    return Err(invalid);
                }
                let current_match = result["currentMatch"].as_object().ok_or(invalid)?;
                let prefs=Preferences::project(&result)?;
                if matches!(self, Self::AppPreference(change) if locked || !change.matches(prefs)) { return Err(invalid); }
                let active=match result.get("activeAccountId") {
                    None=>None,
                    Some(Value::Null)=>Some(None),
                    Some(v) if v.as_str()==Some(crate::preview_account_enrollment::NEW_ACCOUNT_ID)=>Some(Some(3)),
                    Some(v)=>Some(Some(v.as_str().and_then(crate::preview_account_launch::parse_account).ok_or(invalid)?)),
                };
                let owned_accounts=if locked {None}else{result.get("accounts").and_then(Value::as_array).map(|rows|
                    rows.iter().filter_map(|row| row["id"].as_str().and_then(crate::preview_account_edit::AccountKey::from_wire))
                        .fold(0u8, |mask,key|mask|(1u8<<key.index()))
                )};
                Ok(AccountResult::Snapshot(Snapshot {
                    owned_accounts,
                    locked,
                    has_match_data: !current_match.is_empty(),
                    auto_lock_minutes: minutes,
                    clipboard_clear_seconds: seconds,
                    launcher_detected: launcher,
                    game_detected: game,
                    prefs,
                    active,
                }))
            }
            Self::DemoLaunch(request) => request.project(result).map(AccountResult::DemoLaunch),
            Self::DemoSignOut(account) if result["locked"]==false && result.get("activeAccountId")==Some(&Value::Null)
                && result["operationNotice"]=="Signed out of Riot Client" && result.get("confirmationRequired").is_none()
                && crate::preview_account_launch::wire_account(account).is_some() => Ok(AccountResult::DemoSignedOut(account)),
            Self::DemoSignOut(_) => Err(invalid),
            Self::LiveSnapshot(scene) => Ok(AccountResult::Live(std::sync::Arc::new(Live::project(scene, &result)?))),
            Self::DemoActivity(_) if result["locked"] == false => Ok(AccountResult::DemoActivity(Box::new(result))),
            Self::DemoActivity(_) => Err(invalid),
            Self::Activity(account) => Ok(AccountResult::Activity {
                matches: count(&result, "matches")?,
                days: count(&result, "connectionDays")?,
                identities: count(&result, "identities")?,
                ranks: count(&result, "ranks")?,
                analytics: if account == "account-a" {
                    Some(std::sync::Arc::new(crate::preview_riot_profile::project(account, &result).ok_or(invalid)?))
                } else {None},
            }),
            Self::LockedStatus => peaks_rune::locked_session::LockedStatus::project(&result).map(AccountResult::LockedStatus),
            Self::PreviewLaunch => {
                if result["gameLaunchPending"].as_bool() != Some(false)
                    || !result["operationNotice"].is_string()
                {
                    return Err(invalid);
                }
                Ok(AccountResult::LaunchUnavailable)
            }
            Self::PreviewClose => Ok(AccountResult::Closed {
                games: count(&result, "runningGames")?,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Snapshot {
    pub owned_accounts:Option<u8>,
    pub locked: bool,
    pub has_match_data: bool,
    pub auto_lock_minutes: u64,
    pub clipboard_clear_seconds: u64,
    pub launcher_detected: bool,
    pub game_detected: bool,
    pub prefs: Preferences,
    pub active: Option<Option<usize>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AccountResult {
    Snapshot(Snapshot),
    Live(std::sync::Arc<Live>),
    DemoActivity(Box<Value>),
    DemoLaunch(Outcome),
    DemoSignedOut(usize),
    Activity { matches: usize, days: usize, identities: usize, ranks: usize,
               analytics: Option<std::sync::Arc<crate::preview_riot_profile::Activity>> },
    LockedStatus(peaks_rune::locked_session::LockedStatus),
    LaunchUnavailable,
    Closed { games: usize },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AccountJob {
    pub id: u64,
    pub epoch: u64,
    pub operation: Operation,
}

#[derive(Default)]
pub(crate) enum AccountPhase {
    #[default]
    Idle,
    Pending(AccountJob),
    Ready(AccountJob, AccountResult),
    Failed(AccountJob),
}

impl AccountPhase {
    pub fn operation(&self) -> Option<Operation> {
        match self {
            Self::Idle => None,
            Self::Pending(job) | Self::Ready(job, _) | Self::Failed(job) => Some(job.operation),
        }
    }
}

pub(crate) fn fixture_case(fixtures: &Value, name: &str, id: u64) -> Option<Value> {
    let mut reply = fixtures.get("cases")?.as_array()?.iter()
        .find(|case| case["name"] == name)?
        .get("response")?.clone();
    reply.get_mut("id").map(|field| *field = json!(id))?;
    Some(reply)
}

pub(crate) fn locked_status_fixture(fixtures: &Value, id: u64, active: bool) -> Value {
    if active {
        fixture_case(fixtures, "private-badge", id).unwrap_or_else(||
            json!({"id":id,"errorType":"TypeError","error":"Missing locked status fixture"}))
    } else {
        json!({"id":id,"result":{"account":null,"sessionState":"signed_out","runningGames":[],"gameLaunchPending":false,"gameLaunchUpdate":null}})
    }
}

pub(crate) fn scoped_account_fixture(
    fixtures: &Value,
    command: &str,
    payload: &Value,
    locked: bool,
    id: u64,
    population: Population,
) -> Value {
    let known = |name| fixture_case(fixtures, name, id).unwrap_or_else(|| {
        json!({"id": id, "errorType":"TypeError","error":"Missing fixture"})
    });
    let bad = || json!({"id": id,"errorType":"ValueError","error":"Invalid fixture account operation"});
    match BridgeCommand::from_wire(command) {
        Some(BridgeCommand::State) => {
            let mut reply = known("locked-snapshot");
            if let Some(flag) = reply.get_mut("result").and_then(|state| state.get_mut("locked")) {
                *flag = json!(locked);
            }
            // Same three source-controlled demo cards as account_view, not a local account database.
            if !locked && let Some(result)=reply.get_mut("result") {
                if !population.seeded() {
                    result["accounts"]=json!([]);
                    result["activeAccountId"]=Value::Null;
                    return reply;
                }
                result["accounts"]=json!([
                    {"id":"account-a","riotId":"Aurélïne#EUW","owned":true,"connected":true,"canConnectQr":true,"hasTotp":true},
                    {"id":"account-b","riotId":"peaks#0001","owned":true,"connected":false,"canConnectQr":false,"hasTotp":true},
                    {"id":"account-c","riotId":"serein#quiet","owned":true,"connected":true,"canConnectQr":true,"hasTotp":false}
                ]);
            }
            reply
        }
        Some(BridgeCommand::AccountActivity) if locked => known("unlock-required"),
        Some(BridgeCommand::AccountActivity) if !population.seeded() => bad(),
        Some(BridgeCommand::AccountActivity) => match payload["accountId"].as_str() {
            Some("account-a") => crate::preview_riot_profile::fixture_result("account-a")
                .map_or_else(bad, |result| json!({"id":id,"result":result})),
            Some("account-b" | "account-c" | "account-synthetic") => known("profile-history"),
            _ => bad(),
        },
        Some(BridgeCommand::LockedRiotStatus | BridgeCommand::LaunchLockedGame | BridgeCommand::CloseLockedGame)
            if !locked => known("lock-required"),
        // Always use the privacy-safe fixture while the preview is locked.
        Some(BridgeCommand::LockedRiotStatus) => locked_status_fixture(fixtures, id, population.seeded()),
        Some(BridgeCommand::LaunchLockedGame | BridgeCommand::CloseLockedGame) if !population.seeded() => bad(),
        Some(BridgeCommand::LaunchLockedGame) => {
            if payload["accountId"] == "account-synthetic" && payload["game"] == "VALORANT" {
                known("preview-launch")
            } else {
                known("invalid-game")
            }
        }
        Some(BridgeCommand::CloseLockedGame) if payload["game"] == "VALORANT" => known("preview-close"),
        Some(BridgeCommand::CloseLockedGame) => bad(),
        _ => json!({"id": id, "errorType":"NotImplementedError","error":"Unsupported fixture command"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cases() -> Value {
        serde_json::from_str(include_str!("../fixtures/bridge-contract.json")).unwrap()
    }

    #[test]
    fn account_activity_uses_only_counts_defined_by_the_existing_contract() {
        let reply = fixture_case(&cases(), "profile-history", 5).unwrap();
        assert_eq!(
            Operation::Activity("account-synthetic").project(reply["result"].clone()),
            Ok(AccountResult::Activity { matches: 0, days: 0, identities: 0, ranks: 0, analytics: None })
        );
        let malformed = json!({"matches":[],"connectionDays":[],"identities":"not-an-array","ranks":[]});
        assert_eq!(
            Operation::Activity("account-synthetic").project(malformed),
            Err(BridgeError::InvalidResponse)
        );
    }

    #[test]
    fn even_a_nonprivate_snapshot_never_surfaces_an_identity_while_locked() {
        let reply = fixture_case(&cases(), "badge", 6).unwrap();
        assert!(reply["result"]["account"]["riotId"].is_string());
        let shown = Operation::LockedStatus.project(reply["result"].clone()).unwrap();
        assert_eq!(shown, AccountResult::LockedStatus(peaks_rune::locked_session::LockedStatus { session: peaks_rune::locked_session::RiotSession::Active, running_games: 0 }));
        assert!(!format!("{shown:?}").contains("雪"));
    }
}
