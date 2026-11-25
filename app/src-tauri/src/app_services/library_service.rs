use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::types::{
    canonical_json_sha256, normalize_entity_name, normalize_search_key, DomainError, EventEnvelope,
    Id, RevisionClass, TemplatePayload, TopicKind, SYSTEM_UNCLASSIFIED_FOLDER_ID,
};
use crate::domain::validator::{
    classify_payload_change, compute_semantic_hash, validate_template_payload,
};
use crate::infra::db::WriteContext;
use crate::infra::extractors::json_pkg::{
    KnowledgePackageV1, PackageNode, PackageSourceMeta, PackageTopic, KNOWLEDGE_PACKAGE_SCHEMA_VERSION,
};
use crate::infra::extractors::pdf_vision::render_pdf_page_png;
use base64::Engine;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const IMPACT_TOKEN_TTL_MS: i64 = 5 * 60 * 1000; // 5 minutes (Spec I §5)

#[derive(Debug, Clone)]
struct IssuedImpactToken {
    generation_id: String,
    action: String,
    scope_hash: String,
    expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactProjection {
    pub token: String,
    pub affected_ids: Vec<Id>,
    pub counts: BTreeMap<String, i64>,
    pub history_policy: String,
    pub revision_class: Option<RevisionClass>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderProjection {
    pub id: Id,
    pub name: String,
    pub topic_count: i64,
    pub is_system: bool,
    pub metadata_rev: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceDocProjection {
    pub id: Id,
    pub filename: String,
    pub format: String,
    pub byte_length: i64,
    pub page_count: Option<i64>,
    pub is_missing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityNodeProjection {
    pub id: Id,
    pub parent_id: Option<Id>,
    pub kind: String,
    pub template_id: Option<String>,
    pub sort_order: i64,
    pub current_revision_id: Option<Id>,
    pub status: String,
    pub title: String,
    pub payload: Value,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewIssueProjection {
    pub id: Id,
    pub topic_id: Id,
    pub target_entity_id: Option<Id>,
    pub kind: String,
    pub reason_code: String,
    pub title: String,
    pub detail: String,
    pub state: String,
    pub old_payload: Option<Value>,
    pub proposed_payload: Option<Value>,
    pub old_text: Option<String>,
    pub proposed_text: Option<String>,
    pub source_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicProjection {
    pub id: Id,
    pub folder_id: Id,
    pub folder_name: String,
    pub title: String,
    pub description: String,
    pub kind: String,
    pub metadata_rev: i64,
    pub completed_lessons: i64,
    pub valid_lessons: i64,
    pub readiness: String,
    pub open_issue_count: i64,
    pub last_access_at: Option<i64>,
    pub sources: Vec<SourceDocProjection>,
    pub entities: Vec<EntityNodeProjection>,
    pub issues: Vec<ReviewIssueProjection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHitProjection {
    pub entity_id: Id,
    pub topic_id: Id,
    pub group_kind: String,
    pub title: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePageRender {
    pub source_version_id: Id,
    pub filename: String,
    pub format: String,
    pub page: u32,
    pub total_pages: u32,
    pub is_missing: bool,
    pub image_data_url: Option<String>,
    pub text_content: Option<String>,
}

pub struct LibraryService {
    boot: Arc<AppBootstrap>,
    tokens: Mutex<HashMap<String, IssuedImpactToken>>,
}

impl LibraryService {
    pub fn new(boot: Arc<AppBootstrap>) -> Self {
        Self {
            boot,
            tokens: Mutex::new(HashMap::new()),
        }
    }

    pub fn issue_impact_token(&self, generation_id: &str, action: &str, scope_payload: &Value) -> String {
        let token = Uuid::new_v4().to_string();
        let entry = IssuedImpactToken {
            generation_id: generation_id.to_string(),
            action: action.to_string(),
            scope_hash: canonical_json_sha256(scope_payload),
            expires_at_ms: Utc::now().timestamp_millis() + IMPACT_TOKEN_TTL_MS,
        };
        self.tokens.lock().unwrap().insert(token.clone(), entry);
        token
    }

    pub fn verify_impact_token(
        &self,
        token: &str,
        generation_id: &str,
        action: &str,
        scope_payload: &Value,
    ) -> Result<(), DomainError> {
        let mut map = self.tokens.lock().unwrap();
        let Some(rec) = map.get(token) else {
            return Err(DomainError::new("STALE_IMPACT", "confirmation token missing or expired", true));
        };
        let now = Utc::now().timestamp_millis();
        if rec.expires_at_ms < now
            || rec.generation_id != generation_id
            || rec.action != action
            || rec.scope_hash != canonical_json_sha256(scope_payload)
        {
            map.remove(token);
            return Err(DomainError::new("STALE_IMPACT", "impact changed; please re-confirm", true));
        }
        map.remove(token);
        Ok(())
    }

    pub fn list_folders(&self, generation: Option<&str>) -> Result<Vec<FolderProjection>, DomainError> {
        let (_, list) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT f.id, f.name, f.is_system, f.metadata_rev,
                            (SELECT COUNT(*) FROM topics t WHERE t.folder_id = f.id AND t.deleted_at IS NULL) AS tc
                     FROM folders f
                     WHERE f.deleted_at IS NULL
                     ORDER BY f.is_system DESC, f.name COLLATE NOCASE ASC",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(FolderProjection {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        is_system: r.get::<_, i64>(2)? == 1,
                        metadata_rev: r.get(3)?,
                        topic_count: r.get(4)?,
                    })
                })
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })?;
        Ok(list)
    }

    pub fn create_folder(
        &self,
        request_id: &str,
        generation: Option<&str>,
        name: &str,
    ) -> Result<(FolderProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.len() > 100 {
            return Err(DomainError::new("INVALID_NAME", "Tên thư mục không hợp lệ.", false).with_field("name"));
        }
        let norm = normalize_entity_name(trimmed);
        let (_, folder, events) = self.boot.db.with_write(
            request_id,
            generation,
            "create_folder",
            &json!({ "name": trimmed }),
            |ctx| {
                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM folders WHERE normalized_name = ?1 AND deleted_at IS NULL",
                        [&norm],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên thư mục đã tồn tại.", false).with_field("name"));
                }
                let id = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO folders (id, name, normalized_name, is_system, metadata_rev, created_at, updated_at)
                         VALUES (?1, ?2, ?3, 0, 1, ?4, ?4)",
                        params![&id, trimmed, &norm, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("library.metadata_changed", json!({ "folder_id": id, "subtype": "folder_created" }));
                Ok(FolderProjection {
                    id,
                    name: trimmed.to_string(),
                    topic_count: 0,
                    is_system: false,
                    metadata_rev: 1,
                })
            },
        )?;
        Ok((folder, events))
    }

    pub fn rename_folder(
        &self,
        request_id: &str,
        generation: Option<&str>,
        folder_id: &str,
        new_name: &str,
    ) -> Result<(FolderProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if folder_id == SYSTEM_UNCLASSIFIED_FOLDER_ID {
            return Err(DomainError::new("INVALID_INPUT", "Không thể đổi tên thư mục hệ thống.", false));
        }
        let trimmed = new_name.trim();
        if trimmed.is_empty() || trimmed.len() > 100 {
            return Err(DomainError::new("INVALID_NAME", "Tên thư mục không hợp lệ.", false).with_field("name"));
        }
        let norm = normalize_entity_name(trimmed);
        let (_, folder, events) = self.boot.db.with_write(
            request_id,
            generation,
            "rename_folder",
            &json!({ "folder_id": folder_id, "name": trimmed }),
            |ctx| {
                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM folders WHERE normalized_name = ?1 AND id != ?2 AND deleted_at IS NULL",
                        params![&norm, folder_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên thư mục đã tồn tại.", false).with_field("name"));
                }
                let now = WriteContext::now_ms();
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE folders SET name = ?1, normalized_name = ?2, metadata_rev = metadata_rev + 1, updated_at = ?3
                         WHERE id = ?4 AND is_system = 0 AND deleted_at IS NULL",
                        params![trimmed, &norm, now, folder_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Không tìm thấy thư mục."));
                }
                ctx.emit_event("library.metadata_changed", json!({ "folder_id": folder_id, "subtype": "folder_renamed" }));
                ctx.tx
                    .query_row(
                        "SELECT f.id, f.name, f.is_system, f.metadata_rev,
                                (SELECT COUNT(*) FROM topics t WHERE t.folder_id = f.id AND t.deleted_at IS NULL)
                         FROM folders f WHERE f.id = ?1",
                        [folder_id],
                        |r| {
                            Ok(FolderProjection {
                                id: r.get(0)?,
                                name: r.get(1)?,
                                is_system: r.get::<_, i64>(2)? == 1,
                                metadata_rev: r.get(3)?,
                                topic_count: r.get(4)?,
                            })
                        },
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))
            },
        )?;
        Ok((folder, events))
    }

    pub fn delete_folder(
        &self,
        request_id: &str,
        generation: Option<&str>,
        folder_id: &str,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if folder_id == SYSTEM_UNCLASSIFIED_FOLDER_ID {
            return Err(DomainError::new("INVALID_INPUT", "Không thể xóa thư mục hệ thống.", false));
        }
        let (_, moved_ids, events) = self.boot.db.with_write(
            request_id,
            generation,
            "delete_folder",
            &json!({ "folder_id": folder_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let mut stmt = ctx
                    .tx
                    .prepare("SELECT id, title FROM topics WHERE folder_id = ?1 AND deleted_at IS NULL")
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let topics_in_folder: Vec<(String, String)> = stmt
                    .query_map([folder_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();
                drop(stmt);

                let mut moved = Vec::new();
                for (tid, title) in topics_in_folder {
                    let safe_title = unique_topic_title_in_folder(&ctx.tx, SYSTEM_UNCLASSIFIED_FOLDER_ID, &title, Some(&tid))?;
                    ctx.tx
                        .execute(
                            "UPDATE topics SET folder_id = ?1, title = ?2, normalized_name = ?3, metadata_rev = metadata_rev + 1, updated_at = ?4 WHERE id = ?5",
                            params![SYSTEM_UNCLASSIFIED_FOLDER_ID, &safe_title, normalize_entity_name(&safe_title), now, &tid],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    moved.push(tid);
                }
                let deleted = ctx
                    .tx
                    .execute(
                        "UPDATE folders SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND is_system = 0 AND deleted_at IS NULL",
                        params![now, folder_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if deleted == 0 {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Không tìm thấy thư mục."));
                }
                ctx.emit_event("library.metadata_changed", json!({ "folder_id": folder_id, "moved_topic_ids": moved }));
                Ok(moved)
            },
        )?;
        Ok((moved_ids, events))
    }

    pub fn get_library_snapshot(
        &self,
        generation: Option<&str>,
        folder_id: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<TopicProjection>, DomainError> {
        let (_, topics) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT t.id
                     FROM topics t
                     LEFT JOIN topic_access ta ON ta.topic_id = t.id
                     WHERE t.deleted_at IS NULL
                       AND (?1 IS NULL OR ?1 = 'all' OR t.folder_id = ?1)
                     ORDER BY COALESCE(ta.last_access_at, t.updated_at) DESC, t.id ASC",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let ids: Vec<String> = stmt
                .query_map([folder_id], |r| r.get(0))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            let q_norm = query.map(normalize_search_key).unwrap_or_default();
            let mut out = Vec::new();
            for tid in ids {
                let proj = load_topic_projection(conn, &tid)?;
                if !q_norm.is_empty()
                    && !normalize_search_key(&proj.title).contains(&q_norm)
                    && !normalize_search_key(&proj.description).contains(&q_norm)
                {
                    continue;
                }
                out.push(proj);
            }
            Ok(out)
        })?;
        Ok(topics)
    }

    pub fn get_topic_detail(
        &self,
        generation: Option<&str>,
        topic_id: &str,
    ) -> Result<TopicProjection, DomainError> {
        let (_, proj) = self
            .boot
            .db
            .with_read(generation, |conn, _| load_topic_projection(conn, topic_id))?;
        Ok(proj)
    }

    pub fn create_topic(
        &self,
        request_id: &str,
        generation: Option<&str>,
        title: &str,
        description: &str,
        folder_id: Option<&str>,
    ) -> Result<(TopicProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let trimmed = title.trim();
        if trimmed.is_empty() || trimmed.len() > 160 {
            return Err(DomainError::new("INVALID_NAME", "Tên chủ đề không được để trống.", false).with_field("title"));
        }
        let target_folder = folder_id.unwrap_or(SYSTEM_UNCLASSIFIED_FOLDER_ID).to_string();
        let norm = normalize_entity_name(trimmed);
        let desc = description.trim().to_string();

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "create_topic",
            &json!({ "title": trimmed, "description": desc, "folder_id": target_folder }),
            |ctx| {
                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM topics WHERE folder_id = ?1 AND normalized_name = ?2 AND deleted_at IS NULL",
                        params![&target_folder, &norm],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên chủ đề đã tồn tại trong thư mục này.", false).with_field("title"));
                }
                let tid = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO topics (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                        params![&tid, &target_folder, trimmed, &norm, &desc, TopicKind::Structured.as_str(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                         VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                        params![&tid, trimmed, normalize_search_key(trimmed), &desc, normalize_search_key(&desc)],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("library.metadata_changed", json!({ "topic_id": tid, "subtype": "topic_created" }));
                load_topic_projection(&ctx.tx, &tid)
            },
        )?;
        Ok((proj, events))
    }

    pub fn update_topic_metadata(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        title: &str,
        description: &str,
    ) -> Result<(TopicProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(DomainError::new("INVALID_NAME", "Tên chủ đề không hợp lệ.", false).with_field("title"));
        }
        let norm = normalize_entity_name(trimmed);
        let desc = description.trim().to_string();

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "update_topic_metadata",
            &json!({ "topic_id": topic_id, "title": trimmed, "description": desc }),
            |ctx| {
                let folder_id: String = ctx
                    .tx
                    .query_row("SELECT folder_id FROM topics WHERE id = ?1 AND deleted_at IS NULL", [topic_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."))?;

                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM topics WHERE folder_id = ?1 AND normalized_name = ?2 AND id != ?3 AND deleted_at IS NULL",
                        params![&folder_id, &norm, topic_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên chủ đề đã tồn tại.", false).with_field("title"));
                }
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "UPDATE topics SET title = ?1, normalized_name = ?2, description = ?3, metadata_rev = metadata_rev + 1, updated_at = ?4 WHERE id = ?5",
                        params![trimmed, &norm, &desc, now, topic_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                let _ = ctx.tx.execute("DELETE FROM search_fts WHERE entity_id = ?1 AND group_kind = 'topic'", [topic_id]);
                let _ = ctx.tx.execute(
                    "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                     VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                    params![topic_id, trimmed, normalize_search_key(trimmed), &desc, normalize_search_key(&desc)],
                );
                ctx.emit_event("library.metadata_changed", json!({ "topic_id": topic_id, "subtype": "metadata" }));
                load_topic_projection(&ctx.tx, topic_id)
            },
        )?;
        Ok((proj, events))
    }

    pub fn move_topics(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_ids: &[Id],
        destination_folder_id: &str,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, moved, events) = self.boot.db.with_write(
            request_id,
            generation,
            "move_topics",
            &json!({ "topic_ids": topic_ids, "destination_folder_id": destination_folder_id }),
            |ctx| {
                let exists: Option<String> = ctx
                    .tx
                    .query_row("SELECT id FROM folders WHERE id = ?1 AND deleted_at IS NULL", [destination_folder_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if exists.is_none() {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Thư mục đích không tồn tại."));
                }
                let now = WriteContext::now_ms();
                let mut out = Vec::new();
                for tid in topic_ids {
                    if let Some(title) = ctx
                        .tx
                        .query_row("SELECT title FROM topics WHERE id = ?1 AND deleted_at IS NULL", [tid], |r| r.get::<_, String>(0))
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    {
                        let safe = unique_topic_title_in_folder(&ctx.tx, destination_folder_id, &title, Some(tid))?;
                        ctx.tx
                            .execute(
                                "UPDATE topics SET folder_id = ?1, title = ?2, normalized_name = ?3, metadata_rev = metadata_rev + 1, updated_at = ?4 WHERE id = ?5",
                                params![destination_folder_id, &safe, normalize_entity_name(&safe), now, tid],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        out.push(tid.clone());
                    }
                }
                ctx.emit_event("library.metadata_changed", json!({ "topic_ids": out, "folder_id": destination_folder_id }));
                Ok(out)
            },
        )?;
        Ok((moved, events))
    }

    /// Duplicate a topic cleanly (POP-10): remaps all entity/revision IDs, retains source links,
    /// NEVER copies FSRS schedules or learning progress.
    pub fn duplicate_topic(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        new_title: Option<&str>,
        target_folder_id: Option<&str>,
    ) -> Result<(TopicProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "duplicate_topic",
            &json!({ "topic_id": topic_id, "new_title": new_title, "target_folder_id": target_folder_id }),
            |ctx| {
                let (src_folder, src_title, src_desc, src_kind): (String, String, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT folder_id, title, description, kind FROM topics WHERE id = ?1 AND deleted_at IS NULL",
                        [topic_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."))?;

                let dest_folder = target_folder_id.unwrap_or(&src_folder).to_string();
                let base_name = new_title
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("{} (Bản sao)", src_title));
                let unique_name = unique_topic_title_in_folder(&ctx.tx, &dest_folder, &base_name, None)?;
                let now = WriteContext::now_ms();
                let new_tid = Uuid::new_v4().to_string();

                ctx.tx
                    .execute(
                        "INSERT INTO topics (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                        params![&new_tid, &dest_folder, &unique_name, normalize_entity_name(&unique_name), &src_desc, &src_kind, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                // Clone source links
                let mut src_stmt = ctx.tx.prepare("SELECT source_version_id FROM topic_documents WHERE topic_id = ?1 AND detached_at IS NULL").unwrap();
                let sv_ids: Vec<String> = src_stmt.query_map([topic_id], |r| r.get(0)).unwrap().filter_map(Result::ok).collect();
                drop(src_stmt);
                for sv in sv_ids {
                    let _ = ctx.tx.execute(
                        "INSERT OR IGNORE INTO topic_documents (topic_id, source_version_id, linked_at) VALUES (?1, ?2, ?3)",
                        params![&new_tid, sv, now],
                    );
                }

                // Clone entities + current revisions in parent-first order
                let mut ent_stmt = ctx.tx.prepare(
                    "SELECT e.id, e.parent_id, e.kind, e.template_id, e.sort_order, e.status, e.origin,
                            COALESCE(cr.title, ''), COALESCE(cr.payload_json, '{}'), COALESCE(cr.payload_hash, ''), COALESCE(cr.semantic_hash, '')
                     FROM entities e
                     LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                     WHERE e.topic_id = ?1 AND e.deleted_at IS NULL
                     ORDER BY CASE e.kind WHEN 'chapter' THEN 1 WHEN 'lesson' THEN 2 WHEN 'summary' THEN 3 WHEN 'ku' THEN 4 WHEN 'slide' THEN 5 ELSE 6 END, e.sort_order ASC",
                ).unwrap();
                let rows: Vec<(String, Option<String>, String, Option<String>, i64, String, String, String, String, String, String)> =
                    ent_stmt.query_map([topic_id], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?))
                    }).unwrap().filter_map(Result::ok).collect();
                drop(ent_stmt);

                let mut id_map: HashMap<String, String> = HashMap::new();
                for r in &rows {
                    id_map.insert(r.0.clone(), Uuid::new_v4().to_string());
                }
                for (old_id, old_parent, kind, tpl, sort_order, status, origin, title, p_json, p_hash, s_hash) in rows {
                    let new_eid = id_map[&old_id].clone();
                    let new_parent = old_parent.and_then(|p| id_map.get(&p).cloned());
                    let new_rev = Uuid::new_v4().to_string();
                    ctx.tx
                        .execute(
                            "INSERT INTO entities (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9, ?10, ?10)",
                            params![&new_eid, &new_tid, &new_parent, &kind, &tpl, sort_order, &new_rev, &status, &origin, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.tx
                        .execute(
                            "INSERT INTO content_revisions (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                             VALUES (?1, ?2, ?3, 'semantic', ?4, ?5, ?6, ?7, ?8)",
                            params![&new_rev, &new_eid, &origin, &title, &p_json, &p_hash, &s_hash, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                ctx.tx
                    .execute(
                        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                         VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                        params![&new_tid, &unique_name, normalize_search_key(&unique_name), &src_desc, normalize_search_key(&src_desc)],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event("knowledge.changed", json!({ "topic_ids": [&new_tid], "subtype": "topic_duplicated" }));
                load_topic_projection(&ctx.tx, &new_tid)
            },
        )?;
        Ok((proj, events))
    }

    pub fn get_delete_topics_impact(
        &self,
        generation: Option<&str>,
        topic_ids: &[Id],
    ) -> Result<ImpactProjection, DomainError> {
        let (meta, counts) = self.boot.db.with_read(generation, |conn, _| {
            let mut chapters = 0i64;
            let mut lessons = 0i64;
            let mut flashcards = 0i64;
            let mut questions = 0i64;
            for tid in topic_ids {
                chapters += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'chapter' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
                lessons += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'lesson' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
                flashcards += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'flashcard' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
                questions += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'question' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
            }
            let mut map = BTreeMap::new();
            map.insert("topics".into(), topic_ids.len() as i64);
            map.insert("chapters".into(), chapters);
            map.insert("lessons".into(), lessons);
            map.insert("flashcards".into(), flashcards);
            map.insert("questions".into(), questions);
            Ok(map)
        })?;
        let token = self.issue_impact_token(&meta.generation_id, "delete_topics", &json!({ "topic_ids": topic_ids }));
        Ok(ImpactProjection {
            token,
            affected_ids: topic_ids.to_vec(),
            counts,
            history_policy: "Xóa vĩnh viễn lịch ôn FSRS và tiến độ của các chủ đề này; file gốc ngoài ứng dụng không bị ảnh hưởng.".into(),
            revision_class: None,
        })
    }

    pub fn delete_topics(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_ids: &[Id],
        impact_token: Option<&str>,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let cur_gen = self.boot.db.current_meta()?.generation_id;
        if let Some(tok) = impact_token {
            self.verify_impact_token(tok, &cur_gen, "delete_topics", &json!({ "topic_ids": topic_ids }))?;
        }
        let (_, removed, events) = self.boot.db.with_write(
            request_id,
            generation,
            "delete_topics",
            &json!({ "topic_ids": topic_ids }),
            |ctx| {
                let now = WriteContext::now_ms();
                let mut out = Vec::new();
                for tid in topic_ids {
                    let n = ctx
                        .tx
                        .execute("UPDATE topics SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL", params![now, tid])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    if n > 0 {
                        let _ = ctx.tx.execute("UPDATE entities SET deleted_at = ?1 WHERE topic_id = ?2 AND deleted_at IS NULL", params![now, tid]);
                        let _ = ctx.tx.execute("DELETE FROM flashcard_schedules WHERE card_id IN (SELECT id FROM entities WHERE topic_id = ?1)", [tid]);
                        let _ = ctx.tx.execute("UPDATE learning_sessions SET status = 'invalidated', lease_id = NULL WHERE topic_id = ?1 AND status IN ('active', 'paused')", [tid]);
                        let _ = ctx.tx.execute("DELETE FROM search_fts WHERE topic_id = ?1", [tid]);
                        out.push(tid.clone());
                    }
                }
                ctx.emit_event("topic.deleted", json!({ "topic_ids": out }));
                Ok(out)
            },
        )?;
        Ok((removed, events))
    }

    /// Save a draft in the private advanced content editor (never publishes or mutates progress).
    pub fn save_content_draft(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        payload: &TemplatePayload,
    ) -> Result<(Id, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, draft_id, events) = self.boot.db.with_write(
            request_id,
            generation,
            "save_content_draft",
            &json!({ "entity_id": entity_id, "payload": payload }),
            |ctx| {
                let base_rev: Option<String> = ctx
                    .tx
                    .query_row("SELECT current_revision_id FROM entities WHERE id = ?1 AND deleted_at IS NULL", [entity_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .flatten();
                let did = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                let p_json = serde_json::to_string(payload).unwrap();
                ctx.tx
                    .execute(
                        "INSERT INTO content_drafts (id, entity_id, base_revision_id, payload_json, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(entity_id) DO UPDATE SET base_revision_id = excluded.base_revision_id, payload_json = excluded.payload_json, updated_at = excluded.updated_at",
                        params![&did, entity_id, base_rev, &p_json, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(did)
            },
        )?;
        Ok((draft_id, events))
    }

    /// Publish a validated template revision atomically (POP-13/14/15/16/19):
    /// Classifies cosmetic vs semantic; on semantic change resets affected FSRS schedule once
    /// and updates `recall_revision_id` (preserving historical `review_events`).
    pub fn publish_content_revision(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        title: &str,
        payload: &TemplatePayload,
    ) -> Result<(EntityNodeProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        validate_template_payload(payload).into_domain_error()?;

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "publish_content_revision",
            &json!({ "entity_id": entity_id, "title": title, "payload": payload }),
            |ctx| {
                let (topic_id, kind, cur_rev_opt, old_json_opt): (String, String, Option<String>, Option<String>) = ctx
                    .tx
                    .query_row(
                        "SELECT e.topic_id, e.kind, e.current_revision_id, cr.payload_json
                         FROM entities e
                         LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                         WHERE e.id = ?1 AND e.deleted_at IS NULL",
                        [entity_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy nội dung."))?;

                let rev_class = old_json_opt
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<TemplatePayload>(s).ok())
                    .map(|old_p| classify_payload_change(&old_p, payload))
                    .unwrap_or(RevisionClass::Semantic);

                let new_rev = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                let p_json = serde_json::to_string(payload).unwrap();
                let s_hash = compute_semantic_hash(payload);
                let rc_str = match rev_class {
                    RevisionClass::Metadata => "metadata",
                    RevisionClass::Cosmetic => "cosmetic",
                    RevisionClass::Semantic => "semantic",
                    RevisionClass::Structural => "structural",
                };

                ctx.tx
                    .execute(
                        "INSERT INTO content_revisions
                         (id, entity_id, base_revision_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                         VALUES (?1, ?2, ?3, 'user', ?4, ?5, ?6, ?7, ?7, ?8)",
                        params![&new_rev, entity_id, &cur_rev_opt, rc_str, title.trim(), &p_json, &s_hash, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let is_semantic = matches!(rev_class, RevisionClass::Semantic | RevisionClass::Structural);
                if is_semantic {
                    ctx.tx
                        .execute(
                            "UPDATE entities
                             SET template_id = ?1, current_revision_id = ?2, recall_revision_id = ?2,
                                 origin = 'user', status = 'valid', updated_at = ?3
                             WHERE id = ?4",
                            params![payload.template_id(), &new_rev, now, entity_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    // Semantic recall target change resets active schedule once (history preserved!)
                    if kind == "flashcard" {
                        let _ = ctx.tx.execute("DELETE FROM flashcard_schedules WHERE card_id = ?1", [entity_id]);
                        ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [entity_id], "topic_ids": [&topic_id] }));
                    }
                } else {
                    ctx.tx
                        .execute(
                            "UPDATE entities
                             SET template_id = ?1, current_revision_id = ?2, origin = 'user', updated_at = ?3
                             WHERE id = ?4",
                            params![payload.template_id(), &new_rev, now, entity_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                let _ = ctx.tx.execute("DELETE FROM content_drafts WHERE entity_id = ?1", [entity_id]);
                ctx.emit_event(
                    "knowledge.changed",
                    json!({ "topic_ids": [&topic_id], "entity_ids": [entity_id], "revision_class": rc_str }),
                );

                Ok(EntityNodeProjection {
                    id: entity_id.to_string(),
                    parent_id: None,
                    kind,
                    template_id: Some(payload.template_id().to_string()),
                    sort_order: 0,
                    current_revision_id: Some(new_rev),
                    status: "valid".into(),
                    title: title.trim().to_string(),
                    payload: serde_json::to_value(payload).unwrap(),
                    completed: false,
                })
            },
        )?;
        Ok((proj, events))
    }

    pub fn detach_source(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        source_version_id: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, ok, events) = self.boot.db.with_write(
            request_id,
            generation,
            "detach_source",
            &json!({ "topic_id": topic_id, "source_version_id": source_version_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let n = ctx
                    .tx
                    .execute(
                        "UPDATE topic_documents SET detached_at = ?1 WHERE topic_id = ?2 AND source_version_id = ?3 AND detached_at IS NULL",
                        params![now, topic_id, source_version_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("library.metadata_changed", json!({ "topic_id": topic_id, "detached_source": source_version_id }));
                Ok(n > 0)
            },
        )?;
        Ok((ok, events))
    }

    pub fn resolve_or_dismiss_issue(
        &self,
        request_id: &str,
        generation: Option<&str>,
        issue_id: &str,
        action: &str, // "apply" | "resolve" | "dismiss"
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let next_state = if action == "dismiss" { "dismissed" } else { "resolved" };
        let (_, done, events) = self.boot.db.with_write(
            request_id,
            generation,
            "resolve_review_issue",
            &json!({ "issue_id": issue_id, "action": action }),
            |ctx| {
                let (topic_id, target_eid, issue_kind, prop_json): (String, Option<String>, String, Option<String>) = ctx
                    .tx
                    .query_row(
                        "SELECT topic_id, target_entity_id, kind, proposed_payload_json FROM review_issues WHERE id = ?1",
                        [issue_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy mục cần kiểm tra."))?;

                let now = WriteContext::now_ms();
                if action == "apply" && issue_kind == "proposal" {
                    if let (Some(eid), Some(raw_prop)) = (&target_eid, &prop_json) {
                        if let Ok(tpl) = serde_json::from_str::<TemplatePayload>(raw_prop) {
                            validate_template_payload(&tpl).into_domain_error()?;
                            let cur_rev: Option<String> = ctx
                                .tx
                                .query_row("SELECT current_revision_id FROM entities WHERE id = ?1 AND deleted_at IS NULL", [eid], |r| r.get(0))
                                .optional()
                                .ok()
                                .flatten();
                            let new_rev = Uuid::new_v4().to_string();
                            let p_json = serde_json::to_string(&tpl).unwrap();
                            let s_hash = compute_semantic_hash(&tpl);
                            let title = serde_json::to_value(&tpl)
                                .ok()
                                .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(|s| s.to_string()))
                                .unwrap_or_else(|| "Nội dung cập nhật".into());
                            ctx.tx
                                .execute(
                                    "INSERT INTO content_revisions
                                     (id, entity_id, base_revision_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                                     VALUES (?1, ?2, ?3, 'source', 'semantic', ?4, ?5, ?6, ?6, ?7)",
                                    params![&new_rev, eid, cur_rev, &title, &p_json, &s_hash, now],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            ctx.tx
                                .execute(
                                    "UPDATE entities SET template_id = ?1, current_revision_id = ?2, recall_revision_id = ?2, status = 'valid', updated_at = ?3 WHERE id = ?4",
                                    params![tpl.template_id(), &new_rev, now, eid],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            ctx.emit_event("knowledge.changed", json!({ "topic_ids": [&topic_id], "entity_ids": [eid], "subtype": "proposal_applied" }));
                        }
                    }
                }

                ctx.tx
                    .execute("UPDATE review_issues SET state = ?1, updated_at = ?2 WHERE id = ?3", params![next_state, now, issue_id])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                if next_state == "resolved" {
                    if let Some(eid) = target_eid {
                        let _ = ctx.tx.execute("UPDATE entities SET status = 'valid', updated_at = ?1 WHERE id = ?2 AND status = 'suspended'", params![now, eid]);
                    }
                }
                ctx.emit_event("review_issues.changed", json!({ "topic_id": topic_id, "issue_id": issue_id, "state": next_state }));
                Ok(true)
            },
        )?;
        Ok((done, events))
    }

    pub fn create_practice_entity(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        parent_id: Option<&str>,
        title: &str,
        payload: &TemplatePayload,
    ) -> Result<(EntityNodeProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        validate_template_payload(payload).into_domain_error()?;
        let kind = payload.expected_entity_kind().as_str().to_string();
        let clean_title = if title.trim().is_empty() {
            "Mục mới".to_string()
        } else {
            title.trim().to_string()
        };

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "create_practice_entity",
            &json!({ "topic_id": topic_id, "parent_id": parent_id, "kind": &kind, "title": &clean_title, "payload": payload }),
            |ctx| {
                let target_parent: Option<String> = if let Some(pid) = parent_id {
                    Some(pid.to_string())
                } else {
                    ctx.tx
                        .query_row(
                            "SELECT id FROM entities WHERE topic_id = ?1 AND kind = 'chapter' AND deleted_at IS NULL ORDER BY sort_order ASC LIMIT 1",
                            [topic_id],
                            |r| r.get(0),
                        )
                        .optional()
                        .ok()
                        .flatten()
                };
                let max_ord: i64 = ctx
                    .tx
                    .query_row("SELECT COALESCE(MAX(sort_order), 0) FROM entities WHERE topic_id = ?1 AND kind = ?2", params![topic_id, &kind], |r| r.get(0))
                    .unwrap_or(0);
                let eid = Uuid::new_v4().to_string();
                let rev_id = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                let p_json = serde_json::to_string(payload).unwrap();
                let s_hash = compute_semantic_hash(payload);
                ctx.tx
                    .execute(
                        "INSERT INTO entities
                         (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 'valid', 'user', ?8, ?8)",
                        params![&eid, topic_id, target_parent, &kind, payload.template_id(), max_ord + 1, &rev_id, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO content_revisions
                         (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                         VALUES (?1, ?2, 'user', 'semantic', ?3, ?4, ?5, ?5, ?6)",
                        params![&rev_id, &eid, &clean_title, &p_json, &s_hash, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                         VALUES (?1, ?2, 'practice', ?3, ?4, ?5, '')",
                        params![&eid, topic_id, &clean_title, normalize_search_key(&clean_title), payload.template_id()],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("knowledge.changed", json!({ "topic_ids": [topic_id], "entity_ids": [&eid], "subtype": "entity_created" }));
                Ok(EntityNodeProjection {
                    id: eid,
                    parent_id: target_parent,
                    kind: kind.clone(),
                    template_id: Some(payload.template_id().to_string()),
                    sort_order: max_ord + 1,
                    current_revision_id: Some(rev_id),
                    status: "valid".into(),
                    title: clean_title.clone(),
                    payload: serde_json::to_value(payload).unwrap(),
                    completed: false,
                })
            },
        )?;
        Ok((proj, events))
    }

    /// Stage a read-only copy of an imported source blob under `cache_dir/open_external/` with its safe filename for macOS Preview.
    pub fn prepare_external_source_file(
        &self,
        generation: Option<&str>,
        source_version_id: &str,
    ) -> Result<String, DomainError> {
        let (_, (filename, sha_opt)) = self.boot.db.with_read(generation, |conn, _| {
            conn.query_row(
                "SELECT filename, blob_sha256 FROM document_versions WHERE id = ?1",
                [source_version_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
            )
            .optional()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
            .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Không tìm thấy tài liệu nguồn."))
        })?;
        let sha = sha_opt.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Bản lưu nguồn không còn tồn tại."))?;
        let blob_path = self.boot.blobs.read().unwrap().resolve_blob_path(&sha)?;
        let safe_name: String = Path::new(&filename)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("source_document")
            .chars()
            .map(|c| if c == '/' || c == '\\' || c == '\0' { '_' } else { c })
            .collect();
        let ext_dir = self.boot.cache_dir.join("open_external");
        fs::create_dir_all(&ext_dir).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        let dst = ext_dir.join(format!("{}-{}", &sha[..8], safe_name));
        fs::copy(&blob_path, &dst).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        Ok(dst.to_string_lossy().to_string())
    }

    /// Global / Library FTS5 search with Vietnamese accent folding (`đ→d`) and literal quoting.
    /// NEVER leaks locked/hidden answers because `search_fts` only indexes safe metadata (DSH-T17).
    pub fn search(
        &self,
        generation: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SearchHitProjection>, DomainError> {
        let norm = normalize_search_key(query);
        if norm.is_empty() {
            return Ok(Vec::new());
        }
        // Escape FTS5 syntax operators safely by quoting each whitespace token as a literal prefix
        let fts_expr: String = norm
            .split_whitespace()
            .filter(|t| !t.is_empty())
            .map(|t| format!("\"{}\"*", t.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" ");

        let cap = limit.clamp(1, 50) as i64;
        let (_, hits) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT entity_id, topic_id, group_kind, title_raw, subtitle_raw
                     FROM search_fts
                     WHERE search_fts MATCH ?1
                     ORDER BY bm25(search_fts) ASC, entity_id ASC
                     LIMIT ?2",
                )
                .map_err(|e| DomainError::new("SEARCH_FAILED", e.to_string(), true))?;
            let rows = stmt
                .query_map(params![&fts_expr, cap], |r| {
                    Ok(SearchHitProjection {
                        entity_id: r.get(0)?,
                        topic_id: r.get(1)?,
                        group_kind: r.get(2)?,
                        title: r.get(3)?,
                        subtitle: r.get(4)?,
                    })
                })
                .map_err(|e| DomainError::new("SEARCH_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })?;
        Ok(hits)
    }

    /// Render a source document page for `UI-009 Source Viewer` (native PNG for PDF; text for DOCX/MD/TXT).
    pub fn render_source_page(
        &self,
        generation: Option<&str>,
        source_version_id: &str,
        page: u32,
        scale_percent: f64,
    ) -> Result<SourcePageRender, DomainError> {
        let (_, (filename, format, blob_sha_opt, page_count, is_missing)) =
            self.boot.db.with_read(generation, |conn, _| {
                conn.query_row(
                    "SELECT filename, format, blob_sha256, COALESCE(page_count, 1), is_missing
                     FROM document_versions WHERE id = ?1",
                    [source_version_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, i64>(4)? == 1,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Không tìm thấy tài liệu nguồn."))
            })?;

        let Some(sha) = blob_sha_opt else {
            return Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: page.max(1),
                total_pages: page_count.max(1) as u32,
                is_missing: true,
                image_data_url: None,
                text_content: None,
            });
        };

        let blob_path = match self.boot.blobs.read().unwrap().resolve_blob_path(&sha) {
            Ok(p) => p,
            Err(_) => {
                return Ok(SourcePageRender {
                    source_version_id: source_version_id.to_string(),
                    filename,
                    format,
                    page: page.max(1),
                    total_pages: page_count.max(1) as u32,
                    is_missing: true,
                    image_data_url: None,
                    text_content: None,
                });
            }
        };

        if format == "pdf" && !is_missing {
            let safe_page = page.clamp(1, page_count.max(1) as u32);
            let png = render_pdf_page_png(&blob_path, None, safe_page, scale_percent)?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
            Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: safe_page,
                total_pages: page_count.max(1) as u32,
                is_missing: false,
                image_data_url: Some(format!("data:image/png;base64,{b64}")),
                text_content: None,
            })
        } else {
            let text_body = fs::read_to_string(&blob_path).unwrap_or_default();
            Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: 1,
                total_pages: 1,
                is_missing,
                image_data_url: None,
                text_content: Some(text_body),
            })
        }
    }

    /// Export selected topics to a clean `KnowledgePackageV1` JSON file (no FSRS, history, or raw binary blobs).
    pub fn export_knowledge_json(
        &self,
        generation: Option<&str>,
        topic_ids: &[Id],
        dest_path: &Path,
    ) -> Result<usize, DomainError> {
        let (_, pkg) = self.boot.db.with_read(generation, |conn, _| {
            let mut pkg_topics = Vec::new();
            for tid in topic_ids {
                let proj = load_topic_projection(conn, tid)?;
                let sources = proj
                    .sources
                    .iter()
                    .map(|s| PackageSourceMeta {
                        id: s.id.clone(),
                        filename: s.filename.clone(),
                        format: s.format.clone(),
                        sha256: conn
                            .query_row("SELECT blob_sha256 FROM document_versions WHERE id = ?1", [&s.id], |r| r.get(0))
                            .ok()
                            .flatten(),
                        byte_length: s.byte_length.max(0) as u64,
                    })
                    .collect();

                let entities = proj
                    .entities
                    .iter()
                    .map(|e| PackageNode {
                        id: e.id.clone(),
                        parent_id: e.parent_id.clone(),
                        kind: e.kind.clone(),
                        sort_order: e.sort_order,
                        title: e.title.clone(),
                        payload: serde_json::from_value::<TemplatePayload>(e.payload.clone()).ok(),
                        dependency_ids: Vec::new(),
                        source_version_ids: Vec::new(),
                    })
                    .collect();

                pkg_topics.push(PackageTopic {
                    id: proj.id,
                    title: proj.title,
                    description: proj.description,
                    folder_name: Some(proj.folder_name),
                    kind: TopicKind::from_str(&proj.kind).unwrap_or(TopicKind::Structured),
                    sources,
                    entities,
                });
            }
            Ok(KnowledgePackageV1 {
                package_type: "knowledge".into(),
                schema_version: KNOWLEDGE_PACKAGE_SCHEMA_VERSION,
                exported_at: Utc::now().to_rfc3339(),
                topics: pkg_topics,
            })
        })?;

        let serialized = serde_json::to_vec_pretty(&pkg)
            .map_err(|e| DomainError::new("EXPORT_FAILED", e.to_string(), false))?;
        let tmp = dest_path.with_extension("json.tmp");
        fs::write(&tmp, &serialized)
            .map_err(|e| DomainError::new("EXPORT_FAILED", e.to_string(), true))?;
        fs::rename(&tmp, dest_path)
            .map_err(|e| DomainError::new("EXPORT_FAILED", e.to_string(), true))?;
        Ok(pkg.topics.len())
    }
}

fn unique_topic_title_in_folder(
    conn: &Connection,
    folder_id: &str,
    base: &str,
    exclude_topic_id: Option<&str>,
) -> Result<String, DomainError> {
    for suffix in 0..100 {
        let cand = if suffix == 0 {
            base.to_string()
        } else {
            format!("{} ({})", base, suffix + 1)
        };
        let norm = normalize_entity_name(&cand);
        let dup: Option<String> = conn
            .query_row(
                "SELECT id FROM topics
                 WHERE folder_id = ?1 AND normalized_name = ?2 AND deleted_at IS NULL
                   AND (?3 IS NULL OR id != ?3)",
                params![folder_id, &norm, exclude_topic_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        if dup.is_none() {
            return Ok(cand);
        }
    }
    Ok(format!("{} ({})", base, &Uuid::new_v4().to_string()[..4]))
}

pub fn load_topic_projection(conn: &Connection, topic_id: &str) -> Result<TopicProjection, DomainError> {
    let row = conn
        .query_row(
            "SELECT t.id, t.folder_id, f.name, t.title, t.description, t.kind, t.metadata_rev,
                    (SELECT last_access_at FROM topic_access ta WHERE ta.topic_id = t.id)
             FROM topics t
             JOIN folders f ON f.id = t.folder_id
             WHERE t.id = ?1 AND t.deleted_at IS NULL",
            [topic_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            },
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."))?;

    let mut s_stmt = conn
        .prepare(
            "SELECT dv.id, dv.filename, dv.format, dv.byte_length, dv.page_count, dv.is_missing
             FROM topic_documents td
             JOIN document_versions dv ON dv.id = td.source_version_id
             WHERE td.topic_id = ?1 AND td.detached_at IS NULL
             ORDER BY td.linked_at DESC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let sources: Vec<SourceDocProjection> = s_stmt
        .query_map([topic_id], |r| {
            Ok(SourceDocProjection {
                id: r.get(0)?,
                filename: r.get(1)?,
                format: r.get(2)?,
                byte_length: r.get(3)?,
                page_count: r.get(4)?,
                is_missing: r.get::<_, i64>(5)? == 1,
            })
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let mut e_stmt = conn
        .prepare(
            "SELECT e.id, e.parent_id, e.kind, e.template_id, e.sort_order, e.current_revision_id, e.status,
                    COALESCE(cr.title, ''), COALESCE(cr.payload_json, '{}'),
                    EXISTS(SELECT 1 FROM lesson_progress lp WHERE lp.lesson_id = e.id AND lp.completed_revision_id = e.current_revision_id)
             FROM entities e
             LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
             WHERE e.topic_id = ?1 AND e.deleted_at IS NULL
             ORDER BY e.sort_order ASC, e.id ASC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let entities: Vec<EntityNodeProjection> = e_stmt
        .query_map([topic_id], |r| {
            let p_str: String = r.get(8)?;
            Ok(EntityNodeProjection {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                kind: r.get(2)?,
                template_id: r.get(3)?,
                sort_order: r.get(4)?,
                current_revision_id: r.get(5)?,
                status: r.get(6)?,
                title: r.get(7)?,
                payload: serde_json::from_str(&p_str).unwrap_or(json!({})),
                completed: r.get::<_, i64>(9)? == 1,
            })
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let mut i_stmt = conn
        .prepare(
            "SELECT id, topic_id, target_entity_id, kind, reason_code, title, detail, state, old_payload_json, proposed_payload_json, source_label
             FROM review_issues
             WHERE topic_id = ?1 AND state = 'open'
             ORDER BY created_at DESC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let issues: Vec<ReviewIssueProjection> = i_stmt
        .query_map([topic_id], |r| {
            let old_s: Option<String> = r.get(8)?;
            let new_s: Option<String> = r.get(9)?;
            let old_val = old_s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
            let new_val = new_s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
            Ok(ReviewIssueProjection {
                id: r.get(0)?,
                topic_id: r.get(1)?,
                target_entity_id: r.get(2)?,
                kind: r.get(3)?,
                reason_code: r.get(4)?,
                title: r.get(5)?,
                detail: r.get(6)?,
                state: r.get(7)?,
                old_text: old_val.as_ref().and_then(summarize_payload_preview),
                proposed_text: new_val.as_ref().and_then(summarize_payload_preview),
                old_payload: old_val,
                proposed_payload: new_val,
                source_label: r.get(10)?,
            })
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let valid_lessons = entities
        .iter()
        .filter(|e| e.kind == "lesson" && e.status == "valid")
        .count() as i64;
    let completed_lessons = entities
        .iter()
        .filter(|e| e.kind == "lesson" && e.status == "valid" && e.completed)
        .count() as i64;
    let open_issue_count = issues.len() as i64;
    let readiness = if open_issue_count > 0 {
        "needs_review"
    } else if valid_lessons == 0 && row.5 == "structured" {
        "no_lessons"
    } else {
        "ready"
    };

    Ok(TopicProjection {
        id: row.0,
        folder_id: row.1,
        folder_name: row.2,
        title: row.3,
        description: row.4,
        kind: row.5,
        metadata_rev: row.6,
        completed_lessons,
        valid_lessons,
        readiness: readiness.into(),
        open_issue_count,
        last_access_at: row.7,
        sources,
        entities,
        issues,
    })
}

fn summarize_payload_preview(v: &Value) -> Option<String> {
    let mut parts = Vec::new();
    for key in ["title", "definition", "explanation", "question", "statement", "text", "situation"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                parts.push(t.to_string());
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" — "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_services::import_service::{ImportService, StartImportPayload};
    use tempfile::tempdir;

    #[test]
    fn library_crud_duplicate_export_and_fts5_no_answer_leak() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());

        let md = dir.path().join("Kiến Thức.md");
        fs::write(&md, "# Chương 1\n## Bài 1\nPrompt là SECRET_ANSWER_XYZ_999 giúp điều khiển AI.\n").unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("r1", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();

        // FTS5 finds accent-folded Vietnamese title ("kien thuc")
        let hits = lib.search(Some(&gen), "kien thuc", 20).unwrap();
        assert!(!hits.is_empty());

        // DSH-T17: FTS5 MUST NOT return locked flashcard/QA answer text!
        let leak_hits = lib.search(Some(&gen), "SECRET_ANSWER_XYZ_999", 20).unwrap();
        assert!(leak_hits.is_empty());

        // Folder CRUD + move + duplicate + export JSON
        let (folder, _) = lib.create_folder("rf1", Some(&gen), "Công nghệ").unwrap();
        lib.move_topics("rm1", Some(&gen), &[tid.clone()], &folder.id).unwrap();
        let (dup, _) = lib.duplicate_topic("rd1", Some(&gen), &tid, None, Some(&folder.id)).unwrap();
        assert_ne!(dup.id, tid);

        let export_path = dir.path().join("out.json");
        let count = lib.export_knowledge_json(Some(&gen), &[tid.clone()], &export_path).unwrap();
        assert_eq!(count, 1);

        // Delete folder safely moves topics back to Chưa phân loại
        let (moved_back, _) = lib.delete_folder("rdf1", Some(&gen), &folder.id).unwrap();
        assert_eq!(moved_back.len(), 2);

        // Delete topic requires valid impact_token
        let impact = lib.get_delete_topics_impact(Some(&gen), &[dup.id.clone()]).unwrap();
        let (deleted, _) = lib.delete_topics("rdel1", Some(&gen), &[dup.id.clone()], Some(&impact.token)).unwrap();
        assert_eq!(deleted.len(), 1);
    }

    #[test]
    fn reprocess_proposal_apply_updates_target_entity_and_create_practice_works() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());

        let md = dir.path().join("Notes.md");
        fs::write(&md, "# Chương 1\n## Bài 1\nPrompt là chỉ dẫn đầu vào cho AI.\n").unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("ri", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();

        // Create practice flashcard entity via UI-016 editor endpoint
        let (created_fc, _) = lib.create_practice_entity(
            "rcp1",
            Some(&gen),
            &tid,
            None,
            "Thẻ mới",
            &TemplatePayload::FT01 {
                question: "Token là gì?".into(),
                answer: "Đơn vị văn bản nhỏ nhất.".into(),
                explanation: Some("Mô hình xử lý theo token.".into()),
            },
        ).unwrap();
        assert_eq!(created_fc.kind, "flashcard");
        assert_eq!(created_fc.template_id.as_deref(), Some("F-T01"));

        // Reprocess creates linked proposal with target_entity_id + preview strings
        let (prop_ids, _) = imp.reprocess_document("rrep", Some(&gen), &tid, None).unwrap();
        assert!(!prop_ids.is_empty());
        let detail = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        let prop = detail.issues.iter().find(|i| i.kind == "proposal").unwrap();
        assert!(prop.target_entity_id.is_some());
        assert!(prop.proposed_text.is_some());

        // Apply updates target entity revision & resolves issue
        let (applied, _) = lib.resolve_or_dismiss_issue("rapply", Some(&gen), &prop.id, "apply").unwrap();
        assert!(applied);
        let detail_after = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        assert!(detail_after.issues.iter().all(|i| i.id != prop.id));
    }
}
