use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::knowledge_engine::{synthesize_rule_first, SynthesizedPracticeItem, SynthesizedTopic};
use crate::domain::types::{
    canonical_json_sha256, normalize_entity_name, normalize_search_key, DomainError, EventEnvelope,
    Id, SYSTEM_UNCLASSIFIED_FOLDER_ID,
};
use crate::domain::validator::compute_semantic_hash;
use crate::infra::ai::manifest::find_model_manifest;
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime};
use crate::infra::db::WriteContext;
use crate::infra::extractors::json_pkg::{parse_knowledge_package_file, remap_package_ids};
use crate::infra::extractors::{extract_file, DocumentFormat};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedFileHandle {
    pub handle_id: Id,
    pub display_name: String,
    pub path: PathBuf,
    pub format: String,
    pub byte_length: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartImportPayload {
    pub handle_ids: Vec<Id>,
    pub target_mode: String, // "separate" | "existing" | "group"
    pub target_folder_id: Option<Id>,
    pub target_topic_id: Option<Id>,
    pub group_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskJobView {
    pub id: Id,
    pub batch_id: Id,
    pub filename: String,
    pub format: String,
    pub stage: String,
    pub state: String,
    pub job_version: i64,
    pub attempt: i64,
    pub completed_units: i64,
    pub total_units: Option<i64>,
    pub unit_kind: String,
    pub published_topic_ids: Vec<Id>,
    pub issue_ids: Vec<Id>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub duplicate_existing_topic: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartImportResult {
    pub batch_id: Id,
    pub job_ids: Vec<Id>,
    pub rejected_rows: Vec<(Id, String)>,
}

pub struct ImportService {
    boot: Arc<AppBootstrap>,
    ai_runtime: Option<Arc<LocalAiRuntime>>,
    handles: Mutex<HashMap<Id, StagedFileHandle>>,
    cancelled_jobs: Mutex<std::collections::HashSet<Id>>,
    /// Ephemeral RAM-only PDF passwords keyed by job_id; cleared immediately after 1 attempt (Spec B §7.1)
    ephemeral_passwords: Mutex<HashMap<Id, String>>,
    worker_lock: Mutex<()>,
}

impl ImportService {
    pub fn new(boot: Arc<AppBootstrap>) -> Self {
        Self::new_with_ai(boot, None)
    }

    pub fn new_with_ai(boot: Arc<AppBootstrap>, ai_runtime: Option<Arc<LocalAiRuntime>>) -> Self {
        Self {
            boot,
            ai_runtime,
            handles: Mutex::new(HashMap::new()),
            cancelled_jobs: Mutex::new(std::collections::HashSet::new()),
            ephemeral_passwords: Mutex::new(HashMap::new()),
            worker_lock: Mutex::new(()),
        }
    }

    /// Register OS-picked / dropped external file paths into opaque handle IDs (Spec B §7.1).
    pub fn register_native_paths(&self, paths: &[PathBuf]) -> Vec<StagedFileHandle> {
        let mut results = Vec::new();
        let mut map = self.handles.lock().unwrap();
        for p in paths {
            // Dedup repeated identical path handle
            if let Some(existing) = map.values().find(|h| &h.path == p) {
                results.push(existing.clone());
                continue;
            }
            let display_name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Tài liệu")
                .to_string();
            let handle_id = Uuid::new_v4().to_string();

            let (format_str, byte_len, error) = match fs::symlink_metadata(p) {
                Ok(meta) if meta.is_file() => {
                    let mut head = [0u8; 16];
                    let n = File::open(p)
                        .and_then(|mut f| f.read(&mut head))
                        .unwrap_or(0);
                    match DocumentFormat::detect(p, &head[..n]) {
                        Ok(fmt) => (fmt.as_str().to_string(), meta.len(), None),
                        Err(e) => ("unknown".to_string(), meta.len(), Some(e.message_key)),
                    }
                }
                Ok(_) => (
                    "unknown".to_string(),
                    0,
                    Some("Chỉ hỗ trợ file thông thường, không nhập thư mục hoặc symlink.".into()),
                ),
                Err(e) => ("unknown".to_string(), 0, Some(e.to_string())),
            };

            let handle = StagedFileHandle {
                handle_id: handle_id.clone(),
                display_name,
                path: p.clone(),
                format: format_str,
                byte_length: byte_len,
                error,
            };
            map.insert(handle_id, handle.clone());
            results.push(handle);
        }
        results
    }

    pub fn release_handles(&self, handle_ids: &[Id]) {
        if let Ok(mut map) = self.handles.lock() {
            for id in handle_ids {
                map.remove(id);
            }
        }
    }

    /// Durable `start_import` admission (Spec B §7.1, §8):
    /// Validates target folder/topic & handles, stages valid blobs (CP0), creates durable batch + jobs.
    pub fn start_import(
        &self,
        request_id: &str,
        generation: Option<&str>,
        payload: &StartImportPayload,
    ) -> Result<(StartImportResult, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;

        let mut valid_handles = Vec::new();
        let mut rejected_rows = Vec::new();
        {
            let map = self.handles.lock().unwrap();
            for hid in &payload.handle_ids {
                match map.get(hid) {
                    Some(h) if h.error.is_none() => valid_handles.push(h.clone()),
                    Some(h) => rejected_rows.push((
                        hid.clone(),
                        h.error.clone().unwrap_or_else(|| "UNSUPPORTED_FORMAT".into()),
                    )),
                    None => rejected_rows.push((hid.clone(), "SOURCE_NOT_FOUND".into())),
                }
            }
        }

        if valid_handles.is_empty() {
            return Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                "không có tệp hợp lệ để nhập",
                false,
            ));
        }

        // Stage files outside DB write lock (Spec A §4: no long filesystem I/O inside SQLite write tx)
        let mut staged_items = Vec::new();
        {
            let blobs = self.boot.blobs.read().unwrap();
            for h in &valid_handles {
                let staged = blobs.stage_external_file(&h.path)?;
                staged_items.push((h.clone(), staged));
            }
        }

        let target_mode = match payload.target_mode.as_str() {
            "existing" | "group" => payload.target_mode.clone(),
            _ => "separate".to_string(),
        };

        let (_, res, events) = self.boot.db.with_write(
            request_id,
            generation,
            "start_import",
            payload,
            |ctx| {
                // Validate destination folder or existing topic
                let folder_id = payload
                    .target_folder_id
                    .as_deref()
                    .unwrap_or(SYSTEM_UNCLASSIFIED_FOLDER_ID)
                    .to_string();
                if target_mode == "existing" {
                    let Some(ref tid) = payload.target_topic_id else {
                        return Err(DomainError::invalid_input("target_topic_id", "target topic required"));
                    };
                    let exists: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT id FROM topics WHERE id = ?1 AND deleted_at IS NULL",
                            [tid],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    if exists.is_none() {
                        return Err(DomainError::not_found("TOPIC_NOT_FOUND", "target topic no longer exists"));
                    }
                } else {
                    let exists: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT id FROM folders WHERE id = ?1 AND deleted_at IS NULL",
                            [&folder_id],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    if exists.is_none() {
                        return Err(DomainError::not_found("FOLDER_NOT_FOUND", "target folder no longer exists"));
                    }
                }

                let now = WriteContext::now_ms();
                let batch_id = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "INSERT INTO import_batches
                         (id, request_id, target_mode, target_folder_id, target_topic_id, group_title, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            &batch_id,
                            request_id,
                            &target_mode,
                            &folder_id,
                            &payload.target_topic_id,
                            &payload.group_title,
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let mut job_ids = Vec::new();
                for (h, staged) in &staged_items {
                    ctx.tx
                        .execute(
                            "INSERT OR IGNORE INTO source_blobs (sha256, relative_path, byte_length, state, created_at)
                             VALUES (?1, ?2, ?3, 'ready', ?4)",
                            params![&staged.sha256, &staged.relative_path, staged.byte_length as i64, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    let job_id = Uuid::new_v4().to_string();
                    ctx.tx
                        .execute(
                            "INSERT INTO import_jobs
                             (id, batch_id, source_display_name, source_format, staged_blob_sha256,
                              stage, state, job_version, attempt, completed_units, total_units, unit_kind,
                              policy_hash, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, 'queued', 'queued', 1, 1, 0, NULL, 'items', 'rule-v1', ?6, ?6)",
                            params![&job_id, &batch_id, &h.display_name, &h.format, &staged.sha256, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    // Record CP0 checkpoint
                    ctx.tx
                        .execute(
                            "INSERT INTO import_checkpoints
                             (job_id, cp_index, payload_path, payload_sha256, source_hash, policy_hash, schema_version, created_at)
                             VALUES (?1, 0, ?2, ?3, ?3, 'rule-v1', 1, ?4)",
                            params![&job_id, &staged.relative_path, &staged.sha256, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    ctx.emit_event(
                        "import.job_updated",
                        json!({ "job_id": job_id, "batch_id": batch_id, "state": "queued", "stage": "queued" }),
                    );
                    job_ids.push(job_id);
                }

                Ok(StartImportResult {
                    batch_id,
                    job_ids,
                    rejected_rows: rejected_rows.clone(),
                })
            },
        )?;

        Ok((res, events))
    }

    /// Run the single heavy worker synchronously for one queued job (called by background worker thread or tests).
    pub fn process_job(&self, job_id: &str) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let _guard = self.worker_lock.lock().unwrap();
        self.boot.require_ready_for_mutation()?;

        // Check cancellation before start
        if self.is_cancelled(job_id) {
            return self.mark_job_terminal(job_id, "cancelled", None, None);
        }

        // Load job + batch metadata
        let (meta, job_info) = self.boot.db.with_read(None, |conn, _| {
            let row = conn
                .query_row(
                    "SELECT j.id, j.batch_id, j.source_display_name, j.source_format, j.staged_blob_sha256,
                            j.state, j.job_version, b.target_mode, b.target_folder_id, b.target_topic_id,
                            b.group_title, b.duplicate_batch_decision
                     FROM import_jobs j
                     JOIN import_batches b ON b.id = j.batch_id
                     WHERE j.id = ?1",
                    [job_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, Option<String>>(4)?,
                            r.get::<_, String>(5)?,
                            r.get::<_, i64>(6)?,
                            r.get::<_, String>(7)?,
                            r.get::<_, Option<String>>(8)?,
                            r.get::<_, Option<String>>(9)?,
                            r.get::<_, Option<String>>(10)?,
                            r.get::<_, Option<String>>(11)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            row.ok_or_else(|| DomainError::not_found("JOB_NOT_FOUND", "import job not found"))
        })?;

        let (_, batch_id, display_name, fmt_str, blob_sha_opt, cur_state, _, target_mode, target_folder, target_topic, group_title, batch_dup_dec) =
            job_info;

        let Some(blob_sha) = blob_sha_opt else {
            return self.mark_job_terminal(job_id, "failed", Some("SOURCE_NOT_FOUND"), Some("Thiếu bản lưu tạm của tệp."));
        };

        // Check duplicate SHA-256 against already-linked active topics (POP-03, Spec B §1 & IV3-06)
        if cur_state == "queued" {
            let existing_dup: Option<String> = self
                .boot
                .db
                .with_read(None, |conn, _| {
                    let t: Option<String> = conn
                        .query_row(
                            "SELECT t.title
                             FROM document_versions dv
                             JOIN topic_documents td ON td.source_version_id = dv.id AND td.detached_at IS NULL
                             JOIN topics t ON t.id = td.topic_id AND t.deleted_at IS NULL
                             WHERE dv.blob_sha256 = ?1
                             LIMIT 1",
                            [&blob_sha],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    Ok(t)
                })?
                .1;

            if let Some(existing_title) = existing_dup {
                match batch_dup_dec.as_deref() {
                    Some("skip") => {
                        return self.mark_job_terminal(job_id, "skipped", None, Some(&format!("Đã bỏ qua trùng lặp với {existing_title}")));
                    }
                    Some("independent") => {
                        // Proceed creating independent document version sharing immutable blob
                    }
                    _ => {
                        return self.transition_job_state(
                            job_id,
                            "waiting_duplicate",
                            "preparing",
                            Some("DUPLICATE_SOURCE"),
                            Some(&existing_title),
                        );
                    }
                }
            }
        }

        let blob_path = {
            let blobs = self.boot.blobs.read().unwrap();
            blobs.resolve_blob_path(&blob_sha)?
        };

        // Transition to extracting
        let _ = self.transition_job_state(job_id, "extracting", "extracting", None, None);

        let format = match fmt_str.as_str() {
            "pdf" => DocumentFormat::Pdf,
            "docx" => DocumentFormat::Docx,
            "markdown" => DocumentFormat::Markdown,
            "text" => DocumentFormat::Text,
            "json" => DocumentFormat::Json,
            _ => {
                return self.mark_job_terminal(job_id, "failed", Some("UNSUPPORTED_FORMAT"), Some("Định dạng không được hỗ trợ."));
            }
        };

        // JSON KnowledgePackageV1 direct strict import path (Spec H §1)
        if format == DocumentFormat::Json {
            let pkg = match parse_knowledge_package_file(&blob_path) {
                Ok(p) => remap_package_ids(&p),
                Err(e) => return self.mark_job_terminal(job_id, "failed", Some(&e.code), Some(&e.message_key)),
            };
            return self.commit_json_package_job(
                job_id,
                &meta.generation_id,
                &target_folder.unwrap_or_else(|| SYSTEM_UNCLASSIFIED_FOLDER_ID.to_string()),
                &pkg,
            );
        }

        // Ephemeral RAM-only password (consumed once, immediately removed!)
        let ephem_pw = self.ephemeral_passwords.lock().unwrap().remove(job_id);
        let extracted = match extract_file(&blob_path, &display_name, format, ephem_pw.as_deref()) {
            Ok(doc) => doc,
            Err(e) if e.code == "PDF_PASSWORD_REQUIRED" || e.code == "PDF_PASSWORD_INVALID" => {
                return self.transition_job_state(
                    job_id,
                    "waiting_password",
                    "extracting",
                    Some(&e.code),
                    Some(&e.message_key),
                );
            }
            Err(e) => {
                return self.mark_job_terminal(job_id, "failed", Some(&e.code), Some(&e.message_key));
            }
        };

        if self.is_cancelled(job_id) {
            return self.mark_job_terminal(job_id, "cancelled", None, None);
        }

        // Save CP3 checkpoint (normalized blocks JSON)
        let _ = self.write_checkpoint_file(job_id, 3, &blob_sha, &extracted);
        let _ = self.transition_job_state(job_id, "analyzing", "analyzing", None, None);

        // Rule-first synthesis (CP4-CP6) + optional local AI summary enrichment when user enabled AI & installed model
        let mut synthesized = synthesize_rule_first(&extracted);
        if let Some(ref ai_rt) = self.ai_runtime {
            if let Ok((_, Some((model_path, ctx_size)))) = self.boot.db.with_read(None, |conn, _| {
                let enabled: bool = conn
                    .query_row("SELECT value_json FROM settings WHERE key = 'ai.enabled'", [], |r| r.get::<_, String>(0))
                    .ok()
                    .and_then(|s| serde_json::from_str::<bool>(&s).ok())
                    .unwrap_or(false);
                if !enabled {
                    return Ok(None);
                }
                let sel: Option<String> = conn
                    .query_row("SELECT value_json FROM settings WHERE key = 'ai.selected_model_id'", [], |r| r.get::<_, String>(0))
                    .ok()
                    .and_then(|s| serde_json::from_str::<Option<String>>(&s).ok())
                    .flatten();
                let Some(mid) = sel else {
                    return Ok(None);
                };
                let Some(entry) = find_model_manifest(&mid) else {
                    return Ok(None);
                };
                let mpath = self.boot.data_dir.join("models").join(entry.id).join(entry.filename);
                if mpath.is_file() {
                    Ok(Some((mpath, entry.context_size)))
                } else {
                    Ok(None)
                }
            }) {
                ai_rt.set_intent(AiIntent::On);
                let excerpt: String = extracted
                    .blocks
                    .iter()
                    .take(6)
                    .map(|b| b.normalized_text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let prompt = format!(
                    "Return JSON {{\"description\": \"...\"}} summarizing in Vietnamese within 25 words based ONLY on:\n{}",
                    excerpt.chars().take(1200).collect::<String>()
                );
                if let Ok(raw_json) = ai_rt.run_stage_json(job_id, &model_path, &prompt, ctx_size.min(2048), 96) {
                    if let Ok(v) = serde_json::from_str::<Value>(raw_json.trim()) {
                        if let Some(desc) = v.get("description").and_then(|s| s.as_str()) {
                            let clean = desc.trim();
                            if !clean.is_empty() && clean.chars().count() <= 240 {
                                synthesized.description = clean.to_string();
                            }
                        }
                    }
                }
            }
        }
        let _ = self.write_checkpoint_file(job_id, 6, &blob_sha, &synthesized);

        if self.is_cancelled(job_id) {
            return self.mark_job_terminal(job_id, "cancelled", None, None);
        }

        let _ = self.transition_job_state(job_id, "committing", "committing", None, None);

        // Atomic DB publication (CP7-CP8) — checks generation_id so delete-all/restore blocks stale job (IV3-16)!
        let folder_id = target_folder.unwrap_or_else(|| SYSTEM_UNCLASSIFIED_FOLDER_ID.to_string());
        let byte_len = fs::metadata(&blob_path).map(|m| m.len() as i64).unwrap_or(0);
        let page_count = extracted.page_count.map(|p| p as i64);

        let (_, view, events) = self.boot.db.with_write(
            &format!("cp8-commit-{job_id}"),
            Some(&meta.generation_id),
            "import_commit_cp8",
            &json!({ "job_id": job_id, "blob_sha": blob_sha }),
            |ctx| {
                let now = WriteContext::now_ms();
                let source_ver_id = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "INSERT INTO document_versions
                         (id, blob_sha256, filename, format, byte_length, page_count, is_missing, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                        params![
                            &source_ver_id,
                            &blob_sha,
                            &display_name,
                            format.as_str(),
                            byte_len,
                            page_count,
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let topic_id = if target_mode == "existing" {
                    target_topic
                        .clone()
                        .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "missing target topic"))?
                } else if target_mode == "group" {
                    // Check if an earlier job in the same batch already created the grouped topic
                    let batch_topic_opt: Option<String> = ctx
                        .tx
                        .query_row("SELECT target_topic_id FROM import_batches WHERE id = ?1", [&batch_id], |r| r.get(0))
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .flatten();
                    if let Some(existing_tid) = batch_topic_opt {
                        existing_tid
                    } else {
                        let tid = Uuid::new_v4().to_string();
                        let desired = group_title
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&synthesized.title);
                        let unique_title = resolve_unique_topic_title(&ctx.tx, &folder_id, desired)?;
                        ctx.tx
                            .execute(
                                "INSERT INTO topics
                                 (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                                params![
                                    &tid,
                                    &folder_id,
                                    &unique_title,
                                    normalize_entity_name(&unique_title),
                                    &synthesized.description,
                                    synthesized.kind.as_str(),
                                    now
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute(
                                "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                                 VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                                params![
                                    &tid,
                                    &unique_title,
                                    normalize_search_key(&unique_title),
                                    &synthesized.description,
                                    normalize_search_key(&synthesized.description)
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute("UPDATE import_batches SET target_topic_id = ?1 WHERE id = ?2", params![&tid, &batch_id])
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        tid
                    }
                } else {
                    let tid = Uuid::new_v4().to_string();
                    let unique_title = resolve_unique_topic_title(&ctx.tx, &folder_id, &synthesized.title)?;
                    ctx.tx
                        .execute(
                            "INSERT INTO topics
                             (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                            params![
                                &tid,
                                &folder_id,
                                &unique_title,
                                normalize_entity_name(&unique_title),
                                &synthesized.description,
                                synthesized.kind.as_str(),
                                now
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    // Index topic in safe FTS5
                    ctx.tx
                        .execute(
                            "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                             VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                            params![
                                &tid,
                                &unique_title,
                                normalize_search_key(&unique_title),
                                &synthesized.description,
                                normalize_search_key(&synthesized.description)
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    tid
                };

                ctx.tx
                    .execute(
                        "INSERT OR IGNORE INTO topic_documents (topic_id, source_version_id, linked_at)
                         VALUES (?1, ?2, ?3)",
                        params![&topic_id, &source_ver_id, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                // Index source document in FTS5
                ctx.tx
                    .execute(
                        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                         VALUES (?1, ?2, 'source', ?3, ?4, ?5, '')",
                        params![
                            &source_ver_id,
                            &topic_id,
                            &display_name,
                            normalize_search_key(&display_name),
                            format.as_str()
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let issue_ids = publish_synthesized_topic(ctx, &topic_id, &source_ver_id, &synthesized, now)?;
                let has_lessons = !synthesized.chapters.is_empty();
                let final_state = if !issue_ids.is_empty() || !has_lessons {
                    "partial"
                } else {
                    "completed"
                };

                let pub_topics = vec![topic_id.clone()];
                ctx.tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?1, job_version = job_version + 1,
                             completed_units = ?2, total_units = ?2,
                             published_topic_ids_json = ?3, issue_ids_json = ?4, updated_at = ?5
                         WHERE id = ?6",
                        params![
                            final_state,
                            synthesized.coverage.len() as i64,
                            serde_json::to_string(&pub_topics).unwrap(),
                            serde_json::to_string(&issue_ids).unwrap(),
                            now,
                            job_id
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event(
                    "knowledge.changed",
                    json!({ "topic_ids": pub_topics, "subtype": "import_published" }),
                );
                if !issue_ids.is_empty() {
                    ctx.emit_event(
                        "review_issues.changed",
                        json!({ "topic_id": topic_id, "issue_ids": issue_ids }),
                    );
                }
                ctx.emit_event(
                    "import.job_finished",
                    json!({ "job_id": job_id, "batch_id": batch_id, "state": final_state, "topic_ids": pub_topics }),
                );

                read_task_job_view(&ctx.tx, job_id)
            },
        )?;

        Ok((view, events))
    }

    /// Resolve POP-03 duplicate decision (`skip` | `independent`, optional `apply_remaining` for batch)
    pub fn resolve_duplicate(
        &self,
        request_id: &str,
        generation: Option<&str>,
        job_id: &str,
        decision: &str,
        apply_remaining: bool,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if decision != "skip" && decision != "independent" {
            return Err(DomainError::invalid_input("decision", "must be skip or independent"));
        }

        let (_, (batch_id, next_state), mut events) = self.boot.db.with_write(
            request_id,
            generation,
            "resolve_duplicate",
            &json!({ "job_id": job_id, "decision": decision, "apply_remaining": apply_remaining }),
            |ctx| {
                let (bid, cur_state): (String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT batch_id, state FROM import_jobs WHERE id = ?1",
                        [job_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("JOB_NOT_FOUND", "job not found"))?;
                if cur_state != "waiting_duplicate" {
                    return Err(DomainError::conflict("INVALID_STATE", "job not waiting for duplicate decision", None));
                }
                if apply_remaining {
                    ctx.tx
                        .execute(
                            "UPDATE import_batches SET duplicate_batch_decision = ?1 WHERE id = ?2",
                            params![decision, &bid],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }
                let next = if decision == "skip" { "skipped" } else { "preparing" };
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "UPDATE import_jobs SET state = ?1, stage = ?1, job_version = job_version + 1, updated_at = ?2 WHERE id = ?3",
                        params![next, now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event(
                    "import.job_updated",
                    json!({ "job_id": job_id, "batch_id": bid, "state": next }),
                );
                Ok((bid, next.to_string()))
            },
        )?;
        let _ = batch_id;

        if next_state == "preparing" {
            let (view, ev2) = self.process_job(job_id)?;
            events.extend(ev2);
            Ok((view, events))
        } else {
            let (_, view) = self.boot.db.with_read(None, |c, _| read_task_job_view(c, job_id))?;
            Ok((view, events))
        }
    }

    /// Submit ephemeral RAM-only PDF password for POP-04 (never written to DB/logs/receipts!)
    pub fn submit_pdf_password(
        &self,
        job_id: &str,
        password: Option<&str>,
        skip: bool,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if skip {
            return self.mark_job_terminal(job_id, "skipped", None, Some("Người dùng bỏ qua tài liệu PDF có mật khẩu."));
        }
        let Some(pw) = password else {
            return Err(DomainError::invalid_input("password", "password required"));
        };
        if pw.is_empty() {
            return Err(DomainError::invalid_input("password", "password cannot be empty"));
        }
        // Store in RAM only; process_job removes it immediately on read
        self.ephemeral_passwords
            .lock()
            .unwrap()
            .insert(job_id.to_string(), pw.to_string());
        self.process_job(job_id)
    }

    pub fn cancel_job(&self, job_id: &str) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        self.cancelled_jobs.lock().unwrap().insert(job_id.to_string());
        self.mark_job_terminal(job_id, "cancelled", None, Some("Đã hủy bởi người dùng"))
    }

    pub fn get_task_snapshot(&self, generation: Option<&str>) -> Result<Vec<TaskJobView>, DomainError> {
        let (_, list) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT id FROM import_jobs WHERE hidden_receipt = 0 ORDER BY created_at DESC LIMIT 50",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let ids: Vec<String> = stmt
                .query_map([], |r| r.get(0))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            let mut out = Vec::with_capacity(ids.len());
            for id in ids {
                out.push(read_task_job_view(conn, &id)?);
            }
            Ok(out)
        })?;
        Ok(list)
    }

    pub fn hide_terminal_receipt(&self, job_id: &str) -> Result<(), DomainError> {
        let conn = self.boot.db.lock_writer()?;
        conn.execute(
            "UPDATE import_jobs SET hidden_receipt = 1
             WHERE id = ?1 AND state IN ('completed', 'partial', 'failed', 'cancelled', 'skipped')",
            [job_id],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        Ok(())
    }

    /// Reprocess an existing topic's source document (POP-18) creating safe proposals in `UI-015`
    /// without overwriting user-edited revisions (Spec B §5, IV3-13).
    pub fn reprocess_document(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        source_version_id: Option<&str>,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, src_info) = self.boot.db.with_read(generation, |conn, _| {
            let row = conn
                .query_row(
                    "SELECT dv.id, dv.blob_sha256, dv.filename, dv.format
                     FROM topic_documents td
                     JOIN document_versions dv ON dv.id = td.source_version_id
                     WHERE td.topic_id = ?1 AND td.detached_at IS NULL
                       AND (?2 IS NULL OR dv.id = ?2)
                     LIMIT 1",
                    params![topic_id, source_version_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            row.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "no active source document to reprocess"))
        })?;

        let (_sv_id, sha_opt, filename, fmt_str) = src_info;
        let sha = sha_opt.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "source file missing"))?;
        let blob_path = self.boot.blobs.read().unwrap().resolve_blob_path(&sha)?;
        let fmt = match fmt_str.as_str() {
            "pdf" => DocumentFormat::Pdf,
            "docx" => DocumentFormat::Docx,
            "markdown" => DocumentFormat::Markdown,
            "text" => DocumentFormat::Text,
            _ => return Err(DomainError::new("UNSUPPORTED_FORMAT", "format cannot be reprocessed", false)),
        };

        let extracted = extract_file(&blob_path, &filename, fmt, None)?;
        let synth = synthesize_rule_first(&extracted);

        let (_, proposal_ids, events) = self.boot.db.with_write(
            request_id,
            generation,
            "reprocess_document",
            &json!({ "topic_id": topic_id, "source_version_id": source_version_id }),
            |ctx| {
                // Create non-destructive proposals in review_issues linked to matching existing entities when found
                let existing_slides: Vec<(String, String)> = {
                    let mut st = ctx
                        .tx
                        .prepare(
                            "SELECT e.id, COALESCE(cr.payload_json, '{}')
                             FROM entities e
                             LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                             WHERE e.topic_id = ?1 AND e.kind = 'slide' AND e.deleted_at IS NULL
                             ORDER BY e.sort_order ASC",
                        )
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows = st
                        .query_map([topic_id], |r| Ok((r.get(0)?, r.get(1)?)))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .filter_map(Result::ok)
                        .collect();
                    rows
                };

                let now = WriteContext::now_ms();
                let mut pids = Vec::new();
                let mut slide_idx = 0usize;
                for ch in &synth.chapters {
                    for les in &ch.lessons {
                        for sl in &les.slides {
                            let pid = Uuid::new_v4().to_string();
                            let matched = existing_slides.get(slide_idx);
                            let target_eid = matched.map(|m| m.0.clone());
                            let old_payload = matched.map(|m| m.1.clone());
                            slide_idx += 1;
                            ctx.tx
                                .execute(
                                    "INSERT INTO review_issues
                                     (id, topic_id, target_entity_id, kind, reason_code, title, detail, state, old_payload_json, proposed_payload_json, source_label, created_at, updated_at)
                                     VALUES (?1, ?2, ?3, 'proposal', 'reprocess_proposal', ?4, ?5, 'open', ?6, ?7, ?8, ?9, ?9)",
                                    params![
                                        &pid,
                                        topic_id,
                                        target_eid,
                                        format!("Đề xuất cập nhật: {}", sl.title),
                                        "Đề xuất tổng hợp lại từ tài liệu nguồn. Nội dung bạn đã sửa vẫn được bảo vệ cho tới khi áp dụng.",
                                        old_payload,
                                        serde_json::to_string(&sl.payload).unwrap(),
                                        &filename,
                                        now
                                    ],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            pids.push(pid);
                        }
                    }
                }
                ctx.emit_event(
                    "review_issues.changed",
                    json!({ "topic_id": topic_id, "issue_ids": pids }),
                );
                Ok(pids)
            },
        )?;
        Ok((proposal_ids, events))
    }

    fn is_cancelled(&self, job_id: &str) -> bool {
        self.cancelled_jobs.lock().map(|s| s.contains(job_id)).unwrap_or(false)
    }

    fn write_checkpoint_file<T: Serialize>(&self, job_id: &str, cp: i64, source_hash: &str, data: &T) -> Result<(), DomainError> {
        let root = self.boot.db.active_root_dir()?;
        let cp_dir = root.join("checkpoints");
        fs::create_dir_all(&cp_dir).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        let cp_path = cp_dir.join(format!("{job_id}-cp{cp}.json"));
        let bytes = serde_json::to_vec(data).map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
        let mut h = Sha256::new();
        h.update(&bytes);
        let digest = hex::encode(h.finalize());
        fs::write(&cp_path, &bytes).map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;

        let conn = self.boot.db.lock_writer()?;
        let now = WriteContext::now_ms();
        let _ = conn.execute(
            "INSERT OR REPLACE INTO import_checkpoints
             (job_id, cp_index, payload_path, payload_sha256, source_hash, policy_hash, schema_version, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'rule-v1', 1, ?6)",
            params![job_id, cp, cp_path.to_string_lossy().to_string(), digest, source_hash, now],
        );
        Ok(())
    }

    fn transition_job_state(
        &self,
        job_id: &str,
        state: &str,
        stage: &str,
        err_code: Option<&str>,
        err_msg: Option<&str>,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let (_, view, events) = self.boot.db.with_write(
            "",
            None,
            "import_transition",
            &json!({ "job_id": job_id, "state": state }),
            |ctx| {
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?2, job_version = job_version + 1,
                             error_code = ?3, error_message = ?4, updated_at = ?5
                         WHERE id = ?6",
                        params![state, stage, err_code, err_msg, now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("import.job_updated", json!({ "job_id": job_id, "state": state, "stage": stage }));
                read_task_job_view(&ctx.tx, job_id)
            },
        )?;
        Ok((view, events))
    }

    fn mark_job_terminal(
        &self,
        job_id: &str,
        state: &str,
        err_code: Option<&str>,
        err_msg: Option<&str>,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let (_, view, events) = self.boot.db.with_write(
            "",
            None,
            "import_terminal",
            &json!({ "job_id": job_id, "state": state }),
            |ctx| {
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?1, job_version = job_version + 1,
                             error_code = ?2, error_message = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![state, err_code, err_msg, now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("import.job_finished", json!({ "job_id": job_id, "state": state }));
                read_task_job_view(&ctx.tx, job_id)
            },
        )?;
        Ok((view, events))
    }

    fn commit_json_package_job(
        &self,
        job_id: &str,
        expected_gen: &str,
        folder_id: &str,
        pkg: &crate::infra::extractors::json_pkg::KnowledgePackageV1,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let (_, view, events) = self.boot.db.with_write(
            &format!("cp8-json-{job_id}"),
            Some(expected_gen),
            "import_json_package",
            &json!({ "job_id": job_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let mut published = Vec::new();
                for topic in &pkg.topics {
                    let unique_title = resolve_unique_topic_title(&ctx.tx, folder_id, &topic.title)?;
                    ctx.tx
                        .execute(
                            "INSERT INTO topics
                             (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                            params![
                                &topic.id,
                                folder_id,
                                &unique_title,
                                normalize_entity_name(&unique_title),
                                &topic.description,
                                topic.kind.as_str(),
                                now
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    for src in &topic.sources {
                        let has_blob: bool = src
                            .sha256
                            .as_deref()
                            .and_then(|sha| {
                                ctx.tx
                                    .query_row("SELECT 1 FROM source_blobs WHERE sha256 = ?1", [sha], |_| Ok(true))
                                    .optional()
                                    .ok()
                                    .flatten()
                            })
                            .unwrap_or(false);
                        ctx.tx
                            .execute(
                                "INSERT INTO document_versions
                                 (id, blob_sha256, filename, format, byte_length, is_missing, created_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                                params![
                                    &src.id,
                                    if has_blob { src.sha256.clone() } else { None },
                                    &src.filename,
                                    &src.format,
                                    src.byte_length as i64,
                                    if has_blob { 0 } else { 1 },
                                    now
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute(
                                "INSERT OR IGNORE INTO topic_documents (topic_id, source_version_id, linked_at)
                                 VALUES (?1, ?2, ?3)",
                                params![&topic.id, &src.id, now],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    }

                    for node in &topic.entities {
                        let tpl_id = node.payload.as_ref().map(|p| p.template_id());
                        let rev_id = Uuid::new_v4().to_string();
                        let payload_val = node
                            .payload
                            .as_ref()
                            .map(|p| serde_json::to_value(p).unwrap())
                            .unwrap_or_else(|| json!({ "title": node.title }));
                        let p_json = serde_json::to_string(&payload_val).unwrap();
                        let p_hash = canonical_json_sha256(&payload_val);

                        ctx.tx
                            .execute(
                                "INSERT INTO entities
                                 (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 'valid', 'imported', ?8, ?8)",
                                params![&node.id, &topic.id, &node.parent_id, &node.kind, tpl_id, node.sort_order, &rev_id, now],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute(
                                "INSERT INTO content_revisions
                                 (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                                 VALUES (?1, ?2, 'imported', 'semantic', ?3, ?4, ?5, ?5, ?6)",
                                params![&rev_id, &node.id, &node.title, &p_json, &p_hash, now],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    }
                    published.push(topic.id.clone());
                }

                ctx.tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = 'completed', stage = 'completed', job_version = job_version + 1,
                             published_topic_ids_json = ?1, updated_at = ?2
                         WHERE id = ?3",
                        params![serde_json::to_string(&published).unwrap(), now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event("knowledge.changed", json!({ "topic_ids": published, "subtype": "import_json" }));
                ctx.emit_event("import.job_finished", json!({ "job_id": job_id, "state": "completed", "topic_ids": published }));
                read_task_job_view(&ctx.tx, job_id)
            },
        )?;
        Ok((view, events))
    }
}

fn resolve_unique_topic_title(
    conn: &rusqlite::Connection,
    folder_id: &str,
    base_title: &str,
) -> Result<String, DomainError> {
    let trimmed = if base_title.trim().is_empty() {
        "Chủ đề mới"
    } else {
        base_title.trim()
    };
    for suffix in 0..100 {
        let cand = if suffix == 0 {
            trimmed.to_string()
        } else {
            format!("{} ({})", trimmed, suffix + 1)
        };
        let norm = normalize_entity_name(&cand);
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM topics WHERE folder_id = ?1 AND normalized_name = ?2 AND deleted_at IS NULL",
                params![folder_id, norm],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        if exists.is_none() {
            return Ok(cand);
        }
    }
    Ok(format!("{} ({})", trimmed, Uuid::new_v4().to_string()[..4].to_string()))
}

fn publish_synthesized_topic(
    ctx: &mut WriteContext<'_>,
    topic_id: &str,
    source_version_id: &str,
    synth: &SynthesizedTopic,
    now: i64,
) -> Result<Vec<Id>, DomainError> {
    let mut ku_rev_map: HashMap<Id, Id> = HashMap::new();

    for ch in &synth.chapters {
        let ch_rev = Uuid::new_v4().to_string();
        let ch_payload = json!({ "title": ch.title });
        let ch_hash = canonical_json_sha256(&ch_payload);
        ctx.tx
            .execute(
                "INSERT INTO entities
                 (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                 VALUES (?1, ?2, NULL, 'chapter', NULL, ?3, ?4, 'valid', 'source', ?5, ?5)",
                params![&ch.id, topic_id, ch.order, &ch_rev, now],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        ctx.tx
            .execute(
                "INSERT INTO content_revisions
                 (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                 VALUES (?1, ?2, 'source', 'semantic', ?3, ?4, ?5, ?5, ?6)",
                params![&ch_rev, &ch.id, &ch.title, serde_json::to_string(&ch_payload).unwrap(), &ch_hash, now],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

        for les in &ch.lessons {
            let les_rev = Uuid::new_v4().to_string();
            let les_payload = json!({ "title": les.title });
            let les_hash = canonical_json_sha256(&les_payload);
            ctx.tx
                .execute(
                    "INSERT INTO entities
                     (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                     VALUES (?1, ?2, ?3, 'lesson', NULL, ?4, ?5, 'valid', 'source', ?6, ?6)",
                    params![&les.id, topic_id, &ch.id, les.order, &les_rev, now],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
            ctx.tx
                .execute(
                    "INSERT INTO content_revisions
                     (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                     VALUES (?1, ?2, 'source', 'semantic', ?3, ?4, ?5, ?5, ?6)",
                    params![&les_rev, &les.id, &les.title, serde_json::to_string(&les_payload).unwrap(), &les_hash, now],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

            // Index lesson title in FTS5 (safe reading metadata)
            ctx.tx
                .execute(
                    "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                     VALUES (?1, ?2, 'lesson', ?3, ?4, ?5, '')",
                    params![&les.id, topic_id, &les.title, normalize_search_key(&les.title), &ch.title],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

            for ku in &les.kus {
                let ref_id = insert_source_ref(ctx, source_version_id, &ku.locator, Some(&ku.statement), now)?;
                let ku_rev = Uuid::new_v4().to_string();
                let ku_payload = json!({ "statement": ku.statement });
                let ku_hash = canonical_json_sha256(&ku_payload);
                ctx.tx
                    .execute(
                        "INSERT INTO entities
                         (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                         VALUES (?1, ?2, ?3, 'ku', NULL, 0, ?4, 'valid', 'source', ?5, ?5)",
                        params![&ku.id, topic_id, &les.id, &ku_rev, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO content_revisions
                         (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
                         VALUES (?1, ?2, 'source', 'semantic', '', ?3, ?4, ?4, ?5, ?6)",
                        params![
                            &ku_rev,
                            &ku.id,
                            serde_json::to_string(&ku_payload).unwrap(),
                            &ku_hash,
                            serde_json::to_string(&vec![ref_id]).unwrap(),
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ku_rev_map.insert(ku.id.clone(), ku_rev);
            }

            for sl in &les.slides {
                let ref_id = insert_source_ref(ctx, source_version_id, &sl.locator, None, now)?;
                let sl_rev = Uuid::new_v4().to_string();
                let p_json = serde_json::to_string(&sl.payload).unwrap();
                let s_hash = compute_semantic_hash(&sl.payload);
                ctx.tx
                    .execute(
                        "INSERT INTO entities
                         (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                         VALUES (?1, ?2, ?3, 'slide', ?4, ?5, ?6, 'valid', 'source', ?7, ?7)",
                        params![&sl.id, topic_id, &les.id, sl.payload.template_id(), sl.order, &sl_rev, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO content_revisions
                         (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
                         VALUES (?1, ?2, 'source', 'semantic', ?3, ?4, ?5, ?5, ?6, ?7)",
                        params![&sl_rev, &sl.id, &sl.title, &p_json, &s_hash, serde_json::to_string(&vec![ref_id]).unwrap(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                for ku_id in &sl.ku_ids {
                    if let Some(ku_rev) = ku_rev_map.get(ku_id) {
                        let _ = ctx.tx.execute(
                            "INSERT OR IGNORE INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                             VALUES (?1, ?2, ?3, 'ku')",
                            params![&sl_rev, ku_id, ku_rev],
                        );
                    }
                }
            }
        }

        // Chapter summary (separate entity, not counted as a lesson)
        let sum_rev = Uuid::new_v4().to_string();
        let sum_json = serde_json::to_string(&ch.summary_payload).unwrap();
        let sum_hash = compute_semantic_hash(&ch.summary_payload);
        ctx.tx
            .execute(
                "INSERT INTO entities
                 (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'summary', 'S-T08', 9999, ?4, 'valid', 'source', ?5, ?5)",
                params![&ch.summary_id, topic_id, &ch.id, &sum_rev, now],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        ctx.tx
            .execute(
                "INSERT INTO content_revisions
                 (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                 VALUES (?1, ?2, 'source', 'semantic', ?3, ?4, ?5, ?5, ?6)",
                params![&sum_rev, &ch.summary_id, format!("Tổng kết {}", ch.title), &sum_json, &sum_hash, now],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    }

    // Practice items: Flashcards, Q&A, Mini Games (FTS5 indexes ONLY safe metadata title — NEVER answers!)
    for (idx, item) in synth.flashcards.iter().enumerate() {
        insert_practice_item(ctx, topic_id, source_version_id, "flashcard", idx as i64, item, &ku_rev_map, now)?;
    }
    for (idx, item) in synth.questions.iter().enumerate() {
        insert_practice_item(ctx, topic_id, source_version_id, "question", idx as i64, item, &ku_rev_map, now)?;
    }
    for (idx, item) in synth.games.iter().enumerate() {
        insert_practice_item(ctx, topic_id, source_version_id, "game_content", idx as i64, item, &ku_rev_map, now)?;
    }

    // Coverage ledger
    for cov in &synth.coverage {
        let cid = Uuid::new_v4().to_string();
        let st = match cov.status {
            crate::domain::types::CoverageStatus::Represented => "represented",
            crate::domain::types::CoverageStatus::SourceReading => "source_reading",
            crate::domain::types::CoverageStatus::Duplicate => "duplicate",
            crate::domain::types::CoverageStatus::NonLearning => "non_learning",
            crate::domain::types::CoverageStatus::Unresolved => "unresolved",
            crate::domain::types::CoverageStatus::Pending => "pending",
        };
        ctx.tx
            .execute(
                "INSERT INTO coverage_ledger (id, topic_id, source_version_id, block_id, status, entity_ids_json, reason, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![&cid, topic_id, source_version_id, &cov.block_id, st, serde_json::to_string(&cov.entity_ids).unwrap(), &cov.reason, now],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    }

    // Issues
    let mut issue_ids = Vec::new();
    for iss in &synth.issues {
        let iid = Uuid::new_v4().to_string();
        ctx.tx
            .execute(
                "INSERT INTO review_issues (id, topic_id, kind, reason_code, title, detail, state, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'open', ?7, ?7)",
                params![&iid, topic_id, &iss.kind, &iss.reason_code, &iss.title, &iss.detail, now],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        issue_ids.push(iid);
    }

    Ok(issue_ids)
}

fn insert_practice_item(
    ctx: &mut WriteContext<'_>,
    topic_id: &str,
    source_version_id: &str,
    kind: &str,
    order: i64,
    item: &SynthesizedPracticeItem,
    ku_rev_map: &HashMap<Id, Id>,
    now: i64,
) -> Result<(), DomainError> {
    let ref_id = insert_source_ref(ctx, source_version_id, &item.locator, None, now)?;
    let rev_id = Uuid::new_v4().to_string();
    let p_json = serde_json::to_string(&item.payload).unwrap();
    let s_hash = compute_semantic_hash(&item.payload);
    let parent_id = item.lesson_id.as_deref().unwrap_or(&item.chapter_id);

    ctx.tx
        .execute(
            "INSERT INTO entities
             (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 'valid', 'source', ?8, ?8)",
            params![&item.id, topic_id, parent_id, kind, item.payload.template_id(), order, &rev_id, now],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    ctx.tx
        .execute(
            "INSERT INTO content_revisions
             (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
             VALUES (?1, ?2, 'source', 'semantic', ?3, ?4, ?5, ?5, ?6, ?7)",
            params![&rev_id, &item.id, &item.title, &p_json, &s_hash, serde_json::to_string(&vec![ref_id]).unwrap(), now],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

    for ku_id in &item.ku_ids {
        if let Some(ku_rev) = ku_rev_map.get(ku_id) {
            let _ = ctx.tx.execute(
                "INSERT OR IGNORE INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                 VALUES (?1, ?2, ?3, 'ku')",
                params![&rev_id, ku_id, ku_rev],
            );
        }
    }

    // Safe metadata only in FTS5 (title only, zero answer text!)
    ctx.tx
        .execute(
            "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
             VALUES (?1, ?2, 'practice', ?3, ?4, ?5, '')",
            params![&item.id, topic_id, &item.title, normalize_search_key(&item.title), item.payload.template_id()],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

    Ok(())
}

fn insert_source_ref(
    ctx: &mut WriteContext<'_>,
    source_version_id: &str,
    locator: &crate::domain::types::SourceLocator,
    quote: Option<&str>,
    now: i64,
) -> Result<Id, DomainError> {
    let id = Uuid::new_v4().to_string();
    let loc_json = serde_json::to_string(locator).unwrap();
    ctx.tx
        .execute(
            "INSERT INTO source_references (id, source_version_id, locator_json, quote, availability, created_at)
             VALUES (?1, ?2, ?3, ?4, 'available', ?5)",
            params![&id, source_version_id, &loc_json, quote, now],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    Ok(id)
}

fn read_task_job_view(conn: &rusqlite::Connection, job_id: &str) -> Result<TaskJobView, DomainError> {
    conn.query_row(
        "SELECT id, batch_id, source_display_name, source_format, stage, state, job_version, attempt,
                completed_units, total_units, unit_kind, published_topic_ids_json, issue_ids_json,
                error_code, error_message
         FROM import_jobs WHERE id = ?1",
        [job_id],
        |r| {
            let pub_str: String = r.get(11)?;
            let iss_str: String = r.get(12)?;
            let state: String = r.get(5)?;
            let err_msg: Option<String> = r.get(14)?;
            let dup_topic = if state == "waiting_duplicate" {
                err_msg.clone()
            } else {
                None
            };
            Ok(TaskJobView {
                id: r.get(0)?,
                batch_id: r.get(1)?,
                filename: r.get(2)?,
                format: r.get(3)?,
                stage: r.get(4)?,
                state,
                job_version: r.get(6)?,
                attempt: r.get(7)?,
                completed_units: r.get(8)?,
                total_units: r.get(9)?,
                unit_kind: r.get(10)?,
                published_topic_ids: serde_json::from_str(&pub_str).unwrap_or_default(),
                issue_ids: serde_json::from_str(&iss_str).unwrap_or_default(),
                error_code: r.get(13)?,
                error_message: err_msg,
                duplicate_existing_topic: dup_topic,
            })
        },
    )
    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn end_to_end_markdown_import_duplicate_and_reprocess_proposals() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());

        let md_path = dir.path().join("AI_Prompt.md");
        fs::write(
            &md_path,
            "# Chương 1\n## Khái niệm\nPrompt là chỉ dẫn đầu vào cho AI.\n\nContext là thông tin ngữ cảnh hỗ trợ mô hình.\n",
        )
        .unwrap();

        let handles = svc.register_native_paths(&[md_path.clone()]);
        assert_eq!(handles.len(), 1);
        assert!(handles[0].error.is_none());

        let gen = boot.db.current_meta().unwrap().generation_id;
        let (started, _) = svc
            .start_import(
                "req-imp-1",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: vec![handles[0].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        assert_eq!(started.job_ids.len(), 1);

        let (done, _) = svc.process_job(&started.job_ids[0]).unwrap();
        assert_eq!(done.state, "completed");
        assert_eq!(done.published_topic_ids.len(), 1);

        // Re-importing same hash triggers POP-03 waiting_duplicate (IV3-06)
        let (started2, _) = svc
            .start_import(
                "req-imp-2",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: vec![handles[0].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let (dup_job, _) = svc.process_job(&started2.job_ids[0]).unwrap();
        assert_eq!(dup_job.state, "waiting_duplicate");

        // Resolve as independent copy -> creates second distinct topic sharing blob
        let (indep, _) = svc
            .resolve_duplicate("req-dup-1", Some(&gen), &dup_job.id, "independent", false)
            .unwrap();
        assert_eq!(indep.state, "completed");
        assert_ne!(indep.published_topic_ids[0], done.published_topic_ids[0]);

        // Reprocess creates safe proposals without overwriting (IV3-13)
        let (props, _) = svc
            .reprocess_document("req-reproc-1", Some(&gen), &done.published_topic_ids[0], None)
            .unwrap();
        assert!(!props.is_empty());
    }

    #[test]
    fn group_import_merges_multiple_files_into_single_topic() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());

        let f1 = dir.path().join("Part1.md");
        let f2 = dir.path().join("Part2.md");
        fs::write(&f1, "# Chương 1\n## Bài A\nKhái niệm A rất quan trọng.\n").unwrap();
        fs::write(&f2, "# Chương 2\n## Bài B\nKhái niệm B bổ sung phần A.\n").unwrap();

        let handles = svc.register_native_paths(&[f1, f2]);
        assert_eq!(handles.len(), 2);

        let gen = boot.db.current_meta().unwrap().generation_id;
        let (started, _) = svc
            .start_import(
                "req-grp-1",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: handles.iter().map(|h| h.handle_id.clone()).collect(),
                    target_mode: "group".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: Some("Bộ Tài Liệu Gộp".into()),
                },
            )
            .unwrap();
        assert_eq!(started.job_ids.len(), 2);

        let (j1, _) = svc.process_job(&started.job_ids[0]).unwrap();
        let (j2, _) = svc.process_job(&started.job_ids[1]).unwrap();
        assert_eq!(j1.state, "completed");
        assert_eq!(j2.state, "completed");
        assert_eq!(j1.published_topic_ids.len(), 1);
        assert_eq!(j1.published_topic_ids, j2.published_topic_ids);
    }
}
