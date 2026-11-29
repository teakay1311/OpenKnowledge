use super::{hydrate_game_reference_payload, read_failed};
use crate::domain::types::{DomainError, Id};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

pub(super) fn invalid(error: impl ToString) -> DomainError {
    DomainError::new("CONTENT_INVALID", error.to_string(), false)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Presentation {
    revision_id: Id,
    reference_revisions: Vec<Id>,
    // Sorting independent random UUIDs persists a random display order for this occurrence.
    choices: BTreeMap<Id, Id>,
}

fn choices_field(kind: &str) -> &str {
    if kind == "G-T04" {
        "word_bank"
    } else {
        "options"
    }
}

pub(super) fn from_snapshot(snapshot: &Value) -> Result<Option<Presentation>, DomainError> {
    snapshot
        .get("presentation_v1")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(invalid)
}

impl Presentation {
    pub(super) fn check_binding(
        &self,
        revision: &str,
        references: &[Id],
    ) -> Result<(), DomainError> {
        if self.revision_id != revision || self.reference_revisions != references {
            return Err(DomainError::new(
                "REVISION_CONFLICT",
                "Choice references changed. Reopen the session.",
                true,
            ));
        }
        Ok(())
    }

    pub(super) fn project(&self, kind: &str, raw: &mut Value) -> Result<(), DomainError> {
        let source = raw[choices_field(kind)]
            .as_array()
            .ok_or_else(|| invalid("Missing choices"))?;
        let by_source: std::collections::HashMap<_, _> = source
            .iter()
            .map(|c| (c["id"].as_str().unwrap_or(""), c))
            .collect();
        let mut public = Vec::with_capacity(source.len());
        for (id, canonical) in &self.choices {
            let mut choice = (*by_source
                .get(canonical.as_str())
                .ok_or_else(|| invalid("Choice source changed"))?)
            .clone();
            choice["id"] = Value::String(id.clone());
            public.push(choice);
        }
        raw[choices_field(kind)] = Value::Array(public);
        if let Some(correct) = raw.get_mut("correct_id").filter(|v| !v.is_null()) {
            self.encode(correct)?;
        }
        if let Some(mapping) = raw.get_mut("mapping").and_then(Value::as_object_mut) {
            for token in mapping.values_mut() {
                self.encode(token)?;
            }
        }
        Ok(())
    }

    fn encode(&self, token: &mut Value) -> Result<(), DomainError> {
        let canonical = token
            .as_str()
            .ok_or_else(|| invalid("Invalid canonical choice"))?;
        let (id, _) = self
            .choices
            .iter()
            .find(|(_, v)| v.as_str() == canonical)
            .ok_or_else(|| invalid("Unknown canonical choice"))?;
        *token = Value::String(id.clone());
        Ok(())
    }
    pub(super) fn encode_choice(&self, answer: &mut Value) -> Result<(), DomainError> {
        if let Some(token) = answer.get_mut("option_id") {
            self.encode(token)?;
        }
        Ok(())
    }

    fn decode_token(&self, token: &mut Value) -> Result<(), DomainError> {
        let id = token
            .as_str()
            .and_then(|id| self.choices.get(id))
            .ok_or_else(|| {
                DomainError::invalid_input("choice", "Unknown choice for this session item.")
            })?;
        *token = Value::String(id.clone());
        Ok(())
    }
}

// Read-only. Legacy pending items receive their presentation in a start/resume write.
pub(super) fn decode(
    conn: &Connection,
    item: &str,
    revision: &str,
    references: &[Id],
    kind: &str,
    input: &Value,
) -> Result<Value, DomainError> {
    let raw: String = conn
        .query_row(
            "SELECT snapshot_json FROM session_items WHERE id=?1",
            [item],
            |r| r.get(0),
        )
        .map_err(read_failed)?;
    let state = from_snapshot(&serde_json::from_str(&raw).map_err(invalid)?)?.ok_or_else(|| {
        DomainError::new(
            "SESSION_VERSION_CONFLICT",
            "Reopen the session to refresh its choices.",
            true,
        )
    })?;
    state.check_binding(revision, references)?;
    let mut result = input.clone();
    if kind == "G-T04" {
        if let Some(assignments) = result.get_mut("assignments").and_then(Value::as_object_mut) {
            for token in assignments.values_mut() {
                state.decode_token(token)?;
            }
        }
    } else {
        let token = result
            .get_mut("option_id")
            .ok_or_else(|| DomainError::invalid_input("option_id", "Missing choice."))?;
        state.decode_token(token)?;
    }
    Ok(result)
}

pub(super) fn ensure(conn: &Connection, session: &str) -> Result<(), DomainError> {
    let mut stmt=conn.prepare(
        "SELECT i.id,i.item_kind,i.revision_id,i.snapshot_json,r.payload_json,e.topic_id FROM session_items i
         JOIN content_revisions r ON r.id=i.revision_id JOIN entities e ON e.id=i.entity_id
         WHERE i.session_id=?1 AND i.item_kind IN ('Q-T01','G-T03','G-T04') AND
            (i.phase IN ('front','ready','skipped') OR (i.phase='feedback' AND i.item_kind LIKE 'G-T%'))"
    ).map_err(read_failed)?;
    let items = stmt
        .query_map([session], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })
        .map_err(read_failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_failed)?;
    for (item, kind, revision, snap, raw, topic) in items {
        let mut snapshot: Value = serde_json::from_str(&snap).map_err(invalid)?;
        let mut raw: Value = serde_json::from_str(&raw).map_err(invalid)?;
        let references = match hydrate_game_reference_payload(conn, &kind, &mut raw, &topic) {
            Err(e) if e.code == "CONTENT_INVALID" => continue, // Other valid items can still resume.
            result => result?,
        };
        if from_snapshot(&snapshot)?.is_some() {
            continue;
        }
        let choices = raw[choices_field(&kind)]
            .as_array()
            .ok_or_else(|| invalid("Missing choices"))?
            .iter()
            .map(|value| {
                let canonical = value["id"]
                    .as_str()
                    .ok_or_else(|| invalid("Missing source choice id"))?;
                Ok((Uuid::new_v4().to_string(), canonical.to_owned()))
            })
            .collect::<Result<_, DomainError>>()?;
        snapshot["presentation_v1"] = serde_json::to_value(Presentation {
            revision_id: revision,
            reference_revisions: references,
            choices,
        })
        .map_err(invalid)?;
        conn.execute(
            "UPDATE session_items SET snapshot_json=?1 WHERE id=?2",
            params![snapshot.to_string(), item],
        )
        .map_err(read_failed)?;
    }
    Ok(())
}
