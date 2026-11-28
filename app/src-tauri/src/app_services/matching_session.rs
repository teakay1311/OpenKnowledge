use crate::domain::types::DomainError;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    source: String,
    left: String,
    right: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Matching {
    entries: Vec<Entry>,
    matched: HashMap<String, String>,
    misses: usize,
    last_correct: Option<bool>,
}
fn error(e: impl ToString) -> DomainError {
    DomainError::new("CONTENT_INVALID", e.to_string(), false)
}

fn read_error(e: rusqlite::Error) -> DomainError {
    DomainError::new("READ_FAILED", e.to_string(), true)
}
fn write_error(e: rusqlite::Error) -> DomainError {
    DomainError::new("COMMIT_FAILED", e.to_string(), true)
}

pub(super) fn ensure(conn: &Connection, session: &str) -> Result<(), DomainError> {
    let mut stmt = conn.prepare("SELECT i.id,i.snapshot_json,r.payload_json,i.phase FROM session_items i JOIN content_revisions r ON r.id=i.revision_id WHERE i.session_id=?1 AND i.item_kind='G-T01'").map_err(read_error)?;
    let rows = stmt
        .query_map([session], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(read_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_error)?;
    for (item, snapshot, raw, phase) in rows {
        let mut snapshot: Value = serde_json::from_str(&snapshot).map_err(error)?;
        if snapshot.get("matching_v1").is_some() {
            continue;
        }
        let raw: Value = serde_json::from_str(&raw).map_err(error)?;
        let pairs = raw["pairs"]
            .as_array()
            .ok_or_else(|| error("missing pairs"))?;
        let entries: Vec<_> = pairs
            .iter()
            .map(|p| {
                Ok(Entry {
                    source: p["id"].as_str().ok_or_else(|| error("pair id"))?.into(),
                    left: Uuid::new_v4().to_string(),
                    right: Uuid::new_v4().to_string(),
                })
            })
            .collect::<Result<_, DomainError>>()?;
        let misses: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM practice_attempts WHERE item_id=?1 AND outcome='wrong'",
                [&item],
                |r| r.get(0),
            )
            .map_err(read_error)?;
        let matched = if phase == "resolved" {
            entries
                .iter()
                .map(|e| (e.left.clone(), e.right.clone()))
                .collect()
        } else {
            HashMap::new()
        };
        snapshot["matching_v1"] = serde_json::to_value(Matching {
            entries,
            matched,
            misses,
            last_correct: None,
        })
        .map_err(error)?;
        conn.execute(
            "UPDATE session_items SET snapshot_json=?1 WHERE id=?2",
            params![snapshot.to_string(), item],
        )
        .map_err(write_error)?;
    }
    Ok(())
}

pub(super) fn project(raw: &Value, snapshot: &Value, phase: &str) -> Result<Value, DomainError> {
    let Some(state) = snapshot.get("matching_v1") else {
        if phase == "resolved" {
            return Ok(raw.clone());
        }
        // Old unfinished sessions must pass through transactional resume before interaction.
        return Ok(
            json!({"template_id":"G-T01","left_items":[],"right_items":[],"matched_pairs":{},"miss_count":0}),
        );
    };
    let state: Matching = serde_json::from_value(state.clone()).map_err(error)?;
    let pairs = raw["pairs"]
        .as_array()
        .ok_or_else(|| error("missing pairs"))?;
    let text = |source: &str, side: &str| {
        pairs
            .iter()
            .find(|p| p["id"].as_str() == Some(source))
            .and_then(|p| p[side].as_str())
            .unwrap_or("")
            .to_string()
    };
    let mut left: Vec<_> = state
        .entries
        .iter()
        .map(|e| json!({"id":e.left,"text":text(&e.source,"left")}))
        .collect();
    let mut right: Vec<_> = state
        .entries
        .iter()
        .map(|e| json!({"id":e.right,"text":text(&e.source,"right")}))
        .collect();
    left.sort_by_key(|v| v["id"].as_str().unwrap_or("").to_string());
    right.sort_by_key(|v| v["id"].as_str().unwrap_or("").to_string());
    let matched = if phase == "resolved" {
        state
            .entries
            .iter()
            .map(|e| (e.left.clone(), e.right.clone()))
            .collect()
    } else {
        state.matched
    };
    Ok(
        json!({"template_id":"G-T01","left_items":left,"right_items":right,"matched_pairs":matched,"miss_count":state.misses,"last_correct":state.last_correct}),
    )
}

// Returns (round resolved, pair correct). Only wrong tries/final resolution
// enter the existing attempt pipeline; a correct partial pair is progress.
pub(super) fn apply(
    conn: &Connection,
    item: &str,
    action: &Value,
) -> Result<(bool, bool), DomainError> {
    let raw: String = conn
        .query_row(
            "SELECT snapshot_json FROM session_items WHERE id=?1",
            [item],
            |r| r.get(0),
        )
        .map_err(read_error)?;
    let mut snapshot: Value = serde_json::from_str(&raw).map_err(error)?;
    let mut state: Matching =
        serde_json::from_value(snapshot["matching_v1"].clone()).map_err(error)?;
    let reveal = action["reveal_answer"].as_bool() == Some(true);
    let correct = if reveal {
        state.matched = state
            .entries
            .iter()
            .map(|e| (e.left.clone(), e.right.clone()))
            .collect();
        true
    } else if action.get("match_pair").is_some() {
        let left = action["match_pair"]["left_id"]
            .as_str()
            .ok_or_else(|| DomainError::invalid_input("match_pair", "missing left id"))?;
        let right = action["match_pair"]["right_id"]
            .as_str()
            .ok_or_else(|| DomainError::invalid_input("match_pair", "missing right id"))?;
        let entry = state
            .entries
            .iter()
            .find(|e| e.left == left)
            .ok_or_else(|| DomainError::invalid_input("match_pair", "unknown left id"))?;
        if !state.entries.iter().any(|e| e.right == right)
            || state.matched.contains_key(left)
            || state.matched.values().any(|r| r == right)
        {
            return Err(DomainError::invalid_input(
                "match_pair",
                "unknown or already matched right id",
            ));
        }
        let correct = entry.right == right;
        if correct {
            state.matched.insert(left.into(), right.into());
        } else {
            state.misses += 1;
        }
        correct
    } else if action["pairs"].as_object().is_some_and(|m| m.is_empty()) {
        // Legacy empty submission expresses an incorrect try, never an answer.
        state.misses += 1;
        false
    } else {
        return Err(DomainError::invalid_input(
            "match_pair",
            "submit opaque pair ids",
        ));
    };
    state.last_correct = Some(correct);
    let resolved = state.matched.len() == state.entries.len() && !state.entries.is_empty();
    snapshot["matching_v1"] = serde_json::to_value(state).map_err(error)?;
    conn.execute(
        "UPDATE session_items SET snapshot_json=?1 WHERE id=?2",
        params![snapshot.to_string(), item],
    )
    .map_err(write_error)?;
    Ok((resolved, correct))
}
