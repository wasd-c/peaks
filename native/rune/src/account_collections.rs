//! An optional, owned-roster projection for the daily account library.
//! Account handles are retained only for equality checks within the current session.
use crate::{identity_projection::WireIdentity, product_watchlist::safe_display_char};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::hash::{BuildHasher, RandomState};

pub(crate) const MAX_ITEMS: usize = 128;
pub(crate) const ICONS: [&str; 12] = [
    "val",
    "tft",
    "lol",
    "folder",
    "trophy",
    "duo",
    "star",
    "gamepad",
    "swords",
    "crosshair",
    "flame",
    "global",
];

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().take(65).count() <= 64
        && name.chars().all(safe_display_char)
}

impl Item {
    pub fn folder(name: String) -> Self {
        // IDs are local, non-secret labels. The database enforces uniqueness.
        let random = RandomState::new();
        let id = format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8));
        Self {
            id,
            name,
            icon: "folder",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Target(WireIdentity);

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Catalog {
    pub items: Vec<Item>,
    pub memberships: Vec<BTreeSet<String>>,
    roster: Vec<WireIdentity>,
}

impl Catalog {
    pub fn project(value: &Value) -> Option<Self> {
        if value["locked"] != false
            || value["dailyAliases"] == true
            || value["settings"]["streamerMode"] != false
        {
            return None;
        }
        let collections = &value["accountCollections"];
        let entries = collections["items"].as_array()?;
        let rows = value["accounts"].as_array()?;
        let groups = collections["memberships"].as_array()?;
        if entries.len() > MAX_ITEMS || rows.len() != groups.len() {
            return None;
        }
        let mut ids = HashSet::new();
        let mut items = Vec::with_capacity(entries.len());
        for entry in entries {
            let id = entry["id"].as_str()?;
            let name = entry["name"].as_str()?;
            let icon = *ICONS.iter().find(|&&k| entry["icon"] == k)?;
            if id.len() != 32
                || !id.bytes().all(|b| b.is_ascii_hexdigit())
                || !ids.insert(id)
                || !valid_name(name)
            {
                return None;
            }
            items.push(Item {
                id: id.to_owned(),
                name: name.to_owned(),
                icon,
            });
        }
        let mut roster = vec![];
        let mut memberships = vec![];
        for (row, group) in rows.iter().zip(groups) {
            // Mirror the owned-only projection used by the account cards.
            if row["owned"] == false {
                continue;
            }
            let group = group.as_array()?;
            if group.len() > items.len() {
                return None;
            }
            let mut selected = BTreeSet::new();
            for id in group {
                let id = id.as_str()?;
                if !ids.contains(id) || !selected.insert(id.to_owned()) {
                    return None;
                }
            }
            memberships.push(selected);
            roster.push(WireIdentity::parse(row["id"].as_str()?)?);
        }
        Some(Self {
            items,
            memberships,
            roster,
        })
    }

    pub fn target(&self, index: usize) -> Option<Target> {
        self.roster.get(index).cloned().map(Target)
    }

    pub fn changes(
        &self,
        items: &[Item],
        index: Option<usize>,
        selected: &BTreeSet<String>,
    ) -> Option<Value> {
        let mut create = vec![];
        let mut update = vec![];
        for item in items {
            let previous = self.items.iter().find(|c| c.id == item.id);
            if previous.is_none() {
                create.push(json!({"id":item.id,"name":item.name}));
            }
            if previous.map_or(item.icon != "folder", |old| old != item) {
                update.push(json!({"id":item.id,"name":item.name,"icon":item.icon}));
            }
        }
        let delete: Vec<_> = self
            .items
            .iter()
            .filter(|c| !items.iter().any(|i| i.id == c.id))
            .map(|c| &c.id)
            .collect();
        let mut patch = json!({});
        if !create.is_empty() {
            patch["create"] = json!(create);
        }
        if !update.is_empty() {
            patch["update"] = json!(update);
        }
        if !delete.is_empty() {
            patch["delete"] = json!(delete);
        }
        if let Some(i) = index
            && self.memberships.get(i)? != selected
        {
            patch["memberships"] = json!(selected);
        }
        (patch != json!({})).then_some(patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Value {
        json!({"locked":false,"settings":{"streamerMode":false},
            "accounts":[{"id":"one","owned":true},{"id":"external","owned":false},{"id":"two","owned":true}],
            "accountCollections":{"items":[{"id":"00000000000000000000000000000001","name":"Ranked","icon":"val"}],
            "memberships":[["00000000000000000000000000000001"],[],[]]}})
    }
    #[test]
    fn projection_keeps_owned_order_and_rejects_stale_or_private_data() {
        let mut v = fixture();
        let c = Catalog::project(&v).unwrap();
        assert_eq!(c.memberships.len(), 2);
        assert!(c.memberships[1].is_empty());
        v["accounts"].as_array_mut().unwrap().swap(0, 2);
        assert!(c.target(0) != Catalog::project(&v).unwrap().target(0));
        for key in ["locked", "dailyAliases"] {
            let mut private = fixture();
            private[key] = json!(true);
            assert!(Catalog::project(&private).is_none());
        }
        v["settings"]["streamerMode"] = json!(true);
        assert!(Catalog::project(&v).is_none());
        for value in [json!("unknown"), json!("bad\nname")] {
            let mut bad = fixture();
            bad["accountCollections"]["memberships"][0][0] = value;
            assert!(Catalog::project(&bad).is_none());
        }
    }
    #[test]
    fn create_then_customize_within_a_draft_preserves_other_memberships() {
        let c = Catalog::project(&fixture()).unwrap();
        let mut items = c.items.clone();
        let mut selected = c.memberships[0].clone();
        assert!(c.changes(&items, Some(0), &selected).is_none());
        let mut folder = Item::folder("Smurfs".into());
        assert_eq!(folder.icon, "folder");
        selected.insert(folder.id.clone());
        items.push(folder.clone());
        let patch = c.changes(&items, Some(0), &selected).unwrap();
        assert_eq!(patch["memberships"].as_array().unwrap().len(), 2);
        assert_eq!(patch["create"][0], json!({"id":folder.id,"name":"Smurfs"}));
        assert!(patch.get("update").is_none());
        folder.icon = "tft";
        items[1] = folder;
        let patch = c.changes(&items, Some(0), &selected).unwrap();
        assert_eq!(patch["update"][0]["icon"], "tft");
        assert_eq!(
            c.changes(&c.items, Some(0), &BTreeSet::new()).unwrap(),
            json!({"memberships":[]})
        );
    }
}
