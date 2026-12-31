//! Lightweight database summary projection for the real account_activity DTO.
//! Full score and player statistics are deliberately absent here. Never infer
//! them, retain raw provider fields, or grant an account/match from a label.
use super::{ArchiveSummary, MatchField, MatchGame, MatchResult};
use serde_json::Value;

pub(super) fn project(row: &Value) -> Option<ArchiveSummary> {
    let source = row.as_object()?;
    // The Python repository emits these exact shape/canonical fields even
    // when metadata is null. A minimal/legacy receipt without them remains
    // on the established detailed report retrieval path.
    let game = match source.get("game")?.as_str()? {
        "VALORANT" => MatchGame::Valorant,
        "League of Legends" => MatchGame::League,
        "Teamfight Tactics" => MatchGame::Tft,
        _ => return None,
    };
    let result = match source.get("result")?.as_str()? {
        "win" => MatchResult::Win,
        "loss" => MatchResult::Defeat,
        "draw" => MatchResult::Draw,
        "top_4" => MatchResult::TopFour,
        "top_2" => MatchResult::TopTwo,
        "placement" => MatchResult::Placement,
        "unknown" => MatchResult::Other,
        _ => return None,
    };
    // profile_history.py serializes Python datetime.timestamp()*1000 as a
    // float. Match the rounded millisecond contract of bridge._played_timestamp.
    let stamp = source.get("playedAtTimestamp")?.as_f64()?;
    if !stamp.is_finite() || !(1.0..=253_402_300_799_999.0).contains(&stamp) {
        return None;
    }
    let duration = field(source.get("durationSeconds")?, |v| {
        v.as_u64().filter(|n| *n <= 86_400)
    })?;
    let delta = field(source.get("delta")?, |v| {
        // This is the repository's raw integer rendered as a string, not a
        // full report's formatted points. Exact parse prevents untrusted copy.
        let text = v.as_str()?;
        let points = text.parse::<i64>().ok()?;
        if points.unsigned_abs() > 1_000_000 || points.to_string() != text {
            return None;
        }
        let unit = if game == MatchGame::Valorant {
            "RR"
        } else {
            "LP"
        };
        Some(format!("{points:+} {unit}"))
    })?;
    Some(ArchiveSummary {
        #[cfg(feature = "dev-vault")]
        personal: Default::default(),
        game: MatchField::Value(game),
        result: MatchField::Value(result),
        mode: field(source.get("mode")?, |v| known_label(game, true, v))?,
        map: field(source.get("map")?, |v| known_label(game, false, v))?,
        score: MatchField::Missing,
        delta,
        played_at_ms: MatchField::Value(stamp.round_ties_even() as u64),
        duration_seconds: duration,
    })
}

fn field<T>(value: &Value, read: impl FnOnce(&Value) -> Option<T>) -> Option<MatchField<T>> {
    if value.is_null() {
        Some(MatchField::Null)
    } else {
        read(value).map(MatchField::Value)
    }
}

