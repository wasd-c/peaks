//! The in-process demo peer stores only edited public appearance fields and
//! tombstones. It never writes files, reads user profiles, or starts Riot.
use crate::preview_account_edit::{self as edit, AccountKey, Error, Favorite};
use serde_json::Value;

#[derive(Default, Clone)]
pub(crate) struct Changes {
    saved: [Option<Value>; 4],
    removed: u8,
}

impl Changes {
    pub(crate) fn removed(&self, key: AccountKey) -> bool {
        self.removed & (1 << key.index()) != 0
    }

    pub(crate) fn favorite(&self, key: Option<AccountKey>) -> Favorite {
        key.and_then(|key| self.saved[key.index()].as_ref())
            .and_then(|row| Favorite::parse(&row["favoriteGame"]).ok())
            .unwrap_or_default()
    }

    pub(crate) fn stamp(&self, state: &mut Value) {
        if state["locked"] != false {
            return;
        }
        if let Some(rows) = state.get_mut("accounts").and_then(Value::as_array_mut) {
            rows.retain(|row| {
                AccountKey::from_wire(row["id"].as_str().unwrap_or_default())
                    .is_none_or(|key| !self.removed(key))
            });
            for row in rows {
                let Some(key) = AccountKey::from_wire(row["id"].as_str().unwrap_or_default())
                else {
                    continue;
                };
                let Some(saved) = &self.saved[key.index()] else {
                    continue;
                };
                for name in ["nickname", "favoriteGame", "accountIcon"] {
                    if let Some(value) = saved.get(name) {
                        row[name] = value.clone();
                    } else if let Some(fields) = row.as_object_mut() {
                        fields.remove(name);
                    }
                }
            }
        }
        for name in ["activeAccountId", "openedAccountId"] {
            if state[name]
                .as_str()
                .and_then(AccountKey::from_wire)
                .is_some_and(|key| self.removed(key))
            {
                state[name] = Value::Null;
            }
        }
    }

    pub(crate) fn apply(
        &mut self,
        command: &str,
        payload: &Value,
        state: &mut Value,
        locked: bool,
        normalize: edit::NicknameValidator,
    ) -> Result<(), Error> {
        if locked {
            return Err(Error::Locked);
        }
        let target = payload["accountId"]
            .as_str()
            .and_then(AccountKey::from_wire)
            .ok_or(Error::Missing)?;
        self.stamp(state);
        edit::apply_wire(command, payload, state, locked, normalize)?;
        if command == "remove_account" {
            self.removed |= 1 << target.index();
            self.saved[target.index()] = None;
        } else {
            let item = state["accounts"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["id"] == target.wire()))
                .ok_or(Error::BadAck)?;
            self.saved[target.index()] = Some(Value::Object(
                ["nickname", "favoriteGame", "accountIcon"]
                    .into_iter()
                    .filter_map(|name| item.get(name).map(|v| (name.to_string(), v.clone())))
                    .collect(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seeded() -> Value {
        json!({"locked":false,"activeAccountId":"account-a","accounts":[
            {"id":"account-a","owned":true},
            {"id":"account-b","owned":true}
        ]})
    }

    #[test]
    fn favorite_and_tombstone_survive_independent_snapshots_without_affecting_other_account() {
        let mut peer = Changes::default();
        let mut one = seeded();
        let a = AccountKey::from_index(0).unwrap();
        peer.apply(
            "set_account_icon",
            &json!({"accountId":"account-a","icon":null,"nickname":" demo ",
            "favoriteGame":"Teamfight Tactics"}),
            &mut one,
            false,
            crate::account_nickname::normalize_nickname,
        )
        .unwrap();
        assert_eq!(
            peer.favorite(Some(a)),
            Favorite::Game(crate::preview_account_launch::Game::Tft)
        );
        let mut two = seeded();
        peer.stamp(&mut two);
        assert_eq!(two["accounts"][0]["nickname"], "demo");
        assert_eq!(two["accounts"][1]["id"], "account-b");
        peer.apply(
            "remove_account",
            &json!({"accountId":"account-a"}),
            &mut two,
            false,
            crate::account_nickname::normalize_nickname,
        )
        .unwrap();
        let mut three = seeded();
        peer.stamp(&mut three);
        assert_eq!(three["accounts"], json!([{"id":"account-b","owned":true}]));
        assert!(three["activeAccountId"].is_null());
        assert_eq!(
            peer.apply(
                "remove_account",
                &json!({"accountId":"account-a"}),
                &mut three,
                false,
                crate::account_nickname::normalize_nickname
            ),
            Err(Error::Missing)
        );
    }

    #[test]
    fn locked_request_never_deletes_the_checked_fixture() {
        let mut peer = Changes::default();
        let mut one = seeded();
        assert_eq!(
            peer.apply(
                "remove_account",
                &json!({"accountId":"account-a"}),
                &mut one,
                true,
                crate::account_nickname::normalize_nickname
            ),
            Err(Error::Locked)
        );
        assert_eq!(one, seeded());
        assert!(!peer.removed(AccountKey::from_index(0).unwrap()));
    }
}
