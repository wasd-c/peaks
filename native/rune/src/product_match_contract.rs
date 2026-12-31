//! Narrow contract for account_match. The bridge gate owns account authority;
//! this module validates the order and delegates identity-free detail projection.
use crate::product_match_details::{self, AnonymousDetails};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

const MAX_MATCH_ID_BYTES: usize = 160;
const MAX_BATCH: usize = 40;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct MatchId(String);

impl MatchId {
    pub(crate) fn parse(text: &str) -> Result<Self, MatchContractError> {
        if !(1..=MAX_MATCH_ID_BYTES).contains(&text.len())
            || !text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(MatchContractError::InvalidId);
        }
        Ok(Self(text.to_owned()))
    }
}

pub(crate) struct MatchIds(Selection);

enum Selection {
    One(MatchId),
    Batch(Vec<MatchId>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MatchContractError {
    InvalidId,
    BatchSize,
    DuplicateRequestId,
    InvalidShape,
    UnexpectedMatch,
    DuplicateResponseId,
}

impl MatchIds {
    pub(crate) fn one(id: MatchId) -> Self {
        Self(Selection::One(id))
    }

    pub(crate) fn batch(ids: Vec<MatchId>) -> Result<Self, MatchContractError> {
        if !(1..=MAX_BATCH).contains(&ids.len()) {
            return Err(MatchContractError::BatchSize);
        }
        let mut unique = HashSet::with_capacity(ids.len());
        if !ids.iter().all(|id| unique.insert(id)) {
            return Err(MatchContractError::DuplicateRequestId);
        }
        Ok(Self(Selection::Batch(ids)))
    }

    #[cfg(all(windows, feature = "qa-demo-archive-reader"))]
    pub(crate) fn is_single(&self) -> bool {
        matches!(self.0, Selection::One(_))
    }

    /// The caller must add a currently authorised accountId separately.
    pub(crate) fn wire_fields(&self) -> Map<String, Value> {
        let wire = |id: &MatchId| Value::String(id.0.clone());
        let (key, value) = match &self.0 {
            Selection::One(id) => ("matchId", wire(id)),
            Selection::Batch(ids) => ("matchIds", Value::Array(ids.iter().map(wire).collect())),
        };
        Map::from_iter([(key.to_owned(), value)])
    }

    /// Return one slot per request, in request order. The production database
    /// sorts rows by played_at and omits unavailable rows in batch responses.
    pub(crate) fn project(&self, result: &Value) -> Result<Vec<MatchSlot>, MatchContractError> {
        match &self.0 {
            Selection::One(id) => {
                if result.is_null() {
                    return Ok(vec![MatchSlot::Missing]);
                }
                let row = result.as_object().ok_or(MatchContractError::InvalidShape)?;
                if response_id(row)? != id.0 {
                    return Err(MatchContractError::UnexpectedMatch);
                }
                Ok(vec![MatchSlot::Found(MatchDetail::project(row)?)])
            }
            Selection::Batch(ids) => {
                let rows = result.as_array().ok_or(MatchContractError::InvalidShape)?;
                if rows.len() > MAX_BATCH {
                    return Err(MatchContractError::InvalidShape);
                }
                let mut by_id: HashMap<_, _> = ids
                    .iter()
                    .enumerate()
                    .map(|(index, id)| (id.0.as_str(), (index, false)))
                    .collect();
                let mut slots = vec![MatchSlot::Missing; ids.len()];
                for row in rows {
                    let row = row.as_object().ok_or(MatchContractError::InvalidShape)?;
                    let (index, seen) = by_id
                        .get_mut(response_id(row)?)
                        .ok_or(MatchContractError::UnexpectedMatch)?;
                    if *seen {
                        return Err(MatchContractError::DuplicateResponseId);
                    }
                    *seen = true;
                    slots[*index] = MatchSlot::Found(MatchDetail::project(row)?);
                }
                Ok(slots)
            }
        }
    }
}

fn response_id(row: &Map<String, Value>) -> Result<&str, MatchContractError> {
    let id = row
        .get("id")
        .and_then(Value::as_str)
        .ok_or(MatchContractError::InvalidShape)?;
    if !(1..=MAX_MATCH_ID_BYTES).contains(&id.len())
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(MatchContractError::InvalidShape);
    }
    Ok(id)
}

#[derive(Clone, PartialEq)]
pub enum MatchSlot {
    Missing,
    Found(MatchDetail),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchField<T> {
    Missing,
    Null,
    Value(T),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchGame {
    Valorant,
    League,
    Tft,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchResult {
    Win,
    Defeat,
    Draw,
    TopFour,
    TopTwo,
    Placement,
    Other,
}

#[derive(Clone, PartialEq)]
pub enum MatchScore {
    Text(String),
    Number(f64),
}

/// Presentation fields and bounded identity-free detail. No account/match IDs,
/// participant identities, team labels or raw JSON escape.
#[derive(Clone, PartialEq)]
pub struct MatchDetail {
    pub game: MatchField<MatchGame>,
    pub result: MatchField<MatchResult>,
    pub mode: MatchField<String>,
    pub map: MatchField<String>,
    pub played_at: MatchField<String>,
    pub played_at_ms: MatchField<u64>,
    pub duration: MatchField<String>,
    pub duration_seconds: MatchField<u64>,
    pub season: MatchField<String>,
    pub score: MatchField<MatchScore>,
    pub delta: MatchField<String>,
    pub performance: MatchField<String>,
    pub positive: MatchField<bool>,
    pub free_for_all: MatchField<bool>,
    pub duos: MatchField<bool>,
    pub enrichment_pending: MatchField<bool>,
    pub local_end_of_game: MatchField<bool>,
    pub details: AnonymousDetails,
}

impl MatchDetail {
    /// Derive the count from the visible timeline; there is no separate wire
    /// count that could silently reintroduce a stale FFA/non-VAL timeline.
    pub fn timeline_round_count(&self) -> MatchField<usize> {
        match &self.details.timeline {
            MatchField::Value(rounds) => MatchField::Value(rounds.len()),
            MatchField::Missing => MatchField::Missing,
            MatchField::Null => MatchField::Null,
        }
    }

    pub(crate) fn project(row: &Map<String, Value>) -> Result<Self, MatchContractError> {
        Ok(Self {
            game: field(row, "game", |v| {
                v.as_str().map(|s| match s {
                    "VALORANT" => MatchGame::Valorant,
                    "League of Legends" => MatchGame::League,
                    "Teamfight Tactics" => MatchGame::Tft,
                    _ => MatchGame::Other,
                })
            })?,
            result: field(row, "result", |v| {
                v.as_str().map(|s| match s {
                    "Win" => MatchResult::Win,
                    "Defeat" => MatchResult::Defeat,
                    "Draw" => MatchResult::Draw,
                    "Top 4" => MatchResult::TopFour,
                    "Top 2" => MatchResult::TopTwo,
                    "Placement" => MatchResult::Placement,
                    _ => MatchResult::Other,
                })
            })?,
            mode: field(row, "mode", label)?,
            map: field(row, "map", label)?,
            played_at: field(row, "playedAt", label)?,
            played_at_ms: field(row, "playedAtTimestamp", |v| {
                v.as_u64().filter(|n| *n <= i64::MAX as u64)
            })?,
            duration: field(row, "duration", label)?,
            duration_seconds: field(row, "durationSeconds", |v| {
                v.as_u64().filter(|n| *n <= 86_400)
            })?,
            season: field(row, "season", label)?,
            score: field(row, "score", |v| {
                label(v)
                    .map(MatchScore::Text)
                    .or_else(|| v.as_f64().filter(|n| n.is_finite()).map(MatchScore::Number))
            })?,
            delta: field(row, "delta", label)?,
            performance: field(row, "performance", label)?,
            positive: field(row, "positive", Value::as_bool)?,
            free_for_all: field(row, "freeForAll", Value::as_bool)?,
            duos: field(row, "teamMode", |v| {
                (v.as_str() == Some("duos")).then_some(true)
            })?,
            enrichment_pending: field(row, "enrichmentPending", Value::as_bool)?,
            local_end_of_game: field(row, "localEndOfGame", Value::as_bool)?,
            details: product_match_details::project(row)?,
        })
    }
}

fn label(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    (text.len() <= 1024
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        }))
    .then(|| text.to_owned())
}

fn field<T>(
    row: &Map<String, Value>,
    key: &str,
    convert: impl FnOnce(&Value) -> Option<T>,
) -> Result<MatchField<T>, MatchContractError> {
    match row.get(key) {
        None => Ok(MatchField::Missing),
        Some(Value::Null) => Ok(MatchField::Null),
        Some(value) => convert(value)
            .map(MatchField::Value)
            .ok_or(MatchContractError::InvalidShape),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id(text: &str) -> MatchId {
        MatchId::parse(text).unwrap()
    }

    fn detail(slot: &MatchSlot) -> &MatchDetail {
        match slot {
            MatchSlot::Found(detail) => detail,
            MatchSlot::Missing => panic!("a match summary is required"),
        }
    }

    #[test]
    fn exact_ascii_and_length_boundary() {
        assert!(MatchId::parse(&"A".repeat(160)).is_ok());
        assert!(MatchId::parse("A_3-4").is_ok());
        for invalid in ["", " a", "a ", "region:42", "démo", "a/b", "a\n"] {
            assert!(matches!(
                MatchId::parse(invalid),
                Err(MatchContractError::InvalidId)
            ));
        }
        assert!(matches!(
            MatchId::parse(&"A".repeat(161)),
            Err(MatchContractError::InvalidId)
        ));
    }

    #[test]
    fn request_shape_distinguishes_one_from_singleton_batch() {
        let one = MatchIds::one(id("match-a"));
        let batch = MatchIds::batch(vec![id("match-a")]).unwrap();
        assert_eq!(json!(one.wire_fields()), json!({"matchId":"match-a"}));
        assert_eq!(json!(batch.wire_fields()), json!({"matchIds":["match-a"]}));
        assert!(matches!(
            MatchIds::batch(vec![]),
            Err(MatchContractError::BatchSize)
        ));
        assert!(matches!(
            MatchIds::batch(vec![id("a"), id("a")]),
            Err(MatchContractError::DuplicateRequestId)
        ));
        let distinct = |n: u32| (0..n).map(|i| id(&format!("match-{i}"))).collect();
        assert!(MatchIds::batch(distinct(40)).is_ok());
        assert!(matches!(
            MatchIds::batch(distinct(41)),
            Err(MatchContractError::BatchSize)
        ));
    }

    #[test]
    fn one_null_is_missing_and_never_accepted_as_batch() {
        assert!(matches!(
            &MatchIds::one(id("a")).project(&Value::Null).unwrap()[..],
            [MatchSlot::Missing]
        ));
        let output = MatchIds::batch(vec![id("a")]).unwrap();
        assert!(matches!(
            &output.project(&json!([])).unwrap()[..],
            [MatchSlot::Missing]
        ));
        assert!(matches!(
            output.project(&Value::Null),
            Err(MatchContractError::InvalidShape)
        ));
        assert!(matches!(
            output.project(&json!([null])),
            Err(MatchContractError::InvalidShape)
        ));
    }

    #[test]
    fn unordered_sparse_rows_resolve_to_position_without_identifiers() {
        let batch = MatchIds::batch(vec![id("a"), id("b"), id("c")]).unwrap();
        let data = json!([
            {"id":"c","map":"Bind","game":"VALORANT","durationSeconds":null,"roundTimeline":[]},
            {"id":"a","map":"Abyss","durationSeconds":0,"playedAtTimestamp":1_765_967_400_000_u64,
             "teams":[{"players":[{"riotId":"not exposed","puuid":"not exposed"}]}],
             "accountId":"not exposed","roundTimeline":[{"player":"not exposed","won":null,"events":[]}],
             "score":0,"game":"VALORANT","result":"Draw","freeForAll":false},
        ]);
        let slots = batch.project(&data).unwrap();
        assert!(matches!(slots[1], MatchSlot::Missing));
        let a = detail(&slots[0]);
        assert_eq!(a.map, MatchField::Value("Abyss".to_owned()));
        assert_eq!(a.duration_seconds, MatchField::Value(0));
        assert_eq!(a.played_at_ms, MatchField::Value(1_765_967_400_000));
        assert_eq!(a.timeline_round_count(), MatchField::Value(1));
        assert!(matches!(
            a.score,
            MatchField::Value(MatchScore::Number(0.0))
        ));
        assert_eq!(a.free_for_all, MatchField::Value(false));
        assert_eq!(a.game, MatchField::Value(MatchGame::Valorant));
        assert_eq!(a.result, MatchField::Value(MatchResult::Draw));
        let c = detail(&slots[2]);
        assert_eq!(c.map, MatchField::Value("Bind".to_owned()));
        assert_eq!(c.duration_seconds, MatchField::Null);
        assert_eq!(c.timeline_round_count(), MatchField::Value(0));
        assert!(matches!(c.score, MatchField::Missing));
    }

    #[test]
    fn wrong_missing_or_duplicate_ids_fail_closed_for_the_whole_response() {
        let one = MatchIds::one(id("a"));
        let batch = MatchIds::batch(vec![id("a"), id("b")]).unwrap();
        assert!(matches!(
            one.project(&json!({"id":"A"})),
            Err(MatchContractError::UnexpectedMatch)
        ));
        assert!(matches!(
            batch.project(&json!([{"id":"a"}, {"id":"c"}])),
            Err(MatchContractError::UnexpectedMatch)
        ));
        assert!(matches!(
            batch.project(&json!([{"id":"a"}, {"id":"a"}])),
            Err(MatchContractError::DuplicateResponseId)
        ));
        for bad in [
            json!({"result":"Win"}),
            json!({"id":3}),
            json!({"id":"a\n"}),
            json!([{"id":"a"}]),
        ] {
            assert!(matches!(
                one.project(&bad),
                Err(MatchContractError::InvalidShape)
            ));
        }
    }

    #[test]
    fn malformed_selected_fields_cannot_produce_a_partial_summary() {
        let one = MatchIds::one(id("a"));
        for bad in [
            json!({"id":"a", "durationSeconds":false}),
            json!({"id":"a", "durationSeconds":86401}),
            json!({"id":"a", "score":{"player":"not exposed"}}),
            json!({"id":"a", "game":"VALORANT", "roundTimeline":[3]}),
            json!({"id":"a", "positive":"false"}),
            json!({"id":"a", "map":"unsafe\nline"}),
        ] {
            assert!(matches!(
                one.project(&bad),
                Err(MatchContractError::InvalidShape)
            ));
        }
        let sparse = one
            .project(&json!({"id":"a","game":"future","result":"Recent match"}))
            .unwrap();
        let summary = detail(&sparse[0]);
        assert_eq!(summary.duration_seconds, MatchField::Missing);
        assert_eq!(summary.timeline_round_count(), MatchField::Missing);
        assert_eq!(summary.game, MatchField::Value(MatchGame::Other));
        assert_eq!(summary.result, MatchField::Value(MatchResult::Other));
    }
}
