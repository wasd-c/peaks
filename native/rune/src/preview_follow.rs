//! Stateful in-memory demo of the real follow IPC contract. Only the three
//! preview fixture identities are accepted; no profiles, filesystem or Riot IO.
use crate::PLAYERS;
use crate::preview_accounts::fixture_case;
use peaks_rune::{bridge_client::BridgeError, bridge_commands::BridgeCommand};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

pub(crate) const WIRE_IDS: [&str; 3] = ["follow-tenz", "follow-lumen", "follow-nori"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Intent {
    Read,
    Toggle(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Ticket {
    pub serial: u64,
    pub epoch: u64,
    pub intent: Intent,
}

pub(crate) fn player_index(name: &str) -> Option<usize> {
    PLAYERS
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name))
}

pub(crate) fn wire(intent: Intent) -> Result<(BridgeCommand, Value), BridgeError> {
    match intent {
        Intent::Read => Ok((BridgeCommand::State, json!({}))),
        Intent::Toggle(index) => Ok((
            BridgeCommand::ToggleWatchlist,
            json!({
                "player": person(index).ok_or(BridgeError::InvalidRequest)?
            }),
        )),
    }
}

fn person(index: usize) -> Option<Value> {
    let p = PLAYERS.get(index)?;
    Some(
        json!({"id":WIRE_IDS[index],"riotId":p.name,"region":p.region,
        "currentRank":p.current,"peakRank":p.peak}),
    )
}

pub(crate) fn project(payload: &Value) -> Result<Vec<usize>, BridgeError> {
    let bad = BridgeError::InvalidResponse;
    if payload["locked"].as_bool() != Some(false) {
        return Err(bad);
    }
    let entries = payload["followed"]
        .as_array()
        .filter(|v| v.len() <= WIRE_IDS.len())
        .ok_or(bad)?;
    let mut list = Vec::new();
    for p in entries {
        let j = p["riotId"].as_str().and_then(player_index).ok_or(bad)?;
        if p["id"].as_str() != Some(WIRE_IDS[j])
            || p["region"].as_str() != Some(PLAYERS[j].region)
            || list.contains(&j)
        {
            return Err(bad);
        }
        list.push(j);
    }
    Ok(list)
}

#[derive(Clone)]
pub(crate) struct Fixture(Arc<Mutex<Vec<usize>>>);
impl Default for Fixture {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(vec![0, 1, 2])))
    }
}

impl Fixture {
    pub fn append_state(&self, reply: &mut Value, locked: bool) {
        let Some(result) = reply.get_mut("result") else {
            return;
        };
        let followed = if locked {
            Vec::new()
        } else {
            self.0.lock().map_or_else(
                |_| Vec::new(),
                |v| {
                    v.iter()
                        .filter_map(|&j| person(j))
                        .map(|mut p| {
                            p["followed"] = json!(true);
                            p
                        })
                        .collect()
                },
            )
        };
        result["followed"] = json!(followed);
    }

    pub fn toggle(&self, fixtures: &Value, gate: &AtomicBool, payload: &Value, id: u64, population:crate::preview_accounts::Population) -> Value {
        let invalid =
            || json!({"id":id,"errorType":"ValueError","error":"Choose a player to watch"});
        let denied = || {
            fixture_case(fixtures,"unlock-required",id).unwrap_or_else(||
            json!({"id":id,"errorType":"PermissionError","error":"Unlock Peaks to continue"}))
        };
        if gate.load(Ordering::Acquire) {
            return denied();
        }
        let p = &payload["player"];
        let Some(j) = p["riotId"].as_str().and_then(player_index) else {
            return invalid();
        };
        if p["id"].as_str() != Some(WIRE_IDS[j]) || p["region"].as_str() != Some(PLAYERS[j].region)
        {
            return invalid();
        }
        let Ok(mut current) = self.0.lock() else {
            return invalid();
        };
        if gate.load(Ordering::Acquire) {
            return denied();
        }
        let mut reply =
            crate::preview_accounts::scoped_account_fixture(fixtures, "state", &json!({}), false, id,population);
        let Some(result) = reply.get_mut("result") else {
            return invalid();
        };
        let note = if let Some(row) = current.iter().position(|&i| i == j) {
            current.remove(row);
            "Removed from Watchlist"
        } else {
            current.push(j);
            "Added to Watchlist"
        };
        result["followed"] = json!(
            current
                .iter()
                .filter_map(|&j| person(j))
                .map(|mut p| {
                    p["followed"] = json!(true);
                    p
                })
                .collect::<Vec<_>>()
        );
        result["operationNotice"] = json!(note);
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_command_shape() {
        let (cmd, p) = wire(Intent::Toggle(0)).unwrap();
        assert_eq!(cmd.as_wire(), "toggle_watchlist");
        assert_eq!(p["player"]["id"], "follow-tenz");
        assert_eq!(p["player"]["riotId"], "quietly#EUW");
        assert!(p.get("playerId").is_none());
        assert_eq!(
            wire(Intent::Read).unwrap(),
            (BridgeCommand::State, json!({}))
        );
    }
    #[test]
    fn fake_state_is_authoritative_and_append_order_matches_electron() {
        let fixture = Fixture::default();
        let data: Value =
            serde_json::from_str(include_str!("../fixtures/bridge-contract.json")).unwrap();
        let gate = AtomicBool::new(false);
        let (_, arg) = wire(Intent::Toggle(0)).unwrap();
        let off = fixture.toggle(&data, &gate, &arg, 1,crate::preview_accounts::Population::Empty);
        assert_eq!(off["result"]["accounts"],json!([]));
        assert_eq!(project(&off["result"]).unwrap(), vec![1, 2]);
        gate.store(true, Ordering::Release);
        let denied = fixture.toggle(&data, &gate, &arg, 2,Default::default());
        assert_eq!(denied["errorType"], "PermissionError");
        gate.store(false, Ordering::Release);
        let on = fixture.toggle(&data, &gate, &arg, 3,Default::default());
        assert_eq!(on["result"]["operationNotice"], "Added to Watchlist");
        assert_eq!(project(&on["result"]).unwrap(), vec![1, 2, 0]);
        assert!(project(&json!({"locked":true,"followed":on["result"]["followed"]})).is_err());
    }
}