// Closed presentation label lists for this early projection. New maps or modes
// are not discarded: their activity row falls back to the existing full read.
pub(crate) fn known_label(game: MatchGame, mode: bool, value: &Value) -> Option<String> {
    let choices: &[&str] = match (game, mode) {
        (MatchGame::Valorant, false) => &[
            "Abyss",
            "Ascent",
            "Bind",
            "Breeze",
            "Corrode",
            "Fracture",
            "Haven",
            "Icebox",
            "Lotus",
            "Pearl",
            "Split",
            "Sunset",
            "District",
            "Piazza",
            "Kasbah",
            "Drift",
            "Glitch",
            "Summit",
            "Gauntlet",
            "Basic Training",
            "The Range",
            "Skirmish A",
            "Skirmish B",
            "Skirmish C",
            "Skirmish D",
            "Skirmish E",
            "Unknown map",
        ],
        (MatchGame::League, false) => &[
            "Summoner's Rift",
            "Howling Abyss",
            "Arena",
            "Rings of Wrath",
            "The Bandlewood",
            "Nexus Blitz",
        ],
        (MatchGame::Tft, false) => &["Teamfight Tactics", "Convergence"],
        (MatchGame::Valorant, true) => &[
            "Competitive",
            "Unrated",
            "Swiftplay",
            "Spike Rush",
            "Deathmatch",
            "Team Deathmatch",
            "Escalation",
            "Replication",
            "Premier",
            "Custom",
            "Match",
            "Snowball Fight",
            "Gauntlet: Glitched",
            "Gauntlet",
            "Retake",
            "Skirmish",
        ],
        (MatchGame::League, true) => &[
            "Ranked Solo/Duo",
            "Ranked Flex",
            "Ranked",
            "Normal",
            "ARAM",
            "Arena",
            "Quickplay",
            "Blind Pick",
            "Draft Pick",
            "Swiftplay",
            "Match",
            "Co-op vs. AI",
            "URF",
            "ARURF",
            "Brawl",
            "ARAM: Mayhem",
            "Arena 3x6",
            "Custom Blind Pick",
            "Practice Tool",
        ],
        (MatchGame::Tft, true) => &[
            "Ranked",
            "Normal",
            "Hyper Roll",
            "Double Up",
            "Match",
            "Choncc's Treasure",
        ],
        _ => &[],
    };
    let label = value.as_str()?;
    choices
        .iter()
        .find(|known| known.eq_ignore_ascii_case(label))
        .map(|known| (*known).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db_row() -> Value {
        json!({
            "id":"db-row","game":"VALORANT","result":"win",
            "playedAtTimestamp":1_765_000_000_123.5,
            "durationSeconds":0,"mode":"Competitive","map":"Abyss","delta":"0",
            "score":"never projected from an activity summary","identifiers":{"canary":"hidden"}
        })
    }

    #[test]
    fn exact_db_wire_and_null_semantics_without_score_or_identity() {
        let row = project(&db_row()).unwrap();
        assert_eq!(row.game, MatchField::Value(MatchGame::Valorant));
        assert_eq!(row.result, MatchField::Value(MatchResult::Win));
        assert!(matches!(row.score, MatchField::Missing));
        assert_eq!(row.duration_seconds, MatchField::Value(0));
        assert_eq!(row.played_at_ms, MatchField::Value(1_765_000_000_124));
        assert_eq!(row.delta, MatchField::Value("+0 RR".into()));
        let mut tft = db_row();
        tft["game"] = json!("Teamfight Tactics");
        tft["result"] = json!("top_4");
        tft["delta"] = json!("-15");
        tft["mode"] = Value::Null;
        tft["map"] = Value::Null;
        tft["durationSeconds"] = Value::Null;
        let row = project(&tft).unwrap();
        assert_eq!(row.delta, MatchField::Value("-15 LP".into()));
        assert_eq!(row.result, MatchField::Value(MatchResult::TopFour));
        assert_eq!(row.map, MatchField::Null);
        assert_eq!(row.duration_seconds, MatchField::Null);
    }

    #[test]
    fn malformed_or_legacy_rows_use_detail_path_instead_of_guessing() {
        assert!(project(&json!({"id":"legacy","game":"VALORANT"})).is_none());
        for (field, invalid) in [
            ("game", json!("future-private")),
            ("result", json!("Win")),
            ("playedAtTimestamp", json!(0)),
            ("playedAtTimestamp", json!(1.0e100)),
            ("durationSeconds", json!(-1)),
            ("delta", json!("+15 RR")),
            ("delta", json!("0\ncanary")),
            ("delta", json!("999999999")),
            ("mode", json!("Private\nLabel")),
            ("mode", json!("unknown-provider-id")),
            ("map", json!("https://example.test/")),
            ("map", json!("\u{202E}raw label")),
        ] {
            let mut row = db_row();
            row[field] = invalid;
            assert!(project(&row).is_none(), "{field}");
        }
    }
}
