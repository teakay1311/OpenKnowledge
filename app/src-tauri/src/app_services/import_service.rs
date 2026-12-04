use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::knowledge_engine::{synthesize_rule_first, SynthesizedPracticeItem, SynthesizedTopic};
use crate::domain::types::{
    canonical_json_sha256, normalize_entity_name, normalize_search_key, DomainError, EventEnvelope,
    read_pdf_locator_exact, Id, SourceLocator, TemplatePayload, SYSTEM_UNCLASSIFIED_FOLDER_ID,
};
use crate::domain::validator::compute_semantic_hash;
use crate::infra::ai::manifest::find_model_manifest;
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime};
use crate::infra::db::{cloze_index_title, WriteContext};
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
    handle_order: Mutex<std::collections::VecDeque<Id>>,
    cancelled_jobs: Mutex<std::collections::HashSet<Id>>,
    active_cancel_flags: Mutex<HashMap<Id, Arc<std::sync::atomic::AtomicI32>>>,
    /// Ephemeral RAM-only PDF passwords keyed by job_id; cleared immediately after 1 attempt (Spec B §7.1)
    ephemeral_passwords: Mutex<HashMap<Id, String>>,
    worker_lock: Mutex<()>,
    active_job: Mutex<Option<(Id, Id)>>,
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
            handle_order: Mutex::new(std::collections::VecDeque::new()),
            cancelled_jobs: Mutex::new(std::collections::HashSet::new()),
            active_cancel_flags: Mutex::new(HashMap::new()),
            ephemeral_passwords: Mutex::new(HashMap::new()),
            worker_lock: Mutex::new(()),
            active_job: Mutex::new(None),
        }
    }

    /// Register OS-picked / dropped external file paths into opaque handle IDs (Spec B §7.1).
    pub fn register_native_paths(&self, paths: &[PathBuf]) -> Vec<StagedFileHandle> {
        let mut results = Vec::new();
        let Ok(mut map) = self.handles.lock() else {
            return results;
        };
        let Ok(mut order) = self.handle_order.lock() else {
            return results;
        };
        let mut batch_ids: std::collections::HashSet<Id> = std::collections::HashSet::new();
        for p in paths {
            // Re-probe existing path so fixed/updated files never stay stuck with stale error metadata (M-16)
            let existing_id = map
                .iter()
                .find(|(_, h)| &h.path == p)
                .map(|(id, _)| id.clone());
            let display_name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Tài liệu")
                .to_string();
            let handle_id = existing_id.unwrap_or_else(|| Uuid::new_v4().to_string());

            let (format_str, byte_len, mut error) = if self
                .boot
                .ensure_outside_app_dirs(p, "Không thể nhập tệp nội bộ nằm trong thư mục dữ liệu ứng dụng.")
                .is_err()
            {
                (
                    "unknown".to_string(),
                    0,
                    Some("IMPORT_PATH_FORBIDDEN".into()),
                )
            } else {
                match fs::symlink_metadata(p) {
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
                    Err(_) => ("unknown".to_string(), 0, Some("Không tìm thấy hoặc không đọc được tệp nguồn.".into())),
                }
            };

            let mut over_capacity = false;
            if map.len() >= 256 && !map.contains_key(&handle_id) {
                let mut evicted = false;
                let len = order.len();
                for _ in 0..len {
                    if let Some(front) = order.pop_front() {
                        if !batch_ids.contains(&front) && map.contains_key(&front) {
                            map.remove(&front);
                            evicted = true;
                            break;
                        } else if map.contains_key(&front) {
                            order.push_back(front);
                        }
                    }
                }
                if !evicted {
                    over_capacity = true;
                    if error.is_none() {
                        error = Some("Vượt quá giới hạn 256 tệp cho mỗi lượt nhập.".into());
                    }
                }
            }
            let handle = StagedFileHandle {
                handle_id: handle_id.clone(),
                display_name,
                path: p.clone(),
                format: format_str,
                byte_length: byte_len,
                error,
            };
            if !over_capacity {
                if !map.contains_key(&handle_id) {
                    order.push_back(handle_id.clone());
                }
                batch_ids.insert(handle_id.clone());
                map.insert(handle_id, handle.clone());
            }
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
        if let Ok(mut order) = self.handle_order.lock() {
            let rm: std::collections::HashSet<&Id> = handle_ids.iter().collect();
            order.retain(|id| !rm.contains(id));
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
            let map = self
                .handles
                .lock()
                .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "handle lock poisoned", true))?;
            for hid in &payload.handle_ids {
                match map.get(hid) {
                    Some(h) if h.error.is_none() => valid_handles.push(h.clone()),
                    Some(h) => rejected_rows.push((
                        hid.clone(),
                        h.error.clone().unwrap_or_else(|| "Định dạng không được hỗ trợ.".into()),
                    )),
                    None => rejected_rows.push((hid.clone(), "Không tìm thấy tệp nguồn.".into())),
                }
            }
        }

        if valid_handles.is_empty() {
            return Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                "Không có tệp hợp lệ để nhập.",
                false,
            ));
        }

        let target_mode = match payload.target_mode.as_str() {
            "existing" | "group" => payload.target_mode.clone(),
            _ => "separate".to_string(),
        };
        if target_mode != "separate" && valid_handles.iter().any(|h| h.format == "json") {
            return Err(DomainError::invalid_input(
                "target_mode",
                "Gói JSON chỉ hỗ trợ tạo chủ đề mới theo cấu trúc gói trong thư mục đã chọn.",
            ));
        }

        // Stage files outside DB write lock (Spec A §4). Isolate per-file staging errors into rejected_rows (DeepAI Lỗi 4).
        let mut staged_items = Vec::new();
        {
            let blobs = self
                .boot
                .blobs
                .read()
                .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?;
            for h in &valid_handles {
                match blobs.stage_external_file(&h.path) {
                    Ok(staged) => staged_items.push((h.clone(), staged)),
                    Err(e) => {
                        let vi_msg = match e.code.as_str() {
                            "SOURCE_NOT_FOUND" => format!("Không tìm thấy tệp nguồn: {}", h.display_name),
                            "PERMISSION_DENIED" => format!("Không có quyền đọc tệp: {}", h.display_name),
                            "SOURCE_CHANGED_DURING_COPY" => {
                                format!("Tệp {} bị thay đổi khi đang chuẩn bị nhập.", h.display_name)
                            }
                            _ => format!("Không thể chuẩn bị tệp {}: {}", h.display_name, e.message_key),
                        };
                        rejected_rows.push((h.handle_id.clone(), vi_msg));
                    }
                }
            }
        }

        if staged_items.is_empty() {
            return Err(DomainError::new(
                "SOURCE_NOT_FOUND",
                "Không có tệp hợp lệ nào có thể đọc để nhập.",
                false,
            ));
        }

        let staged_shas: Vec<String> = staged_items.iter().map(|(_, s)| s.sha256.clone()).collect();
        let write_result = self.boot.db.with_write(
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
                let db_target_folder = if target_mode == "existing" { None } else { Some(folder_id.as_str()) };
                let db_target_topic = if target_mode == "existing" { payload.target_topic_id.as_deref() } else { None };
                ctx.tx
                    .execute(
                        "INSERT INTO import_batches
                         (id, request_id, target_mode, target_folder_id, target_topic_id, group_title, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            &batch_id,
                            request_id,
                            &target_mode,
                            db_target_folder,
                            db_target_topic,
                            &payload.group_title,
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let mut job_ids = Vec::new();
                for (h, staged) in &staged_items {
                    ctx.tx
                        .execute(
                            "INSERT INTO source_blobs (sha256, relative_path, byte_length, state, created_at)
                             VALUES (?1, ?2, ?3, 'ready', ?4)
                             ON CONFLICT(sha256) DO UPDATE SET state = 'ready'",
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
        );

        let (_, res, events) = match write_result {
            Ok((meta, res, events)) => {
                // On idempotent replay (`events.is_empty()`), release duplicate pins taken by this call
                if events.is_empty() {
                    if let Ok(blobs) = self.boot.blobs.read() {
                        for sha in &staged_shas {
                            blobs.release(sha);
                        }
                    }
                }
                (meta, res, events)
            }
            Err(err) => {
                // Canonical lock order: writer_lock (via with_read) -> blobs.read() (R2-HIGH-01)
                let handled = self
                    .boot
                    .db
                    .with_read(None, |conn, _| {
                        if let Ok(blobs) = self.boot.blobs.read() {
                            for sha in &staged_shas {
                                blobs.release(sha);
                                let tracked = conn
                                    .query_row(
                                        "SELECT EXISTS(SELECT 1 FROM source_blobs WHERE sha256 = ?1)",
                                        [sha],
                                        |r| r.get::<_, i64>(0),
                                    )
                                    .unwrap_or(1)
                                    == 1;
                                if !tracked {
                                    let _ = blobs.gc_unpinned_orphan(sha);
                                }
                            }
                        }
                        Ok(())
                    })
                    .is_ok();
                if !handled {
                    if let Ok(blobs) = self.boot.blobs.read() {
                        for sha in &staged_shas {
                            blobs.release(sha);
                        }
                    }
                }
                return Err(err);
            }
        };

        Ok((res, events))
    }

    /// Run the single heavy worker synchronously for one queued job (called by background worker thread or tests).
    pub fn process_job(&self, job_id: &str) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let _guard = self
            .worker_lock
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "import worker lock poisoned", true))?;
        let started_gen = self.boot.db.with_read(None, |_, _| Ok(())).map(|(m, _)| m.generation_id).ok();
        *self.active_job.lock().map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "active job lock poisoned", true))? =
            started_gen.as_ref().map(|generation| (job_id.to_string(), generation.clone()));
        let result = (|| {
        match self.process_job_inner(job_id, started_gen.as_deref()) {
            Ok(res) => Ok(res),
            Err(err) => {
                if matches!(err.code.as_str(), "ACTIVE_JOB_CONFLICT" | "DATABASE_GENERATION_CHANGED") {
                    return Err(err);
                }
                if err.code == "JOB_CANCELLED" {
                    if let Ok(term) = self.mark_job_terminal_with_gen(
                        job_id,
                        started_gen.as_deref(),
                        "cancelled",
                        None,
                        Some("Đã hủy bởi người dùng"),
                    ) {
                        return Ok(term);
                    }
                }
                if let Ok(term) = self.mark_job_terminal_with_gen(
                    job_id,
                    started_gen.as_deref(),
                    "failed",
                    Some(&err.code),
                    Some(&err.message_key),
                ) {
                    return Ok(term);
                }
                self.release_job_blob_with_gen(job_id, started_gen.as_deref());
                Err(err)
            }
        }

        })();
        if let Ok(mut active) = self.active_job.lock() { *active = None; }
        if self.boot.db.with_read(started_gen.as_deref(), |conn, _| {
            Ok(matches!(read_task_job_view(conn, job_id)?.state.as_str(), "completed" | "partial" | "cancelled" | "skipped"))
        }).is_ok_and(|(_, terminal)| terminal) {
            self.cleanup_job_checkpoints_with_gen(job_id, started_gen.as_deref());
            let _ = self.boot.db.gc_pending_source_blobs(&self.boot.blobs);
        }
        result
    }

    fn process_job_inner(
        &self,
        job_id: &str,
        expected_gen: Option<&str>,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        // Consume ephemeral RAM-only PDF password immediately on entry so early returns/cancels never leak it (M-15)
        let ephem_pw = self
            .ephemeral_passwords
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "password lock poisoned", true))?
            .remove(job_id);

        self.boot.require_ready_for_mutation()?;

        // Check cancellation before start
        if self.is_cancelled(job_id) {
            return self.mark_job_terminal_with_gen(job_id, expected_gen, "cancelled", None, None);
        }

        // Load job + batch metadata
        let (meta, job_info) = self.boot.db.with_read(expected_gen, |conn, _| {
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

        // Only queued or preparing jobs may enter processing; never bypass waiting_duplicate/waiting_password/terminal states (H-18)
        if !matches!(cur_state.as_str(), "queued" | "preparing") {
            let (_, view) = self.boot.db.with_read(None, |conn, _| read_task_job_view(conn, job_id))?;
            return Ok((view, Vec::new()));
        }

        let gen_ref = Some(meta.generation_id.as_str());

        let Some(blob_sha) = blob_sha_opt else {
            return self.mark_job_terminal_with_gen(job_id, gen_ref, "failed", Some("SOURCE_NOT_FOUND"), Some("Thiếu bản lưu tạm của tệp."));
        };

        // Check duplicate SHA-256 against already-linked active topics (POP-03, Spec B §1 & IV3-06)
        if cur_state == "queued" {
            let existing_dup: Option<String> = self
                .boot
                .db
                .with_read(gen_ref, |conn, _| {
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
                        return self.mark_job_terminal_with_gen(job_id, gen_ref, "skipped", None, Some(&format!("Đã bỏ qua trùng lặp với {existing_title}")));
                    }
                    Some("independent") => {
                        // Proceed creating independent document version sharing immutable blob
                    }
                    _ => {
                        return self.transition_job_state_with_gen(
                            job_id,
                            gen_ref,
                            "waiting_duplicate",
                            "preparing",
                            Some("DUPLICATE_SOURCE"),
                            Some(&existing_title),
                        );
                    }
                }
            }
        }

        let (_, pinned) = self.boot.db.with_read(gen_ref, |conn, _| {
            if matches!(read_task_job_view(conn, job_id)?.state.as_str(), "cancelled" | "skipped") {
                return Err(DomainError::new("JOB_CANCELLED", "Import was cancelled.", false));
            }
            self.boot.blobs.read()
                .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?
                .pin_source(&blob_sha)?
                .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Source blob missing on disk."))
        })?;
        let blob_path = pinned.path().to_path_buf();
        #[cfg(test)] tests::import_read_checkpoint();

        // Transition to extracting (propagates JOB_CANCELLED)
        self.transition_job_state_with_gen(job_id, gen_ref, "extracting", "extracting", None, None)?;

        let format = match fmt_str.as_str() {
            "pdf" => DocumentFormat::Pdf,
            "docx" => DocumentFormat::Docx,
            "markdown" => DocumentFormat::Markdown,
            "text" => DocumentFormat::Text,
            "json" => DocumentFormat::Json,
            _ => {
                return self.mark_job_terminal_with_gen(job_id, gen_ref, "failed", Some("UNSUPPORTED_FORMAT"), Some("Định dạng không được hỗ trợ."));
            }
        };

        // JSON KnowledgePackageV1 direct strict import path (Spec H §1)
        if format == DocumentFormat::Json {
            let pkg = match parse_knowledge_package_file(&blob_path).and_then(|package| {
                validate_package_dependency_targets(&package)?;
                Ok(remap_package_ids(&package))
            }) {
                Ok(p) => p,
                Err(e) => return self.mark_job_terminal_with_gen(job_id, gen_ref, "failed", Some(&e.code), Some(&e.message_key)),
            };
            return self.commit_json_package_job(
                job_id,
                &meta.generation_id,
                &target_folder.unwrap_or_else(|| SYSTEM_UNCLASSIFIED_FOLDER_ID.to_string()),
                &pkg,
            );
        }

        let cp3_cached = self.try_load_valid_cp3_checkpoint(job_id, gen_ref, &blob_sha);
        let extracted = if let Some(doc) = cp3_cached {
            doc
        } else {
            let cancel_flag = Arc::new(std::sync::atomic::AtomicI32::new(if self.is_cancelled(job_id) { 1 } else { 0 }));
            if let Ok(mut map) = self.active_cancel_flags.lock() {
                map.insert(job_id.to_string(), cancel_flag.clone());
            }
            let extract_res = crate::infra::extractors::extract_file_cancellable(
                &blob_path,
                &display_name,
                format,
                ephem_pw.as_deref(),
                Some(&cancel_flag),
            );
            if let Ok(mut map) = self.active_cancel_flags.lock() {
                map.remove(job_id);
            }
            match extract_res {
                Ok(doc) => doc,
                Err(e) if e.code == "CANCELLED" => {
                    return self.mark_job_terminal_with_gen(job_id, gen_ref, "cancelled", None, None);
                }
                Err(e) if e.code == "PDF_PASSWORD_REQUIRED" || e.code == "PDF_PASSWORD_INVALID" => {
                    return self.transition_job_state_with_gen(
                        job_id,
                        gen_ref,
                        "waiting_password",
                        "extracting",
                        Some(&e.code),
                        Some(&e.message_key),
                    );
                }
                Err(e) => {
                    return self.mark_job_terminal_with_gen(job_id, gen_ref, "failed", Some(&e.code), Some(&e.message_key));
                }
            }
        };

        if self.is_cancelled(job_id) {
            return self.mark_job_terminal_with_gen(job_id, gen_ref, "cancelled", None, None);
        }

        // Save CP3 checkpoint (normalized blocks JSON)
        if let Err(e) = self.write_checkpoint_file(job_id, gen_ref, 3, &blob_sha, &extracted) {
            if matches!(e.code.as_str(), "ACTIVE_JOB_CONFLICT" | "DATABASE_GENERATION_CHANGED") {
                return Err(e);
            }
        }
        self.transition_job_state_with_gen(job_id, gen_ref, "analyzing", "analyzing", None, None)?;

        // Rule-first synthesis (CP4-CP6) + optional local AI summary enrichment when user enabled AI & installed model
        let mut synthesized = synthesize_rule_first(&extracted);
        if let Some(ref ai_rt) = self.ai_runtime {
          let epoch=ai_rt.intent_epoch();
          if let Ok(_model_guard)=self.boot.try_acquire_model_guard() {
            // Honor pending shutdown intents strictly; never flip PendingOff* back to On (H-14)
            let pending_off = matches!(
                ai_rt.intent(),
                AiIntent::PendingOffFinish | AiIntent::PendingOffCancel
            );
            if !pending_off {
                if let Some((entry, ctx_size)) = self.boot.db.with_read(gen_ref, |conn, _| {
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
                    let valid: bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM model_installations
                     WHERE model_id=?1 AND manifest_revision=?2 AND integrity_state='valid' AND installation_state='present'
                       AND expected_sha256=?3 AND expected_bytes=?4)",params![entry.id,entry.revision,entry.sha256,entry.expected_bytes as i64],|r|r.get(0))
                     .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
                    if !valid {return Ok(None);}
                    Ok(Some((entry,entry.context_size)))
                })?.1 {
                  if let Ok(model_path)=crate::infra::ai::downloader::verify_installed_model(&self.boot.data_dir,entry) {
                    self.boot.db.with_read(gen_ref,|_,_|Ok(()))?;
                    if ai_rt.activate_if_unchanged(epoch) {
                    let excerpt: String = extracted
                        .blocks
                        .iter()
                        .take(6)
                        .map(|b| b.normalized_text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let safe_excerpt = serde_json::to_string(&excerpt.chars().take(1200).collect::<String>())
                        .unwrap_or_else(|_| "\"\"".into());
                    let prompt = format!(
                        "Summarize SOURCE_DATA in Vietnamese within 25 words as JSON {{\"description\": \"...\"}}.\nSOURCE_DATA: {safe_excerpt}"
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
        }
          }
          }
          }
        if let Err(e) = self.write_checkpoint_file(job_id, gen_ref, 6, &blob_sha, &synthesized) {
            if matches!(e.code.as_str(), "ACTIVE_JOB_CONFLICT" | "DATABASE_GENERATION_CHANGED") {
                return Err(e);
            }
        }

        if self.is_cancelled(job_id) {
            return self.mark_job_terminal_with_gen(job_id, gen_ref, "cancelled", None, None);
        }

        self.transition_job_state_with_gen(job_id, gen_ref, "committing", "committing", None, None)?;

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
                    let tid = target_topic
                        .clone()
                        .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "missing target topic"))?;
                    let alive: bool = ctx
                        .tx
                        .query_row("SELECT EXISTS(SELECT 1 FROM topics WHERE id = ?1 AND deleted_at IS NULL)", [&tid], |r| r.get::<_, i64>(0))
                        .unwrap_or(0)
                        == 1;
                    if !alive {
                        return Err(DomainError::not_found("TOPIC_NOT_FOUND", "Chủ đề đích đã bị xóa."));
                    }

                    tid
                } else if target_mode == "group" {
                    let folder_alive: bool = ctx
                        .tx
                        .query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE id = ?1 AND deleted_at IS NULL)", [&folder_id], |r| r.get::<_, i64>(0))
                        .unwrap_or(0)
                        == 1;
                    let resolved_folder = if folder_alive { folder_id.as_str() } else { SYSTEM_UNCLASSIFIED_FOLDER_ID };
                    // Check if an earlier job in the same batch already created the grouped topic
                    let batch_topic_opt: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT b.target_topic_id FROM import_batches b JOIN topics t ON t.id = b.target_topic_id AND t.deleted_at IS NULL WHERE b.id = ?1",
                            [&batch_id],
                            |r| r.get(0),
                        )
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
                        let unique_title = resolve_unique_topic_title(&ctx.tx, resolved_folder, desired)?;
                        ctx.tx
                            .execute(
                                "INSERT INTO topics
                                 (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                                params![
                                    &tid,
                                    resolved_folder,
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
                    let folder_alive: bool = ctx
                        .tx
                        .query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE id = ?1 AND deleted_at IS NULL)", [&folder_id], |r| r.get::<_, i64>(0))
                        .unwrap_or(0)
                        == 1;
                    let resolved_folder = if folder_alive { folder_id.as_str() } else { SYSTEM_UNCLASSIFIED_FOLDER_ID };
                    let tid = Uuid::new_v4().to_string();
                    let unique_title = resolve_unique_topic_title(&ctx.tx, resolved_folder, &synthesized.title)?;
                    ctx.tx
                        .execute(
                            "INSERT INTO topics
                             (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                            params![
                                &tid,
                                resolved_folder,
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
                if target_mode == "existing" {
                    if let Some(first) = synthesized.chapters.first() {
                        let changed = ctx.tx.execute("UPDATE topics SET kind='structured',updated_at=?1 WHERE id=?2 AND kind='standalone_practice'",params![now,&topic_id])
                            .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                        if changed > 0 {
                            ctx.tx.execute("UPDATE entities SET parent_id=?1,updated_at=?2 WHERE topic_id=?3 AND parent_id IS NULL AND kind IN ('flashcard','question','game_content') AND deleted_at IS NULL",params![&first.id,now,&topic_id])
                                .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                        }
                    }
                }
                let final_state = if !issue_ids.is_empty() || !has_lessons {
                    "partial"
                } else {
                    "completed"
                };

                let pub_topics = vec![topic_id.clone()];
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?1, job_version = job_version + 1,
                             completed_units = ?2, total_units = ?2,
                             published_topic_ids_json = ?3, issue_ids_json = ?4, updated_at = ?5
                         WHERE id = ?6
                           AND state NOT IN ('cancelled', 'completed', 'partial', 'failed', 'skipped', 'interrupted')",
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
                if updated == 0 {
                    return Err(DomainError::new("JOB_CANCELLED", "Tác vụ đã bị hủy.", false));
                }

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

        self.release_job_blob_with_gen(job_id, gen_ref);
        self.cleanup_job_checkpoints_with_gen(job_id, gen_ref);
        Ok((view, events))
    }

    /// Prepare POP-03 duplicate decision (`skip` | `independent`, optional `apply_remaining`) without running heavy worker inline.
    pub fn resolve_duplicate_prepare(
        &self,
        request_id: &str,
        generation: Option<&str>,
        job_id: &str,
        decision: &str,
        apply_remaining: bool,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>, Vec<String>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if decision != "skip" && decision != "independent" {
            return Err(DomainError::invalid_input("decision", "must be skip or independent"));
        }

        let (_, (batch_id, next_state, siblings), events) = self.boot.db.with_write(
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
                if decision == "skip" {
                    ctx.tx
                        .execute(
                            "UPDATE import_jobs SET state = 'skipped', stage = 'skipped', job_version = job_version + 1,
                                 error_code = NULL, error_message = 'Đã bỏ qua tài liệu trùng lặp.', updated_at = ?1
                             WHERE id = ?2",
                            params![now, job_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                } else {
                    ctx.tx
                        .execute(
                            "UPDATE import_jobs SET state = ?1, stage = ?1, job_version = job_version + 1,
                                 error_code = NULL, error_message = NULL, updated_at = ?2 WHERE id = ?3",
                            params![next, now, job_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                let mut siblings: Vec<String> = Vec::new();
                if apply_remaining {
                    let mut st = ctx
                        .tx
                        .prepare(
                            "SELECT id FROM import_jobs
                             WHERE batch_id = ?1 AND id != ?2 AND state = 'waiting_duplicate'
                             ORDER BY created_at ASC, id ASC",
                        )
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    siblings = st
                        .query_map(params![&bid, job_id], |r| r.get(0))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .filter_map(Result::ok)
                        .collect();
                    drop(st);
                    let sibling_next = if decision == "skip" { "skipped" } else { "queued" };
                    for sid in &siblings {
                        if decision == "skip" {
                            ctx.tx
                                .execute(
                                    "UPDATE import_jobs SET state = 'skipped', stage = 'skipped', job_version = job_version + 1,
                                         error_code = NULL, error_message = 'Đã bỏ qua tài liệu trùng lặp.', updated_at = ?1
                                     WHERE id = ?2",
                                    params![now, sid],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            ctx.emit_event(
                                "import.job_finished",
                                json!({ "job_id": sid, "batch_id": bid, "state": "skipped" }),
                            );
                        } else {
                            ctx.tx
                                .execute(
                                    "UPDATE import_jobs SET state = ?1, stage = ?1, job_version = job_version + 1,
                                         error_code = NULL, error_message = NULL, updated_at = ?2 WHERE id = ?3",
                                    params![sibling_next, now, sid],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            ctx.emit_event(
                                "import.job_updated",
                                json!({ "job_id": sid, "batch_id": bid, "state": sibling_next }),
                            );
                        }
                    }
                }
                ctx.emit_event(
                    if decision == "skip" { "import.job_finished" } else { "import.job_updated" },
                    json!({ "job_id": job_id, "batch_id": bid, "state": next }),
                );
                Ok((bid, next.to_string(), siblings))
            },
        )?;
        let _ = batch_id;

        let mut to_run = Vec::new();
        if !events.is_empty() {
            if decision == "skip" {
                self.release_job_blob(job_id);
                self.cleanup_job_checkpoints(job_id);
                for sid in &siblings {
                    self.release_job_blob(sid);
                    self.cleanup_job_checkpoints(sid);
                }
            }
            if next_state == "preparing" {
                to_run.push(job_id.to_string());
                to_run.extend(siblings);
            }
        }
        let (_, view) = self.boot.db.with_read(None, |c, _| read_task_job_view(c, job_id))?;
        Ok((view, events, to_run))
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
        let (mut view, mut events, to_run) =
            self.resolve_duplicate_prepare(request_id, generation, job_id, decision, apply_remaining)?;
        for (idx, jid) in to_run.iter().enumerate() {
            if idx == 0 {
                let (v, ev2) = self.process_job(jid)?;
                view = v;
                events.extend(ev2);
            } else if let Ok((_, ev3)) = self.process_job(jid) {
                events.extend(ev3);
            }
        }
        Ok((view, events))
    }

    /// Prepare ephemeral RAM-only PDF password for POP-04 without blocking caller.
    pub fn submit_pdf_password_prepare(
        &self,
        job_id: &str,
        password: Option<&str>,
        skip: bool,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>, bool), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if !skip {
            let Some(pw) = password else {
                return Err(DomainError::invalid_input("password", "password required"));
            };
            if pw.is_empty() {
                return Err(DomainError::invalid_input("password", "password cannot be empty"));
            }
        }
        let mut inserted_password = false;
        let write_res = self.boot.db.with_write(
            "",
            None,
            "submit_pdf_password",
            &json!({ "job_id": job_id, "skip": skip }),
            |ctx| {
                let now = WriteContext::now_ms();
                let (next_state, err_msg) = if skip {
                    ("skipped", Some("Người dùng bỏ qua tài liệu PDF có mật khẩu."))
                } else {
                    ("preparing", None)
                };
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?1, job_version = job_version + 1,
                             error_code = NULL, error_message = ?2, updated_at = ?3
                         WHERE id = ?4 AND state = 'waiting_password'",
                        params![next_state, err_msg, now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::new(
                        "INVALID_STATE",
                        "Tác vụ này hiện không chờ nhập mật khẩu PDF.",
                        false,
                    ));
                }
                if !skip {
                    // Store in RAM under writer_lock before commit so no concurrent cancel/worker race can occur (R2-MEDIUM-05)
                    self.ephemeral_passwords
                        .lock()
                        .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "password lock poisoned", true))?
                        .insert(job_id.to_string(), password.unwrap_or_default().to_string());
                    inserted_password = true;
                }
                ctx.emit_event(
                    if skip { "import.job_finished" } else { "import.job_updated" },
                    json!({ "job_id": job_id, "state": next_state, "stage": next_state }),
                );
                read_task_job_view(&ctx.tx, job_id)
            },
        );
        let (_, view, events) = match write_res {
            Ok(ok) => ok,
            Err(err) => {
                if inserted_password {
                    if let Ok(mut map) = self.ephemeral_passwords.lock() {
                        map.remove(job_id);
                    }
                }
                return Err(err);
            }
        };
        if skip {
            if let Ok(mut map) = self.ephemeral_passwords.lock() {
                map.remove(job_id);
            }
            self.release_job_blob(job_id);
            self.cleanup_job_checkpoints(job_id);
            return Ok((view, events, false));
        }
        Ok((view, events, true))
    }

    /// Submit ephemeral RAM-only PDF password for POP-04 (never written to DB/logs/receipts!)
    pub fn submit_pdf_password(
        &self,
        job_id: &str,
        password: Option<&str>,
        skip: bool,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let (view, mut events, should_run) = self.submit_pdf_password_prepare(job_id, password, skip)?;
        if should_run {
            let (done_view, ev2) = self.process_job(job_id)?;
            events.extend(ev2);
            return Ok((done_view, events));
        }
        Ok((view, events))
    }

    pub fn cancel_job(&self, job_id: &str) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let mut cancelled = self.cancelled_jobs.lock().map_err(|_|DomainError::new("INTERNAL_LOCK_ERROR","cancel lock poisoned",true))?;
        let (meta,view)=self.boot.db.with_read(None,|conn,_|read_task_job_view(conn,job_id))?;
        if matches!(view.state.as_str(),"completed"|"partial"|"failed"|"cancelled"|"skipped") { return Ok((view,Vec::new())); }
        cancelled.insert(format!("{}:{job_id}",meta.generation_id));
        if let Ok(mut map) = self.ephemeral_passwords.lock() {
            map.remove(job_id);
        }
        if let Ok(map) = self.active_cancel_flags.lock() {
            if let Some(flag) = map.get(job_id) {
                flag.store(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        self.mark_job_terminal_with_gen(job_id,Some(&meta.generation_id), "cancelled", None, Some("Đã hủy bởi người dùng"))
    }

    pub fn get_task_snapshot(&self, generation: Option<&str>) -> Result<Vec<TaskJobView>, DomainError> {
        Ok(self.get_task_snapshot_versioned(generation)?.1)
    }

    pub fn get_task_snapshot_versioned(&self, generation: Option<&str>) -> Result<(crate::infra::db::DbMeta,Vec<TaskJobView>),DomainError> {
        self.boot.db.with_read(generation, |conn, _| {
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
        })
    }

    pub fn hide_terminal_receipt(&self, job_id: &str) -> Result<(), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, hidden, _) = self.boot.db.with_write(
            "",
            None,
            "hide_terminal_receipt",
            &json!({ "job_id": job_id }),
            |ctx| {
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE import_jobs SET hidden_receipt = 1
                         WHERE id = ?1 AND state IN ('completed', 'partial', 'failed', 'cancelled', 'skipped', 'interrupted')",
                        [job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated > 0 {
                    ctx.mark_mutated();
                }
                Ok(updated > 0)
            },
        )?;
        if hidden {
            self.cleanup_job_checkpoints(job_id);
            self.cleanup_job_blob(job_id, None, false);
        }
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
        self.reprocess_document_with_password(request_id, generation, topic_id, source_version_id, None)
    }

    pub fn reprocess_document_with_password(
        &self, request_id: &str, generation: Option<&str>, topic_id: &str,
        source_version_id: Option<&str>, password: Option<&str>,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.reprocess_document_with_options(request_id, generation, topic_id, source_version_id, password, true, true)
    }

    pub fn reprocess_document_with_options(
        &self, request_id: &str, generation: Option<&str>, topic_id: &str,
        source_version_id: Option<&str>, password: Option<&str>,
        include_slides: bool, include_practice: bool,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        if !include_slides && !include_practice {
            return Err(DomainError::invalid_input("include_slides", "Chọn ít nhất một loại nội dung để tổng hợp lại."));
        }
        self.boot.require_ready_for_mutation()?;
        let (_, src_info) = self.boot.db.with_read(generation, |conn, _| {
            let alive: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM topics WHERE id=?1 AND deleted_at IS NULL)",[topic_id],|r|r.get(0))
                .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
            if !alive { return Err(DomainError::not_found("CONTENT_NOT_FOUND","Chủ đề không còn tồn tại.")); }
            let row = conn
                .query_row(
                    "SELECT dv.id, dv.blob_sha256, dv.filename, dv.format
                     FROM topic_documents td
                     JOIN topics t ON t.id=td.topic_id AND t.deleted_at IS NULL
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

        #[cfg(test)] antigravity_reprocess::after_metadata();
        let (sv_id, sha_opt, filename, fmt_str) = src_info;
        let sha = sha_opt.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "source file missing"))?;
        let pinned = self
            .boot
            .blobs
            .read()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?
            .pin_source(&sha)?
            .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "source file missing"))?;
        let fmt = match fmt_str.as_str() {
            "pdf" => DocumentFormat::Pdf,
            "docx" => DocumentFormat::Docx,
            "markdown" => DocumentFormat::Markdown,
            "text" => DocumentFormat::Text,
            _ => return Err(DomainError::new("UNSUPPORTED_FORMAT", "format cannot be reprocessed", false)),
        };

        let extracted = extract_file(pinned.path(), &filename, fmt, password)?;
        drop(pinned);
        let synth = synthesize_rule_first(&extracted);
        #[cfg(test)] tests::reprocess_commit_checkpoint();

        let (_, proposal_ids, events) = self.boot.db.with_write(
            request_id,
            generation,
            "reprocess_document",
            &json!({ "topic_id": topic_id, "source_version_id": source_version_id,
                     "include_slides": include_slides, "include_practice": include_practice }),
            |ctx| {
                let alive: bool = ctx.tx.query_row("SELECT EXISTS(SELECT 1 FROM topics t JOIN topic_documents td ON td.topic_id=t.id WHERE t.id=?1 AND t.deleted_at IS NULL AND td.source_version_id=?2 AND td.detached_at IS NULL)",params![topic_id,&sv_id],|r|r.get(0))
                    .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
                if !alive { return Err(DomainError::not_found("CONTENT_NOT_FOUND","Chủ đề hoặc liên kết nguồn không còn tồn tại.")); }
                // PDF/Markdown synthesis can change the number of slides. Match by
                // the saved source locator before creating a proposal for an existing slide.
                let slide_candidates = synth.chapters.iter().flat_map(|ch| &ch.lessons)
                    .flat_map(|lesson| &lesson.slides).collect::<Vec<_>>();
                let practice_candidates = synth.flashcards.iter()
                    .map(|item| ("flashcard", item))
                    .chain(synth.questions.iter().map(|item| ("question", item)))
                    .chain(synth.games.iter().map(|item| ("game_content", item)))
                    .collect::<Vec<_>>();
                let targets = if matches!(fmt, DocumentFormat::Pdf | DocumentFormat::Docx | DocumentFormat::Markdown | DocumentFormat::Text) {
                    let mut stmt = ctx.tx.prepare(
                        "SELECT DISTINCT e.id, r.id, r.payload_json, sr.locator_json
                         FROM entities e JOIN content_revisions r ON r.id=e.current_revision_id AND r.entity_id=e.id
                         JOIN json_each(CASE WHEN json_valid(r.source_ref_ids_json) THEN r.source_ref_ids_json ELSE '[]' END) ref
                         JOIN source_references sr ON sr.id=ref.value
                         WHERE e.topic_id=?1 AND e.kind='slide' AND e.deleted_at IS NULL
                           AND sr.source_version_id=?2 AND sr.availability='available'",
                    ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows = stmt.query_map(params![topic_id, &sv_id], |r| {
                        Ok((r.get::<_, String>(3)?, (r.get::<_, String>(0)?, Some(r.get(1)?), r.get(2)?)))
                    }).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let mut by_locator = HashMap::new();
                    for row in rows {
                        let (locator, target) = row.map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                        let Some(locator) = (if fmt == DocumentFormat::Pdf {
                            read_pdf_locator_exact(&locator)
                        } else {
                            serde_json::from_str::<SourceLocator>(&locator).ok()
                        }) else { continue };
                        let key = reprocess_locator_key(&locator)
                            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
                        by_locator.entry(key).and_modify(|entry: &mut Option<(String, Option<String>, String)>| {
                            if entry.as_ref().is_some_and(|(entity, _, _)| entity != &target.0) {
                                *entry = None;
                            }
                        }).or_insert(Some(target));
                    }
                    let mut by_entity = HashMap::new();
                    let mut matches = Vec::new();
                    for candidate in slide_candidates {
                        let locator = reprocess_locator_key(&candidate.locator)
                            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
                        if let Some(Some(target)) = by_locator.get(&locator) {
                            let (entity, _, _): &(String, Option<String>, String) = target;
                            *by_entity.entry(entity.clone()).or_insert(0) += 1;
                            matches.push((candidate, target.clone()));
                        }
                    }
                    matches.retain(|(_, (entity, _, _))| by_entity.get(entity) == Some(&1));
                    matches
                } else {
                    // Keep document order within the chosen source. Match actual revision references.
                    let mut stmt = ctx.tx.prepare(
                        "SELECT e.id, e.current_revision_id, cr.payload_json
                         FROM entities e
                         LEFT JOIN entities les ON les.id = e.parent_id
                         LEFT JOIN entities ch ON ch.id = les.parent_id
                         JOIN content_revisions cr ON cr.id = e.current_revision_id AND cr.entity_id = e.id
                         WHERE e.topic_id = ?1 AND e.kind = 'slide' AND e.deleted_at IS NULL
                           AND EXISTS (
                               SELECT 1
                               FROM json_each(CASE WHEN json_valid(cr.source_ref_ids_json) THEN cr.source_ref_ids_json ELSE '[]' END) ref
                               JOIN source_references sr ON sr.id = ref.value
                               WHERE sr.source_version_id = ?2 AND sr.availability = 'available'
                           )
                         ORDER BY COALESCE(ch.sort_order, 0), COALESCE(les.sort_order, 0), e.sort_order, e.id",
                    ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let slides = stmt.query_map(params![topic_id, &sv_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .collect::<rusqlite::Result<Vec<_>>>()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    slide_candidates.into_iter().zip(slides).collect()
                };

                let practice_targets = if include_practice {
                    let mut stmt = ctx.tx.prepare(
                        "SELECT e.id, r.id, r.payload_json, e.kind, e.template_id, sr.locator_json
                         FROM entities e JOIN content_revisions r ON r.id=e.current_revision_id AND r.entity_id=e.id
                         JOIN json_each(CASE WHEN json_valid(r.source_ref_ids_json) THEN r.source_ref_ids_json ELSE '[]' END) ref
                         JOIN source_references sr ON sr.id=ref.value
                         WHERE e.topic_id=?1 AND e.kind IN ('flashcard','question','game_content') AND e.deleted_at IS NULL
                           AND sr.source_version_id=?2 AND sr.availability='available'",
                    ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows = stmt.query_map(params![topic_id, &sv_id], |r| {
                        Ok((r.get::<_, String>(5)?, (r.get::<_, String>(0)?, Some(r.get(1)?), r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)))
                    }).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let mut by_key: HashMap<String, Option<(String, Option<String>, String)>> = HashMap::new();
                    for row in rows {
                        let (locator, target) = row.map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                        let Some(locator) = (if fmt == DocumentFormat::Pdf {
                            read_pdf_locator_exact(&locator)
                        } else {
                            serde_json::from_str::<SourceLocator>(&locator).ok()
                        }) else { continue };
                        let key = format!("{}:{}:{}", reprocess_locator_key(&locator)
                            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?,
                            target.3, target.4.as_deref().unwrap_or(""));
                        by_key.entry(key).and_modify(|entry| {
                            if entry.as_ref().is_some_and(|(entity, _, _)| entity != &target.0) { *entry = None; }
                        }).or_insert(Some((target.0, target.1, target.2)));
                    }
                    let mut source_counts: HashMap<String, usize> = HashMap::new();
                    for (kind, item) in &practice_candidates {
                        let key = format!("{}:{}:{}", reprocess_locator_key(&item.locator)
                            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?,
                            kind, item.payload.template_id());
                        *source_counts.entry(key).or_insert(0) += 1;
                    }
                    practice_candidates.into_iter().filter_map(|(kind, item)| {
                        let key = format!("{}:{}:{}", reprocess_locator_key(&item.locator).ok()?, kind, item.payload.template_id());
                        if source_counts.get(&key) != Some(&1) { return None; }
                        let target = by_key.get(&key)?.clone()?;
                        Some((item, target))
                    }).collect::<Vec<_>>()
                } else { Vec::new() };

                let remapped_questions: HashMap<_, _> = practice_targets.iter()
                    .filter(|(item, _)| item.payload.template_id() == "Q-T01")
                    .map(|(item, (entity, _, _))| (item.id.as_str(), entity.as_str()))
                    .collect();
                let mut practice_by_entity = HashMap::new();
                for (_, (entity, _, _)) in &practice_targets {
                    *practice_by_entity.entry(entity.as_str()).or_insert(0) += 1;
                }
                let kus: HashMap<_, _> = synth.chapters.iter().flat_map(|chapter| &chapter.lessons)
                    .flat_map(|lesson| &lesson.kus).map(|ku| (ku.id.as_str(), ku)).collect();
                let mut dependency_matches = HashMap::new();
                let now = WriteContext::now_ms();
                let mut pids = Vec::new();
                let selected = targets.into_iter().filter(|_| include_slides)
                    .map(|(item, target)| (item.title.as_str(), &item.payload, &item.locator, target))
                    .chain(practice_targets.iter()
                        .filter(|(_, (entity, _, _))| practice_by_entity.get(entity.as_str()) == Some(&1))
                        .map(|(item, target)| (item.title.as_str(), &item.payload, &item.locator, target.clone())));
                'proposals: for (title, payload, locator, (target_eid, target_rev, old_payload)) in selected {
                    let mut payload = payload.clone();
                    let mut dependencies = Vec::new();
                    match &mut payload {
                        TemplatePayload::GT03 { question_ref: Some(reference), .. } => {
                            let Some(&question) = remapped_questions.get(reference.as_str()) else { continue; };
                            let key = ProposalDependencyKey::new(&sv_id, locator, "question", "Q-T01", None)?;
                            let Some(found) = find_proposal_dependency(&ctx.tx, topic_id, &key)? else { continue; };
                            if found.entity_id != question { continue; }
                            *reference = found.entity_id.clone();
                            dependencies.push(found);
                        }
                        TemplatePayload::GT01 { pairs, .. } => {
                            for reference in pairs.iter_mut().flat_map(|pair| &mut pair.dependency_refs) {
                                let Some(ku) = kus.get(reference.as_str()) else { continue 'proposals; };
                                let dependency = if let Some(found) = dependency_matches.get(&ku.id) {
                                    found
                                } else {
                                    let statement = canonical_json_sha256(&json!({ "statement": ku.statement }));
                                    let key = ProposalDependencyKey::new(&sv_id, &ku.locator, "ku", "", Some(statement))?;
                                    let Some(found) = find_proposal_dependency(&ctx.tx, topic_id, &key)? else { continue 'proposals; };
                                    dependency_matches.entry(ku.id.clone()).or_insert(found)
                                };
                                *reference = dependency.entity_id.clone();
                                if !dependencies.contains(dependency) {
                                    dependencies.push(dependency.clone());
                                }
                            }
                        }
                        _ => {}
                    }
                    let proposed_payload = serde_json::to_string(&payload).unwrap();
                    let dependency_json = (!dependencies.is_empty())
                        .then(|| serde_json::to_string(&dependencies).unwrap());
                    let pid = Uuid::new_v4().to_string();
                    let Some(target_rev) = target_rev else { continue };
                    ctx.tx
                        .execute(
                            "INSERT INTO review_issues
                             (id, topic_id, target_entity_id, target_revision_id, kind, reason_code, title, detail, state, old_payload_json, proposed_payload_json, source_label, created_at, updated_at, proposal_dependencies_json)
                             VALUES (?1, ?2, ?3, ?4, 'proposal', 'reprocess_proposal', ?5, ?6, 'open', ?7, ?8, ?9, ?10, ?10, ?11)",
                            params![
                                &pid,
                                topic_id,
                                target_eid,
                                target_rev,
                                format!("Đề xuất cập nhật: {}", title),
                                "Đề xuất tổng hợp lại từ tài liệu nguồn. Nội dung bạn đã sửa vẫn được bảo vệ cho tới khi áp dụng.",
                                old_payload,
                                proposed_payload,
                                &filename,
                                now,
                                dependency_json,
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    pids.push(pid);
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
        self.boot.db.current_meta().ok().map(|meta| format!("{}:{job_id}", meta.generation_id))
            .is_some_and(|key| self.cancelled_jobs.lock().map(|s|s.contains(&key)).unwrap_or(false))
    }

    fn write_checkpoint_file<T: Serialize>(
        &self,
        job_id: &str,
        expected_gen: Option<&str>,
        cp: i64,
        source_hash: &str,
        data: &T,
    ) -> Result<(), DomainError> {
        self.boot.require_ready_for_mutation()?;
        self.boot.db.with_read(expected_gen, |_, _| Ok(()))?;
        let rel_path = format!("checkpoints/{job_id}-cp{cp}.json");
        let root = self.boot.db.active_root_dir()?;
        let cp_dir = root.join("checkpoints");
        fs::create_dir_all(&cp_dir).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        let cp_path = root.join(&rel_path);
        let bytes = serde_json::to_vec(data).map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
        let mut h = Sha256::new();
        h.update(&bytes);
        let digest = hex::encode(h.finalize());
        fs::write(&cp_path, &bytes).map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;

        if let Err(err) = self.boot.db.with_write(
            "",
            expected_gen,
            "import_checkpoint",
            &json!({ "job_id": job_id, "cp": cp }),
            |ctx| {
                let now = WriteContext::now_ms();
                let _ = ctx.tx.execute(
                    "INSERT OR REPLACE INTO import_checkpoints
                     (job_id, cp_index, payload_path, payload_sha256, source_hash, policy_hash, schema_version, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'rule-v1', 1, ?6)",
                    params![job_id, cp, &rel_path, digest, source_hash, now],
                );
                Ok(())
            },
        ) {
            let _ = fs::remove_file(&cp_path);
            return Err(err);
        }
        Ok(())
    }

    fn transition_job_state_with_gen(
        &self,
        job_id: &str,
        expected_gen: Option<&str>,
        state: &str,
        stage: &str,
        err_code: Option<&str>,
        err_msg: Option<&str>,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        if self.is_cancelled(job_id) {
            return Err(DomainError::new("JOB_CANCELLED", "Tác vụ đã bị hủy.", false));
        }
        let (_, view, events) = self.boot.db.with_write(
            "",
            expected_gen,
            "import_transition",
            &json!({ "job_id": job_id, "state": state }),
            |ctx| {
                let now = WriteContext::now_ms();
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?2, job_version = job_version + 1,
                             error_code = ?3, error_message = ?4, updated_at = ?5
                         WHERE id = ?6
                           AND state NOT IN ('cancelled', 'completed', 'partial', 'failed', 'skipped', 'interrupted')",
                        params![state, stage, err_code, err_msg, now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::new("JOB_CANCELLED", "Tác vụ đã kết thúc hoặc bị hủy.", false));
                }
                ctx.emit_event("import.job_updated", json!({ "job_id": job_id, "state": state, "stage": stage }));
                read_task_job_view(&ctx.tx, job_id)
            },
        )?;
        Ok((view, events))
    }

    fn mark_job_terminal_with_gen(
        &self,
        job_id: &str,
        expected_gen: Option<&str>,
        state: &str,
        err_code: Option<&str>,
        err_msg: Option<&str>,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let (_, (view, transitioned), events) = self.boot.db.with_write(
            "",
            expected_gen,
            "import_terminal",
            &json!({ "job_id": job_id, "state": state }),
            |ctx| {
                let now = WriteContext::now_ms();
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = ?1, stage = ?1, job_version = job_version + 1,
                             error_code = ?2, error_message = ?3, updated_at = ?4
                         WHERE id = ?5
                           AND state NOT IN ('completed', 'partial', 'failed', 'cancelled', 'skipped')",
                        params![state, err_code, err_msg, now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated > 0 {
                    ctx.emit_event("import.job_finished", json!({ "job_id": job_id, "state": state }));
                }
                Ok((read_task_job_view(&ctx.tx, job_id)?, updated > 0))
            },
        )?;
        if let Ok(mut map) = self.ephemeral_passwords.lock() {
            map.remove(job_id);
        }
        if transitioned {
            self.release_job_blob_with_gen(job_id, expected_gen);
        }
        if view.state != "failed" && view.state != "interrupted" { self.cleanup_job_checkpoints_with_gen(job_id, expected_gen); }
        Ok((view, events))
    }

    /// Prepare retry/resume of an interrupted or failed import job with CAS `expected_job_version` (P2).
    pub fn retry_import_job_prepare(
        &self,
        request_id: &str,
        generation: Option<&str>,
        job_id: &str,
        expected_job_version: i64,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>, bool), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let mut cancelled = self.cancelled_jobs.lock().map_err(|_|DomainError::new("INTERNAL_LOCK_ERROR","cancel lock poisoned",true))?;
        let mut pinned_sha: Option<String> = None;
        let write_res = self.boot.db.with_write(
            request_id,
            generation,
            "retry_import_job",
            &json!({ "job_id": job_id, "expected_job_version": expected_job_version }),
            |ctx| {
                let row: Option<(String, i64, Option<String>)> = ctx
                    .tx
                    .query_row(
                        "SELECT state, job_version, staged_blob_sha256 FROM import_jobs WHERE id = ?1",
                        [job_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let Some((cur_state, cur_version, blob_sha_opt)) = row else {
                    return Err(DomainError::not_found("JOB_NOT_FOUND", "import job not found"));
                };
                if matches!(cur_state.as_str(), "completed" | "partial") {
                    let view = read_task_job_view(&ctx.tx, job_id)?;
                    return Ok((view, false));
                }
                if !matches!(cur_state.as_str(), "interrupted" | "failed") {
                    return Err(DomainError::conflict(
                        "INVALID_STATE",
                        "tác vụ không ở trạng thái có thể thử lại hoặc tiếp tục",
                        Some(cur_version),
                    ));
                }
                if cur_version != expected_job_version {
                    return Err(DomainError::conflict(
                        "CONFLICT",
                        "trạng thái tác vụ đã thay đổi",
                        Some(cur_version),
                    ));
                }
                let Some(blob_sha) = blob_sha_opt else {
                    return Err(DomainError::not_found("SOURCE_NOT_FOUND", "Thiếu bản lưu tạm của tệp."));
                };
                {
                    let blobs = self
                        .boot
                        .blobs
                        .read()
                        .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?;
                    blobs.resolve_blob_path(&blob_sha)?;
                    blobs.pin(&blob_sha);
                }
                pinned_sha = Some(blob_sha);
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = 'queued', stage = 'queued',
                             attempt = attempt + 1, job_version = job_version + 1,
                             error_code = NULL, error_message = NULL, updated_at = ?1
                         WHERE id = ?2",
                        params![now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("import.job_updated", json!({ "job_id": job_id, "state": "queued", "stage": "queued" }));
                Ok((read_task_job_view(&ctx.tx, job_id)?, true))
            },
        );
        match write_res {
            Ok((meta, (view, should_run), events)) => {
                let should_run = should_run && pinned_sha.is_some(); // Only a newly committed retry pins the source.
                if should_run {cancelled.remove(&format!("{}:{job_id}",meta.generation_id));}
                Ok((view, events, should_run))
            },
            Err(e) => {
                if let Some(sha) = pinned_sha {
                    if let Ok(blobs) = self.boot.blobs.read() {
                        blobs.release(&sha);
                    }
                }
                Err(e)
            }
        }
    }

    fn try_load_valid_cp3_checkpoint(
        &self,
        job_id: &str,
        expected_gen: Option<&str>,
        expected_blob_sha: &str,
    ) -> Option<crate::infra::extractors::ExtractedDocument> {
        let (_, cp_row) = self
            .boot
            .db
            .with_read(expected_gen, |conn, _| {
                conn.query_row(
                    "SELECT cp.payload_path, cp.payload_sha256, cp.source_hash, cp.policy_hash, cp.schema_version, j.policy_hash
                     FROM import_checkpoints cp
                     JOIN import_jobs j ON j.id = cp.job_id
                     WHERE cp.job_id = ?1 AND cp.cp_index = 3",
                    [job_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, i64>(4)?,
                            r.get::<_, String>(5)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))
            })
            .ok()?;
        let (path_str, payload_sha, source_hash, policy_hash, schema_version, job_policy_hash) = cp_row?;
        if source_hash != expected_blob_sha || policy_hash != job_policy_hash || schema_version != 1 {
            return None;
        }
        let root = self.boot.db.active_root_dir().ok()?.join("checkpoints");
        let path = std::path::Path::new(&path_str);
        let relative = if path.is_absolute() { path.strip_prefix(&root).ok()? }
            else { path.strip_prefix("checkpoints").ok()? };
        let mut file = crate::infra::safe_file::open_regular_beneath(&root, relative).ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut bytes).ok()?;
        let mut h = Sha256::new();
        h.update(&bytes);
        if hex::encode(h.finalize()) != payload_sha {
            return None;
        }
        serde_json::from_slice::<crate::infra::extractors::ExtractedDocument>(&bytes).ok()
    }

    fn cleanup_job_checkpoints(&self, job_id: &str) {
        self.cleanup_job_checkpoints_with_gen(job_id, None);
    }

    fn cleanup_job_checkpoints_with_gen(&self, job_id: &str, expected_gen: Option<&str>) {
        if self.active_job.lock().map(|active| active.as_ref().is_some_and(|(id, generation)|
            id == job_id && expected_gen.is_none_or(|expected| expected == generation))).unwrap_or(true) { return; }
        if self.boot.db.with_write(
            "",
            expected_gen,
            "cleanup_checkpoints",
            &json!({ "job_id": job_id }),
            |ctx| {
                let _ = ctx.tx.execute("DELETE FROM import_checkpoints WHERE job_id = ?1", [job_id]);
                Ok(())
            },
        ).is_ok() {
            if let Ok(root) = self.boot.db.active_root_dir() {
                let cp_dir = root.join("checkpoints");
                for cp in [3, 6] {
                    let _ = fs::remove_file(cp_dir.join(format!("{job_id}-cp{cp}.json")));
                }
            }
        }
    }

    fn release_job_blob(&self, job_id: &str) {
        self.release_job_blob_with_gen(job_id, None);
    }

    fn release_job_blob_with_gen(&self, job_id: &str, expected_gen: Option<&str>) {
        self.cleanup_job_blob(job_id,expected_gen,true);
    }

    fn cleanup_job_blob(&self, job_id: &str, expected_gen: Option<&str>, release_pin: bool) {
        if let Ok((meta, Some(sha))) = self.boot.db.with_read(expected_gen, |conn, _| {
            Ok(conn
                .query_row(
                    "SELECT staged_blob_sha256 FROM import_jobs WHERE id = ?1",
                    [job_id],
                    |r| r.get::<_, Option<String>>(0),
                )
                .ok()
                .flatten())
        }) {
            if release_pin {
                let _=self.boot.db.with_read(Some(&meta.generation_id),|_,_| {
                    if let Ok(blobs)=self.boot.blobs.read() {blobs.release(&sha);} Ok(())
                });
            }
            let sql = format!("UPDATE source_blobs SET state='gc_pending' WHERE sha256=?1 AND NOT {}",
                crate::infra::db::SOURCE_BLOB_IN_USE_PREDICATE.replace("sb.sha256","source_blobs.sha256"));
            if self.boot.db.with_write("",Some(&meta.generation_id),"import_blob_cleanup",&json!({"sha":&sha}),|ctx| {
                let n=ctx.tx.execute(&sql,[&sha]).map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                if n>0 {ctx.mark_mutated();} Ok(())
            }).is_ok() {let _=self.boot.db.gc_pending_source_blobs(&self.boot.blobs);}
        }
    }

    fn commit_json_package_job(
        &self,
        job_id: &str,
        expected_gen: &str,
        folder_id: &str,
        pkg: &crate::infra::extractors::json_pkg::KnowledgePackageV1,
    ) -> Result<(TaskJobView, Vec<EventEnvelope<Value>>), DomainError> {
        let shas: std::collections::HashSet<_> = pkg.topics.iter()
            .flat_map(|topic| &topic.sources)
            .filter_map(|source| source.sha256.as_deref())
            .filter(|sha| sha.len() == 64 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .map(str::to_ascii_lowercase)
            .collect();
        let (_, candidates) = self.boot.db.with_read(Some(expected_gen), |conn, _| {
            let blobs = self.boot.blobs.read()
                .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?;
            let mut candidates = HashMap::new();
            for sha in shas {
                if let Some(byte_length) = ready_source_size(conn, &sha)? {
                    if let Some(pin) = blobs.pin_source(&sha)? {
                        candidates.insert(sha, (byte_length, pin));
                    }
                }
            }
            Ok(candidates)
        })?;
        let verified: HashMap<_, _> = candidates.into_iter()
            .filter(|(_, (byte_length, pin))| pin.verify(*byte_length))
            .collect();

        let (_, view, events) = self.boot.db.with_write(
            &format!("cp8-json-{job_id}"),
            Some(expected_gen),
            "import_json_package",
            &json!({ "job_id": job_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let folder_alive: bool = ctx
                    .tx
                    .query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE id = ?1 AND deleted_at IS NULL)", [folder_id], |r| r.get::<_, i64>(0))
                    .unwrap_or(0)
                    == 1;
                let resolved_folder = if folder_alive { folder_id } else { SYSTEM_UNCLASSIFIED_FOLDER_ID };
                let mut published = Vec::new();
                for topic in &pkg.topics {
                    let unique_title = resolve_unique_topic_title(&ctx.tx, resolved_folder, &topic.title)?;
                        ctx.tx
                            .execute(
                                "INSERT INTO topics
                                 (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                                params![
                                    &topic.id,
                                    resolved_folder,
                                    &unique_title,
                                    normalize_entity_name(&unique_title),
                                    &topic.description,
                                    topic.kind.as_str(),
                                    now
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.tx
                        .execute(
                            "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                             VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                            params![
                                &topic.id,
                                &unique_title,
                                normalize_search_key(&unique_title),
                                &topic.description,
                                normalize_search_key(&topic.description)
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    for src in &topic.sources {
                        let sha = src.sha256.as_deref().map(str::to_ascii_lowercase);
                        let mut available_sha = None;
                        if let Some((sha, (size, pin))) = sha.as_ref().and_then(|sha| {
                            verified.get_key_value(sha)
                        }) {
                            if *size == src.byte_length && pin.is_current()
                                && ready_source_size(&ctx.tx, sha)? == Some(*size)
                            {
                                available_sha = Some(sha);
                            }
                        }
                        let is_missing = i64::from(available_sha.is_none());
                        ctx.tx
                            .execute(
                                "INSERT INTO document_versions
                                 (id, blob_sha256, filename, format, byte_length, page_count, is_missing, metadata_json, created_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                                params![
                                    &src.id,
                                    available_sha,
                                    &src.filename,
                                    &src.format,
                                    src.byte_length as i64,
                                    src.page_count,
                                    is_missing,
                                    &src.metadata_json,
                                    now
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute(
                                "INSERT OR IGNORE INTO topic_documents (topic_id, source_version_id, linked_at, detached_at)
                                 VALUES (?1, ?2, ?3, ?4)",
                                params![
                                    &topic.id,
                                    &src.id,
                                    now,
                                    if src.linked_in_library { None::<i64> } else { Some(now) }
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        if src.linked_in_library {
                            ctx.tx
                                .execute(
                                    "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                                     VALUES (?1, ?2, 'source', ?3, ?4, ?5, '')",
                                    params![
                                        &src.id,
                                        &topic.id,
                                        &src.filename,
                                        normalize_search_key(&src.filename),
                                        &unique_title
                                    ],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        }
                    }

                    for sref in &topic.source_refs {
                        ctx.tx
                            .execute(
                                "INSERT INTO source_references
                                 (id, source_version_id, locator_json, quote, availability, reason, created_at)
                                 VALUES (?1, ?2, ?3, ?4,
                                         CASE WHEN (SELECT is_missing FROM document_versions WHERE id = ?2) = 1
                                              THEN 'missing' ELSE ?5 END, ?6, ?7)",
                                params![
                                    &sref.id,
                                    &sref.source_version_id,
                                    &sref.locator_json,
                                    &sref.quote,
                                    &sref.availability,
                                    &sref.reason,
                                    now
                                ],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    }

                    let mut node_revs: std::collections::HashMap<String, String> = std::collections::HashMap::new();
                    // Insert parent entities before children to satisfy `entities.parent_id` FK constraint (CRIT-4)
                    let mut ordered_indices: Vec<usize> = Vec::with_capacity(topic.entities.len());
                    let mut placed_ids: std::collections::HashSet<&str> = std::collections::HashSet::with_capacity(topic.entities.len());
                    let mut remaining: Vec<usize> = (0..topic.entities.len()).collect();
                    while !remaining.is_empty() {
                        let mut next_rem = Vec::new();
                        let mut progressed = false;
                        for idx in remaining {
                            let n = &topic.entities[idx];
                            let parent_ready = n
                                .parent_id
                                .as_deref()
                                .map(|pid| placed_ids.contains(pid))
                                .unwrap_or(true);
                            if parent_ready {
                                ordered_indices.push(idx);
                                placed_ids.insert(n.id.as_str());
                                progressed = true;
                            } else {
                                next_rem.push(idx);
                            }
                        }
                        if !progressed {
                            ordered_indices.extend(next_rem);
                            break;
                        }
                        remaining = next_rem;
                    }
                    let topic_titles: HashMap<_, _> = topic.entities.iter()
                        .map(|node| (node.id.as_str(), node.title.as_str()))
                        .collect();
                    for idx in ordered_indices {
                        let node = &topic.entities[idx];
                        let tpl_id = node.payload.as_ref().map(|p| p.template_id());
                        let rev_id = Uuid::new_v4().to_string();
                        let payload_val = node
                            .payload
                            .as_ref()
                            .map(|p| serde_json::to_value(p).unwrap())
                            .unwrap_or_else(|| if node.kind == "ku" { json!({"statement":node.title}) } else { json!({ "title": node.title }) });
                        let p_json = serde_json::to_string(&payload_val).unwrap();
                        let p_hash = canonical_json_sha256(&payload_val);

                        let ref_ids_json = serde_json::to_string(&node.source_ref_ids).unwrap_or_else(|_| "[]".into());
                        ctx.tx
                            .execute(
                                "INSERT INTO entities
                                 (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, 'imported', ?9, ?9)",
                                params![&node.id, &topic.id, &node.parent_id, &node.kind, tpl_id, node.sort_order, &rev_id, &node.status, now],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute(
                                "INSERT INTO content_revisions
                                 (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
                                 VALUES (?1, ?2, 'imported', 'semantic', ?3, ?4, ?5, ?5, ?6, ?7)",
                                params![&rev_id, &node.id, &node.title, &p_json, &p_hash, &ref_ids_json, now],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        let group_kind = match node.kind.as_str() {
                            "lesson" => Some("lesson"),
                            "flashcard" | "question" | "game_content" => Some("practice"),
                            _ => None,
                        };
                        if let Some(gk) = group_kind {
                            let sub = tpl_id.unwrap_or(&unique_title);
                            let parent_title = node.parent_id.as_ref()
                                .and_then(|id| topic_titles.get(id.as_str()).copied());
                            let title = cloze_index_title(&node.title, node.payload.as_ref(), parent_title);
                            ctx.tx
                                .execute(
                                    "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, '')",
                                    params![&node.id, &topic.id, gk, title.as_ref(), normalize_search_key(&title), sub],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        }
                        node_revs.insert(node.id.clone(), rev_id);
                        for sv in &node.source_version_ids {
                            ctx.tx
                                .execute(
                                    "INSERT OR IGNORE INTO topic_documents (topic_id, source_version_id, linked_at)
                                     VALUES (?1, ?2, ?3)",
                                    params![&topic.id, sv, now],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        }
                    }

                    let node_kinds: HashMap<&str, &str> = topic
                        .entities
                        .iter()
                        .map(|n| (n.id.as_str(), n.kind.as_str()))
                        .collect();
                    for node in &topic.entities {
                        let Some(owner_rev) = node_revs.get(&node.id) else { continue };
                        for dep in &node.dependency_ids {
                            let Some(target_rev) = node_revs.get(dep) else { continue };
                            let dep_kind = if node_kinds.get(dep.as_str()) == Some(&"ku") {
                                "ku"
                            } else {
                                "linked_item"
                            };
                            ctx.tx
                                .execute(
                                    "INSERT OR IGNORE INTO content_dependencies
                                     (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                                     VALUES (?1, ?2, ?3, ?4)",
                                    params![owner_rev, dep, target_rev, dep_kind],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        }
                    }
                    for node in &topic.entities {
                        if let (Some(rev), Some(payload)) = (node_revs.get(&node.id), node.payload.as_ref()) {
                            if matches!(payload, TemplatePayload::GT03 { .. } | TemplatePayload::GT04 { .. }) {
                                crate::app_services::library_service::sync_linked_item_dependencies_with_policy(
                                    &ctx.tx,&topic.id,&node.id,rev,payload,
                                    crate::app_services::learning_service::CompletionReferencePolicy::PackageRestore,
                                )?;
                            }
                        }
                    }
                    published.push(topic.id.clone());
                }

                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE import_jobs
                         SET state = 'completed', stage = 'completed', job_version = job_version + 1,
                             published_topic_ids_json = ?1, updated_at = ?2
                         WHERE id = ?3
                           AND state NOT IN ('cancelled', 'completed', 'partial', 'failed', 'skipped', 'interrupted')",
                        params![serde_json::to_string(&published).unwrap(), now, job_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::new("JOB_CANCELLED", "Tác vụ đã bị hủy.", false));
                }

                ctx.emit_event("knowledge.changed", json!({ "topic_ids": published, "subtype": "import_json" }));
                ctx.emit_event("import.job_finished", json!({ "job_id": job_id, "state": "completed", "topic_ids": published }));
                read_task_job_view(&ctx.tx, job_id)
            },
        )?;
        self.release_job_blob_with_gen(job_id, Some(expected_gen));
        self.cleanup_job_checkpoints_with_gen(job_id, Some(expected_gen));
        Ok((view, events))
    }
}

fn validate_package_dependency_targets(package:&crate::infra::extractors::json_pkg::KnowledgePackageV1)->Result<(),DomainError> {
    // Validate before remap: unknown dependency IDs would otherwise be discarded by the legacy codec.
    for topic in &package.topics {
        let ids:std::collections::HashSet<&str>=topic.entities.iter().map(|node|node.id.as_str()).collect();
        for node in &topic.entities {
            if node.dependency_ids.iter().any(|id|!ids.contains(id.as_str())) {
                return Err(DomainError::new("INVALID_PACKAGE","Một dependency_ids không tồn tại trong cùng chủ đề.",false));
            }
        }
    }
    Ok(())
}

fn reprocess_locator_key(locator: &SourceLocator) -> serde_json::Result<String> {
    if let SourceLocator::PdfPage { page, rects, block_id } = locator {
        if rects.iter().flatten().any(|value| *value == 0.0 && value.is_sign_negative()) {
            let rects = rects.iter().map(|rect| rect.map(|value| if value == 0.0 { 0.0 } else { value })).collect();
            return serde_json::to_string(&SourceLocator::PdfPage { page: *page, rects, block_id: block_id.clone() });
        }
    }
    serde_json::to_string(locator)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct ProposalDependencyKey {
    source_version: String,
    locator: String,
    kind: String,
    template: String,
    statement_hash: Option<String>,
}

impl ProposalDependencyKey {
    fn new(
        source_version: &str, locator: &SourceLocator, kind: &str, template: &str,
        statement_hash: Option<String>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            source_version: source_version.into(),
            locator: reprocess_locator_key(locator)
                .map_err(|error| DomainError::new("READ_FAILED", error.to_string(), false))?,
            kind: kind.into(), template: template.into(), statement_hash,
        })
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct ProposalDependency {
    key: ProposalDependencyKey,
    entity_id: String,
    semantic_hash: String,
}

fn find_proposal_dependency(
    tx: &rusqlite::Connection, topic: &str, key: &ProposalDependencyKey,
) -> Result<Option<ProposalDependency>, DomainError> {
    let read_error = |error: rusqlite::Error| DomainError::new("READ_FAILED", error.to_string(), true);
    let mut statement = tx.prepare(
        "SELECT DISTINCT e.id, COALESCE(recall.semantic_hash, r.semantic_hash), sr.locator_json, e.status,
                EXISTS(SELECT 1 FROM review_issues i WHERE i.target_entity_id=e.id AND i.state='open'
                  AND i.reason_code IN ('incorrect','bad-answer','knowledge_wrong','answer_wrong'))
         FROM entities e
         JOIN content_revisions r ON r.id=e.current_revision_id AND r.entity_id=e.id
         LEFT JOIN content_revisions recall ON recall.id=e.recall_revision_id AND recall.entity_id=e.id
         JOIN json_each(CASE WHEN json_valid(r.source_ref_ids_json) THEN r.source_ref_ids_json ELSE '[]' END) ref
         JOIN source_references sr ON sr.id=ref.value
         JOIN topic_documents td ON td.topic_id=e.topic_id AND td.source_version_id=sr.source_version_id
         WHERE e.topic_id=?1 AND e.deleted_at IS NULL AND e.kind=?2
           AND COALESCE(e.template_id,'')=?3 AND sr.source_version_id=?4
           AND sr.availability='available' AND td.detached_at IS NULL
           AND (?5 IS NULL OR r.semantic_hash=?5)",
    ).map_err(read_error)?;
    let mut rows = statement.query(params![topic, key.kind, key.template, key.source_version, key.statement_hash])
        .map_err(read_error)?;
    let mut found: Option<(ProposalDependency, bool)> = None;
    while let Some(row) = rows.next().map_err(read_error)? {
        let raw: String = row.get(2).map_err(read_error)?;
        let locator = read_pdf_locator_exact(&raw).or_else(|| serde_json::from_str(&raw).ok());
        if locator.and_then(|value| reprocess_locator_key(&value).ok()).as_ref() != Some(&key.locator) {
            continue;
        }
        let entity_id: String = row.get(0).map_err(read_error)?;
        if let Some((previous, _)) = &found {
            if previous.entity_id != entity_id { return Ok(None); }
            continue;
        }
        let status: String = row.get(3).map_err(read_error)?;
        let blocked: bool = row.get(4).map_err(read_error)?;
        found = Some((ProposalDependency {
            key: key.clone(), entity_id, semantic_hash: row.get(1).map_err(read_error)?,
        }, status == "valid" && !blocked));
    }
    Ok(found.and_then(|(dependency, available)| available.then_some(dependency)))
}

pub(crate) fn validate_proposal_dependencies(
    tx: &rusqlite::Connection, topic: &str, payload: &TemplatePayload, snapshot: Option<&str>,
) -> Result<Option<Vec<Id>>, DomainError> {
    let stale = || DomainError::conflict(
        "STALE_PROPOSAL", "Nội dung liên kết đã thay đổi. Hãy tổng hợp lại để nhận đề xuất mới.", None,
    );
    let (kind, mut ids) = match payload {
        TemplatePayload::GT03 { question_ref: Some(id), .. } => ("question", vec![id.clone()]),
        TemplatePayload::GT01 { pairs, .. } => (
            "ku", pairs.iter().flat_map(|pair| pair.dependency_refs.iter().cloned()).collect(),
        ),
        _ => return Ok(None),
    };
    ids.sort();
    ids.dedup();
    if ids.is_empty() { return Ok(None); }
    let dependencies: Vec<ProposalDependency> = snapshot
        .and_then(|raw| serde_json::from_str(raw).ok()).ok_or_else(stale)?;
    let mut saved: Vec<_> = dependencies.iter().map(|dependency| dependency.entity_id.clone()).collect();
    saved.sort();
    if saved != ids { return Err(stale()); }
    for dependency in dependencies {
        if dependency.key.kind != kind
            || find_proposal_dependency(tx, topic, &dependency.key)?.as_ref() != Some(&dependency)
        {
            return Err(stale());
        }
    }
    Ok((kind == "ku").then_some(ids))
}

fn ready_source_size(conn: &rusqlite::Connection, sha: &str) -> Result<Option<u64>, DomainError> {
    conn.query_row(
        "SELECT byte_length FROM source_blobs WHERE sha256 = ?1 AND state = 'ready'",
        [sha],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))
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
    // Continue monotonic ordering when appending into an existing or grouped topic
    let mut chapter_order: i64 = ctx
        .tx
        .query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM entities WHERE topic_id = ?1 AND kind = 'chapter' AND deleted_at IS NULL",
            [topic_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let mut lesson_order;

    for ch in &synth.chapters {
        chapter_order += 1;
        lesson_order = 0;
        let ch_rev = Uuid::new_v4().to_string();
        let ch_payload = json!({ "title": ch.title });
        let ch_hash = canonical_json_sha256(&ch_payload);
        ctx.tx
            .execute(
                "INSERT INTO entities
                 (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                 VALUES (?1, ?2, NULL, 'chapter', NULL, ?3, ?4, 'valid', 'source', ?5, ?5)",
                params![&ch.id, topic_id, chapter_order, &ch_rev, now],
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
            lesson_order += 1;
            let les_rev = Uuid::new_v4().to_string();
            let les_payload = json!({ "title": les.title });
            let les_hash = canonical_json_sha256(&les_payload);
            ctx.tx
                .execute(
                    "INSERT INTO entities
                     (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, status, origin, created_at, updated_at)
                     VALUES (?1, ?2, ?3, 'lesson', NULL, ?4, ?5, 'valid', 'source', ?6, ?6)",
                    params![&les.id, topic_id, &ch.id, lesson_order, &les_rev, now],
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
    let fc_base: i64 = ctx
        .tx
        .query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM entities WHERE topic_id = ?1 AND kind = 'flashcard' AND deleted_at IS NULL", [topic_id], |r| r.get(0))
        .unwrap_or(0);
    for (idx, item) in synth.flashcards.iter().enumerate() {
        insert_practice_item(ctx, topic_id, source_version_id, "flashcard", fc_base + idx as i64, item, &ku_rev_map, now)?;
    }
    let qa_base: i64 = ctx
        .tx
        .query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM entities WHERE topic_id = ?1 AND kind = 'question' AND deleted_at IS NULL", [topic_id], |r| r.get(0))
        .unwrap_or(0);
    for (idx, item) in synth.questions.iter().enumerate() {
        insert_practice_item(ctx, topic_id, source_version_id, "question", qa_base + idx as i64, item, &ku_rev_map, now)?;
    }
    let gm_base: i64 = ctx
        .tx
        .query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM entities WHERE topic_id = ?1 AND kind = 'game_content' AND deleted_at IS NULL", [topic_id], |r| r.get(0))
        .unwrap_or(0);
    for (idx, item) in synth.games.iter().enumerate() {
        insert_practice_item(ctx, topic_id, source_version_id, "game_content", gm_base + idx as i64, item, &ku_rev_map, now)?;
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
        let source_context = iss.source_locator.as_ref().map(|locator| {
            serde_json::to_string(&json!({
                "ocr_source_context": { "source_version_id": source_version_id, "locator": locator }
            }))
        }).transpose().map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
        ctx.tx
            .execute(
                "INSERT INTO review_issues (id, topic_id, kind, reason_code, title, detail, state, created_at, updated_at, old_payload_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'open', ?7, ?7, ?8)",
                params![&iid, topic_id, &iss.kind, &iss.reason_code, &iss.title, &iss.detail, now, source_context],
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

    // Record linked_item dependency for G-T03 (question_ref) and G-T04 (cloze_ref) so RULE-GATE tracks target health (H-11)
    let linked_target = match &item.payload {
        crate::domain::types::TemplatePayload::GT03 { question_ref: Some(r), .. } => Some(r.as_str()),
        crate::domain::types::TemplatePayload::GT04 { cloze_ref: Some(r), .. } => Some(r.as_str()),
        _ => None,
    };
    if let Some(target_id) = linked_target {
        if let Ok(Some(target_rev)) = ctx
            .tx
            .query_row(
                "SELECT current_revision_id FROM entities WHERE id = ?1",
                [target_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map(|o| o.flatten())
        {
            let _ = ctx.tx.execute(
                "INSERT OR IGNORE INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                 VALUES (?1, ?2, ?3, 'linked_item')",
                params![&rev_id, target_id, &target_rev],
            );
        }
    }

    // Safe metadata only in FTS5 (cloze-safe title only, zero answer text! H-09)
    let parent_title: Option<String> = ctx
        .tx
        .query_row(
            "SELECT cr.title FROM entities e
             JOIN content_revisions cr ON cr.id = e.current_revision_id
             WHERE e.id = ?1",
            [parent_id],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);
    let fts_title = cloze_index_title(&item.title, Some(&item.payload), parent_title.as_deref());
    ctx.tx
        .execute(
            "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
             VALUES (?1, ?2, 'practice', ?3, ?4, ?5, '')",
            params![&item.id, topic_id, fts_title.as_ref(), normalize_search_key(&fts_title), item.payload.template_id()],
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
    thread_local! {static REPROCESS_COMMIT_HOOK:std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const {std::cell::RefCell::new(None)};}
    thread_local! {static IMPORT_READ_HOOK:std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const {std::cell::RefCell::new(None)};}
    pub(super) fn import_read_checkpoint() { let hook=IMPORT_READ_HOOK.with(|h|h.borrow_mut().take()); if let Some(hook)=hook { hook(); } }
    #[test]
    fn postrelease_cancel_does_not_unlink_a_worker_source() {
        let d=tempdir().unwrap();
        let boot=Arc::new(AppBootstrap::start(&d.path().join("data"),&d.path().join("cache")).unwrap());
        let svc=Arc::new(ImportService::new(boot.clone()));
        let path=d.path().join("doc.md"); fs::write(&path,"# Chapter\n## Lesson\nOriginal source.\n").unwrap();
        let handles=svc.register_native_paths(&[path]);
        let(batch,_)=svc.start_import("pin-import",None,&StartImportPayload{handle_ids:vec![handles[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();
        let job=batch.job_ids[0].clone();
        let sha:String=boot.db.lock_writer().unwrap().query_row("SELECT staged_blob_sha256 FROM import_jobs WHERE id=?1",[&job],|r|r.get(0)).unwrap();
        let blob=boot.db.active_root_dir().unwrap().join("sources").join(&sha);
        let hook_svc=svc.clone(); let hook_job=job.clone(); let hook_blob=blob.clone();
        IMPORT_READ_HOOK.with(|h|*h.borrow_mut()=Some(Box::new(move|| {
            hook_svc.cancel_job(&hook_job).unwrap();
            assert!(hook_blob.exists(),"cancel unlinked a source still in use by the worker");
        })));
        let(view,_)=svc.process_job(&job).unwrap();assert_eq!(view.state,"cancelled");assert!(view.published_topic_ids.is_empty());
        assert!(!blob.exists(),"worker exit must finish deferred GC");
    }
    pub(super) fn reprocess_commit_checkpoint(){let hook=REPROCESS_COMMIT_HOOK.with(|h|h.borrow_mut().take());if let Some(hook)=hook{hook();}}
    #[test]
    fn wave6_topic_deleted_after_extraction_cannot_publish_proposals() {
      let d=tempdir().unwrap();let b=Arc::new(AppBootstrap::start(&d.path().join("data"),&d.path().join("cache")).unwrap());let svc=ImportService::new(b.clone());let source=d.path().join("source.md");std::fs::write(&source,"# Chapter\n## Lesson\nOriginal content for reprocessing.\n").unwrap();let handles=svc.register_native_paths(&[source]);let(batch,_)=svc.start_import("w6-race-import",None,&StartImportPayload{handle_ids:vec![handles[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();let job=svc.process_job(&batch.job_ids[0]).unwrap().0;let topic=job.published_topic_ids[0].clone();let hook_boot=b.clone();let hook_topic=topic.clone();REPROCESS_COMMIT_HOOK.with(|slot|*slot.borrow_mut()=Some(Box::new(move||{hook_boot.db.lock_writer().unwrap().execute("UPDATE topics SET deleted_at=1 WHERE id=?1",[hook_topic]).unwrap();})));
      let before:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM review_issues",[],|r|r.get(0)).unwrap();let error=svc.reprocess_document("w6-race-reprocess",None,&topic,None).unwrap_err();assert_eq!(error.code,"CONTENT_NOT_FOUND");let after:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM review_issues",[],|r|r.get(0)).unwrap();assert_eq!(after,before);
    }


    #[test]
    fn pdf_reprocess_locator_preserves_exact_coordinates() {
        let stored = r#"{"kind":"pdf_page","page":1,"rects":[[0.09363297398151255,0.19,0.73,0.21]],"block_id":"pdf-p1-ocr-1"}"#;
        let scientific = stored.replace("0.09363297398151255", "9.363297398151255e-2");
        let changed = stored.replace("0.09363297398151255", "0.09363297398151256");
        let candidate = SourceLocator::PdfPage {
            page: 1,
            rects: vec![[0.09363297398151255, 0.19, 0.73, 0.21]],
            block_id: Some("pdf-p1-ocr-1".into()),
        };
        assert_eq!(read_pdf_locator_exact(stored), Some(candidate.clone()));
        assert_eq!(read_pdf_locator_exact(&scientific), Some(candidate.clone()));
        assert_ne!(read_pdf_locator_exact(&changed), Some(candidate));
        assert!(read_pdf_locator_exact(&stored.replace("0.73", "0.01")).is_none());
        let negative_zero = read_pdf_locator_exact(&stored.replace("0.09363297398151255", "-0.0")).unwrap();
        let positive_zero = read_pdf_locator_exact(&stored.replace("0.09363297398151255", "0.0")).unwrap();
        assert_eq!(reprocess_locator_key(&negative_zero).unwrap(), reprocess_locator_key(&positive_zero).unwrap());
    }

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
    fn markdown_reprocess_uses_unique_source_location_instead_of_slide_order() {
        let d = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&d.path().join("data"), &d.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());
        let path = d.path().join("source.md");
        fs::write(&path, "# Chapter\n\n## Lesson\n\nFirst source paragraph.\n\nSecond source paragraph.").unwrap();
        let handles = svc.register_native_paths(&[path]);
        let (batch, _) = svc.start_import("import", None, &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()], target_mode: "separate".into(),
            target_folder_id: None, target_topic_id: None, group_title: None,
        }).unwrap();
        let (job, _) = svc.process_job(&batch.job_ids[0]).unwrap();
        let topic = &job.published_topic_ids[0];
        let refs = {
            let conn = boot.db.lock_writer().unwrap();
            let mut stmt = conn.prepare(
                "SELECT e.id,r.id,s.id,s.locator_json FROM entities e
                 JOIN content_revisions r ON r.id=e.current_revision_id
                 JOIN source_references s ON s.id=json_extract(r.source_ref_ids_json,'$[0]')
                 WHERE e.topic_id=?1 AND e.kind='slide' ORDER BY e.sort_order",
            ).unwrap();
            let refs = stmt.query_map([topic], |r| Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?,
            ))).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
            conn.execute("UPDATE entities SET sort_order=1-sort_order WHERE topic_id=?1 AND kind='slide'", [topic]).unwrap();
            let locator = serde_json::from_str::<Value>(&refs[0].3).unwrap();
            conn.execute("UPDATE source_references SET locator_json=?1 WHERE id=?2",
                params![serde_json::to_string_pretty(&locator).unwrap(), refs[0].2]).unwrap();
            refs
        };
        assert_eq!(refs.len(), 2);
        let (proposals, _) = svc.reprocess_document_with_options("reordered", None, topic, None, None, true, false).unwrap();
        assert_eq!(proposals.len(), 2);
        {
            let conn = boot.db.lock_writer().unwrap();
            for ((entity, revision, _, _), expected) in refs.iter().zip(["First source paragraph.", "Second source paragraph."]) {
                let proposed: String = conn.query_row(
                    "SELECT proposed_payload_json FROM review_issues WHERE target_entity_id=?1 AND target_revision_id=?2",
                    params![entity, revision], |r| r.get(0),
                ).unwrap();
                assert_eq!(serde_json::from_str::<Value>(&proposed).unwrap()["definition"], expected);
            }
            conn.execute("UPDATE source_references SET locator_json=?1 WHERE id=?2", params![refs[0].3, refs[1].2]).unwrap();
        }
        let (ambiguous, _) = svc.reprocess_document_with_options("ambiguous", None, topic, None, None, true, false).unwrap();
        assert!(ambiguous.is_empty());
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute("UPDATE source_references SET availability='missing' WHERE id IN (?1,?2)",
                params![refs[0].2, refs[1].2]).unwrap();
        }
        let (missing, _) = svc.reprocess_document_with_options("missing", None, topic, None, None, true, false).unwrap();
        assert!(missing.is_empty());
        let conn = boot.db.lock_writer().unwrap();
        for (entity, revision, _, _) in &refs {
            let actual: String = conn.query_row("SELECT current_revision_id FROM entities WHERE id=?1", [entity], |r| r.get(0)).unwrap();
            assert_eq!(&actual, revision);
        }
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

    #[test]
    fn json_package_import_populates_search_fts_and_gate_dependencies() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());
        let lib = crate::app_services::library_service::LibraryService::new(boot.clone());

        let json_path = dir.path().join("pkg.json");
        let pkg_json = serde_json::json!({
            "package_type": "knowledge",
            "schema_version": 1,
            "exported_at": "2026-11-25T10:00:00Z",
            "topics": [{
                "id": "top-json-1",
                "title": "Hệ Thống Phân Tán",
                "description": "Gói JSON kiểm thử FTS",
                "kind": "structured",
                "sources": [],
                "entities": [
                    { "id": "ch-j1", "parent_id": null, "kind": "chapter", "sort_order": 1, "title": "Chương 1", "dependency_ids": [], "source_version_ids": [] },
                    { "id": "les-j1", "parent_id": "ch-j1", "kind": "lesson", "sort_order": 1, "title": "Bài 1 Raft Consensus", "dependency_ids": [], "source_version_ids": [] }
                ]
            }]
        });
        fs::write(&json_path, serde_json::to_vec(&pkg_json).unwrap()).unwrap();

        let handles = svc.register_native_paths(&[json_path]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (started, _) = svc
            .start_import(
                "req-json-fts",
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
        let (done, _) = svc.process_job(&started.job_ids[0]).unwrap();
        assert_eq!(done.state, "completed");

        let hits = lib.search(Some(&gen), "Raft Consensus", 20).unwrap();
        assert!(!hits.is_empty(), "JSON-imported lesson must be indexed in search_fts");
    }

    #[test]
    fn process_job_marks_failed_when_commit_step_fails() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());
        let md_path = dir.path().join("Note.md");
        fs::write(&md_path, "# Chương 1\n## Bài 1\nNội dung hợp lệ.\n").unwrap();
        let handles = svc.register_native_paths(&[md_path]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (started, _) = svc
            .start_import(
                "req-fail-term",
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
        // Force CP8 commit failure at step `committing` and verify terminal 'failed' state (F2)
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute_batch(
                "CREATE TEMP TRIGGER fail_cp8_commit
                 BEFORE INSERT ON document_versions
                 BEGIN
                     SELECT RAISE(ABORT, 'simulated commit failure');
                 END;",
            )
            .unwrap();
        }
        let (done, events) = svc.process_job(&started.job_ids[0]).unwrap();
        {
            let conn = boot.db.lock_writer().unwrap();
            let _ = conn.execute_batch("DROP TRIGGER IF EXISTS fail_cp8_commit;");
        }
        assert_eq!(done.state, "failed");
        assert!(events.iter().any(|e| e.event_type == "import.job_finished"));
    }

    #[test]
    fn json_package_can_import_twice_and_missing_sibling_does_not_abort_batch() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());

        let json_path = dir.path().join("DoubleImport.json");
        let pkg = json!({
            "package_type": "knowledge",
            "schema_version": 1,
            "exported_at": "2026-11-25T10:00:00Z",
            "topics": [{
                "id": "top-dup-1",
                "title": "Gói Lặp",
                "description": "",
                "kind": "structured",
                "sources": [],
                "entities": [
                    { "id": "ch-1", "parent_id": null, "kind": "chapter", "sort_order": 1, "title": "Chương 1", "dependency_ids": [], "source_version_ids": [] }
                ]
            }]
        });
        fs::write(&json_path, serde_json::to_vec(&pkg).unwrap()).unwrap();
        let gen = boot.db.current_meta().unwrap().generation_id;

        // First & second JSON package imports both succeed cleanly (H10)
        for i in 1..=2 {
            let h = svc.register_native_paths(&[json_path.clone()]);
            let (st, _) = svc
                .start_import(
                    &format!("req-json-twice-{i}"),
                    Some(&gen),
                    &StartImportPayload {
                        handle_ids: vec![h[0].handle_id.clone()],
                        target_mode: "separate".into(),
                        target_folder_id: None,
                        target_topic_id: None,
                        group_title: None,
                    },
                )
                .unwrap();
            let (done, _) = svc.process_job(&st.job_ids[0]).unwrap();
            assert_eq!(done.state, "completed");
        }

        // Batch with 1 deleted file and 1 valid file keeps valid file in queue and records rejected row (M2)
        let good = dir.path().join("Good.md");
        let vanish = dir.path().join("Vanish.md");
        fs::write(&good, "# C1\n## B1\nKhái niệm là cốt lõi.\n").unwrap();
        fs::write(&vanish, "# C1\n## B1\nSẽ bị xóa.\n").unwrap();
        let handles = svc.register_native_paths(&[good, vanish.clone()]);
        fs::remove_file(&vanish).unwrap();
        let (res, _) = svc
            .start_import(
                "req-partial-batch",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: handles.iter().map(|h| h.handle_id.clone()).collect(),
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        assert_eq!(res.job_ids.len(), 1);
        assert_eq!(res.rejected_rows.len(), 1);

        // CRIT-4: Full Export -> Import JSON round-trip succeeds with PRAGMA foreign_keys = ON
        let (good_done, _) = svc.process_job(&res.job_ids[0]).unwrap();
        let exported_tid = good_done.published_topic_ids[0].clone();
        let lib = crate::app_services::library_service::LibraryService::new(boot.clone());
        let export_path = dir.path().join("RoundTripExport.json");
        lib.export_knowledge_json(Some(&gen), &[exported_tid], &export_path).unwrap();
        let rt_h = svc.register_native_paths(&[export_path]);
        let (rt_st, _) = svc
            .start_import(
                "req-rt-json",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: vec![rt_h[0].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let (rt_done, _) = svc.process_job(&rt_st.job_ids[0]).unwrap();
        assert_eq!(rt_done.state, "completed");
        assert_eq!(rt_done.published_topic_ids.len(), 1);
    }

    #[test]
    fn regression_wave2_json_forward_ref_waiting_guard_and_reprocess() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let svc = ImportService::new(boot.clone());
        let gen = boot.db.current_meta().unwrap().generation_id;

        // C-02 & H-12: JSON package with G-T03 declared BEFORE its referenced Q-T01 + KU dep
        let fwd_path = dir.path().join("ForwardRef.json");
        let pkg = json!({
            "package_type": "knowledge",
            "schema_version": 1,
            "exported_at": "2026-11-25T10:00:00Z",
            "topics": [{
                "id": "top-fwd",
                "title": "Forward Ref Topic",
                "description": "",
                "kind": "structured",
                "sources": [],
                "entities": [
                    { "id": "ch-1", "parent_id": null, "kind": "chapter", "sort_order": 1, "title": "Chương 1", "dependency_ids": [], "source_version_ids": [] },
                    { "id": "les-1", "parent_id": "ch-1", "kind": "lesson", "sort_order": 1, "title": "Bài 1", "dependency_ids": [], "source_version_ids": [] },
                    { "id": "ku-1", "parent_id": "les-1", "kind": "ku", "sort_order": 1, "title": "KU 1", "dependency_ids": [], "source_version_ids": [] },
                    {
                        "id": "g3-1",
                        "parent_id": "les-1",
                        "kind": "game_content",
                        "sort_order": 2,
                        "title": "Game tìm đáp án",
                        "payload": { "template_id": "G-T03", "question_ref": "q1-1" },
                        "dependency_ids": ["ku-1", "q1-1"],
                        "source_version_ids": []
                    },
                    {
                        "id": "q1-1",
                        "parent_id": "les-1",
                        "kind": "question",
                        "sort_order": 3,
                        "title": "Câu hỏi gốc",
                        "payload": {
                            "template_id": "Q-T01",
                            "question": "Rust bảo vệ bộ nhớ bằng gì?",
                            "options": [
                                { "id": "a", "text": "Ownership" },
                                { "id": "b", "text": "GC" }
                            ],
                            "correct_id": "a"
                        },
                        "dependency_ids": ["ku-1"],
                        "source_version_ids": []
                    }
                ]
            }]
        });
        fs::write(&fwd_path, serde_json::to_vec(&pkg).unwrap()).unwrap();
        let h = svc.register_native_paths(&[fwd_path]);
        let (st, _) = svc
            .start_import(
                "req-fwd-1",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: vec![h[0].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let (done, _) = svc.process_job(&st.job_ids[0]).unwrap();
        assert_eq!(done.state, "completed");
        let tid = &done.published_topic_ids[0];
        let (ku_deps, linked_deps): (i64, i64) = boot
            .db
            .with_read(Some(&gen), |c, _| {
                let ku_c: i64 = c.query_row(
                    "SELECT COUNT(*) FROM content_dependencies cd JOIN content_revisions cr ON cr.id = cd.owner_revision_id JOIN entities e ON e.id = cr.entity_id WHERE e.topic_id = ?1 AND cd.dep_kind = 'ku'",
                    [tid],
                    |r| r.get(0),
                ).unwrap();
                let li_c: i64 = c.query_row(
                    "SELECT COUNT(*) FROM content_dependencies cd JOIN content_revisions cr ON cr.id = cd.owner_revision_id JOIN entities e ON e.id = cr.entity_id WHERE e.topic_id = ?1 AND cd.dep_kind = 'linked_item'",
                    [tid],
                    |r| r.get(0),
                ).unwrap();
                Ok((ku_c, li_c))
            })
            .unwrap()
            .1;
        assert!(ku_deps >= 2, "expected KU dependencies preserved");
        assert_eq!(linked_deps, 1, "expected linked_item dependency for G-T03 -> Q-T01");

        // H-18: process_job refuses to bypass waiting_duplicate state
        let md = dir.path().join("Multi.md");
        fs::write(&md, "# Chương 1\n## Bài 1\nKhái niệm A là nền tảng.\n## Bài 2\nKhái niệm B là mở rộng.\n").unwrap();
        let hm = svc.register_native_paths(&[md.clone()]);
        let (sm1, _) = svc.start_import("req-m1", Some(&gen), &StartImportPayload {
            handle_ids: vec![hm[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (dm1, _) = svc.process_job(&sm1.job_ids[0]).unwrap();
        assert_eq!(dm1.state, "completed");

        // Second import of identical file enters waiting_duplicate; calling process_job again must keep it waiting_duplicate
        let hm2 = svc.register_native_paths(&[md]);
        let (sm2, _) = svc.start_import("req-m2", Some(&gen), &StartImportPayload {
            handle_ids: vec![hm2[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (wait1, _) = svc.process_job(&sm2.job_ids[0]).unwrap();
        assert_eq!(wait1.state, "waiting_duplicate");
        let (wait2, _) = svc.process_job(&sm2.job_ids[0]).unwrap();
        assert_eq!(wait2.state, "waiting_duplicate");

        // H-13: reprocess_document on multi-lesson topic produces proposals cleanly
        let (props, _) = svc.reprocess_document("req-reproc-multi", Some(&gen), &dm1.published_topic_ids[0], None).unwrap();
        assert!(props.len() >= 2, "expected proposals for both lessons");
    }
}

#[cfg(test)]
#[path = "../../tests/support/antigravity_reprocess.rs"]
mod antigravity_reprocess;
