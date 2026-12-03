use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::settings_policy::{
    compute_next_auto_backup_due_ms, validate_setting_entry, validate_shortcut_binding,
    verify_delete_all_confirmation,
};
use crate::domain::types::{DomainError, EventEnvelope, Id};
use crate::infra::ai::manifest::{find_model_manifest, MODEL_CATALOG};
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime, ModelTestResult, RuntimeState};
use crate::infra::backup::{
    create_backup_archive, prune_auto_backups, validate_restore_archive,
    BackupCreatedReceipt, RestorePreflightReport,
};
use crate::infra::db::{default_settings_map, DbMeta, WriteContext};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSnapshot {
    pub total_bytes: u64,
    pub sources_bytes: u64,
    pub models_bytes: u64,
    pub database_bytes: u64,
    pub cache_bytes: u64,
    pub temp_downloads_bytes: u64,
    pub safety_backups_bytes: u64,
    pub free_bytes: u64,
    pub data_dir: String,
    pub partial_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheClearResult {
    pub removed_bytes_logical: u64,
    pub skipped_bytes: u64,
    pub failed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRowSnapshot {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub filename: String,
    pub revision: String,
    pub expected_bytes: u64,
    pub sha256: String,
    pub quantization: String,
    pub tier_label: String,
    pub size_label: String,
    pub license: String,
    pub manifest_approved: bool,
    pub transfer_state: String,
    pub integrity_state: String,
    pub installation_state: String,
    pub compatibility_state: String,
    pub runtime_state: RuntimeState,
    pub durable_bytes: u64,
    pub is_selected: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteAllImpact {
    pub generation_id: Id,
    pub topics: i64,
    pub chapters: i64,
    pub lessons: i64,
    pub flashcards: i64,
    pub questions: i64,
    pub required_confirmation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsSnapshot {
    pub values: BTreeMap<String, Value>,
    pub data_revision: i64,
}

pub struct SettingsService {
    boot: Arc<AppBootstrap>,
    pub ai_runtime: Arc<LocalAiRuntime>,
}

impl SettingsService {
    pub fn new(boot: Arc<AppBootstrap>, ai_runtime: Arc<LocalAiRuntime>) -> Self {
        Self { boot, ai_runtime }
    }

    pub fn get_settings_snapshot(&self, generation: Option<&str>) -> Result<BTreeMap<String, Value>, DomainError> {
        Ok(self.get_versioned_settings(generation)?.values)
    }

    pub fn get_versioned_settings(&self, generation: Option<&str>) -> Result<SettingsSnapshot, DomainError> {
        Ok(self.settings_versioned_snapshot(generation)?.1)
    }

    pub fn settings_versioned_snapshot(&self,generation: Option<&str>) -> Result<(DbMeta,SettingsSnapshot),DomainError> {
        let (meta, values) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare("SELECT key, value_json FROM settings")
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let mut out = BTreeMap::new();
            for (k, v) in default_settings_map() {
                out.insert(k.to_string(), v);
            }
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            for pair in rows.flatten() {
                if let Ok(parsed) = serde_json::from_str::<Value>(&pair.1) {
                    out.insert(pair.0, parsed);
                }
            }
            Ok(out)
        })?;
        let snapshot=SettingsSnapshot { values, data_revision: meta.data_revision };
        Ok((meta,snapshot))
    }

    pub fn update_settings(
        &self,
        request_id: &str,
        generation: Option<&str>,
        patch: &BTreeMap<String, Value>,
    ) -> Result<(SettingsSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if patch.get("ai.enabled").and_then(|v| v.as_bool()) == Some(false)
            && self.ai_runtime.is_busy()
            && !matches!(
                self.ai_runtime.intent(),
                AiIntent::PendingOffFinish | AiIntent::PendingOffCancel
            )
        {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "AI đang xử lý tác vụ. Hãy dùng tắt AI an toàn.",
                true,
            ));
        }
        for (k, v) in patch {
            validate_setting_entry(k, v)?;
            if k == "backup.folder" {
                if let Some(folder_str) = v.as_str() {
                    if folder_str.trim().is_empty() {
                        return Err(DomainError::invalid_input(
                            "backup.folder",
                            "Thư mục sao lưu không được để trống.",
                        ));
                    }
                    self.boot.ensure_outside_app_dirs(
                        Path::new(folder_str),
                        "Không thể chọn thư mục bên trong vùng dữ liệu ứng dụng.",
                    ).map_err(|mut error| { error.code = "INVALID_BACKUP_DESTINATION".into(); error })?;
                }
            }
        }

        let (_, updated, events) = self.boot.db.with_write(
            request_id,
            generation,
            "update_settings",
            patch,
            |ctx| {
                let now = WriteContext::now_ms();
                let mut changed_keys = Vec::new();
                for (k, v) in patch {
                    let normalized = if k == "shortcuts.overrides" {
                        if let Some(obj) = v.as_object() {
                            let trimmed_map: serde_json::Map<String, Value> = obj
                                .iter()
                                .map(|(ak, av)| {
                                    let next_v = av
                                        .as_str()
                                        .map(|s| Value::String(s.trim().to_string()))
                                        .unwrap_or_else(|| av.clone());
                                    (ak.clone(), next_v)
                                })
                                .collect();
                            Value::Object(trimmed_map)
                        } else {
                            v.clone()
                        }
                    } else {
                        v.clone()
                    };
                    let encoded = serde_json::to_string(&normalized).unwrap_or_else(|_| "null".into());
                    ctx.tx
                        .execute(
                            "INSERT INTO settings (key, value_json, field_rev, updated_at)
                             VALUES (?1, ?2, 1, ?3)
                             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, field_rev = field_rev + 1, updated_at = excluded.updated_at",
                            params![k, &encoded, now],
                        )
                        .map_err(|e| DomainError::new("SETTINGS_SAVE_FAILED", e.to_string(), true))?;
                    changed_keys.push(k.clone());
                }
                ctx.emit_event("settings.changed", json!({ "keys": changed_keys }));
                Ok(changed_keys)
            },
        )?;
        let _ = updated;
        if !events.is_empty() {
            if let Some(rem) = patch.get("advanced.remember_window").and_then(|v| v.as_bool()) {
                self.boot
                    .remember_window
                    .store(rem, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(ai_en) = patch.get("ai.enabled").and_then(|v| v.as_bool()) {
                if !self.ai_runtime.is_busy() {
                    self.ai_runtime
                        .set_intent(if ai_en { AiIntent::On } else { AiIntent::Off });
                }
            }
        }
        let full = self.get_versioned_settings(generation)?;
        Ok((full, events))
    }

    pub fn save_shortcut(
        &self,
        request_id: &str,
        generation: Option<&str>,
        action_id: &str,
        keys: &str,
    ) -> Result<(SettingsSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, _, events) = self.boot.db.with_write(
            request_id,
            generation,
            "save_shortcut",
            &json!({ "action_id": action_id, "keys": keys }),
            |ctx| {
                let cur_raw: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT value_json FROM settings WHERE key = 'shortcuts.overrides'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let mut overrides: HashMap<String, String> = cur_raw
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default();
                validate_shortcut_binding(action_id, keys, &overrides)?;
                overrides.insert(action_id.to_string(), keys.trim().to_string());
                let encoded = serde_json::to_string(&overrides)
                    .map_err(|e| DomainError::new("SETTINGS_SAVE_FAILED", e.to_string(), false))?;
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO settings (key, value_json, field_rev, updated_at)
                         VALUES ('shortcuts.overrides', ?1, 1, ?2)
                         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, field_rev = field_rev + 1, updated_at = excluded.updated_at",
                        params![&encoded, now],
                    )
                    .map_err(|e| DomainError::new("SETTINGS_SAVE_FAILED", e.to_string(), true))?;
                ctx.emit_event("settings.changed", json!({ "keys": ["shortcuts.overrides"] }));
                Ok(true)
            },
        )?;
        let full = self.get_versioned_settings(generation)?;
        Ok((full, events))
    }

    /// Reset all 31 settings to Part O defaults (POP-42), retaining knowledge, FSRS, models, and backups (F3-29).
    pub fn reset_settings(
        &self,
        request_id: &str,
        generation: Option<&str>,
    ) -> Result<(SettingsSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if self.ai_runtime.is_busy() {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "AI đang xử lý tài liệu; vui lòng dừng AI qua POP-36 trước khi đặt lại cài đặt.",
                true,
            ));
        }
        let mut patch = BTreeMap::new();
        for (k, v) in default_settings_map() {
            patch.insert(k.to_string(), v);
        }
        let res = self.update_settings(request_id, generation, &patch)?;
        Ok(res)
    }

    /// Measure real logical bytes across non-overlapping categories with hardlink dedup (Spec F §10.1).
    pub fn get_storage_snapshot(&self) -> Result<StorageSnapshot, DomainError> {
        let active_root = self.boot.db.active_root_dir()?;
        let active_name = active_root.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let mut seen = HashSet::new();
        let sources_bytes = dir_logical_bytes(&active_root.join("sources"), &mut seen);
        let database_bytes = dir_logical_bytes(&active_root.join("database"), &mut seen);
        let models_bytes = dir_logical_bytes(&self.boot.data_dir.join("models"), &mut seen);
        let cache_bytes = dir_logical_bytes(&self.boot.cache_dir, &mut seen);
        let mut retired_bytes = 0u64;
        if let Ok(rd) = fs::read_dir(&self.boot.data_dir) {
            for ent in rd.flatten() {
                let name = ent.file_name();
                let name_str = name.to_string_lossy();
                if (name_str.starts_with("root-") || name_str.starts_with("trash-"))
                    && name_str != active_name
                    && ent.path().is_dir()
                {
                    retired_bytes = retired_bytes.saturating_add(dir_logical_bytes(&ent.path(), &mut seen));
                }
            }
        }
        let temp_downloads_bytes = dir_logical_bytes(&self.boot.data_dir.join("downloads"), &mut seen)
            + dir_logical_bytes(&self.boot.data_dir.join("staging_backup"), &mut seen)
            + dir_logical_bytes(&active_root.join("staging"), &mut seen)
            + dir_logical_bytes(&active_root.join("checkpoints"), &mut seen)
            + retired_bytes;
        let safety_backups_bytes = dir_logical_bytes(&self.boot.data_dir.join("safety_backups"), &mut seen);
        let free_bytes = fs2::available_space(&self.boot.data_dir).unwrap_or(0);

        let total_bytes = sources_bytes
            + database_bytes
            + models_bytes
            + cache_bytes
            + temp_downloads_bytes
            + safety_backups_bytes;

        Ok(StorageSnapshot {
            total_bytes,
            sources_bytes,
            models_bytes,
            database_bytes,
            cache_bytes,
            temp_downloads_bytes,
            safety_backups_bytes,
            free_bytes,
            data_dir: self.boot.data_dir.to_string_lossy().to_string(),
            partial_error: None,
        })
    }

    /// Safely clear ONLY regenerable cache files under `cache_dir` (DAT-04, Spec F §10.1).
    pub fn clear_cache(&self) -> Result<CacheClearResult, DomainError> {
        let mut removed_bytes_logical = 0u64;
        let mut skipped_bytes = 0u64;
        let mut failed_count = 0usize;

        if fs::symlink_metadata(&self.boot.cache_dir).is_ok_and(|m| m.is_dir()) {
            clear_dir_recursive(
                &self.boot.cache_dir,
                &mut removed_bytes_logical,
                &mut skipped_bytes,
                &mut failed_count,
            );
        }
        let lease = self.boot.try_acquire_model_guard().ok();
        clear_quarantined_models(&self.boot.data_dir, lease.is_some(), &mut removed_bytes_logical, &mut skipped_bytes, &mut failed_count);
        Ok(CacheClearResult {
            removed_bytes_logical,
            skipped_bytes,
            failed_count,
        })
    }

    pub fn validate_backup_folder(&self, folder: &Path) -> Result<bool, DomainError> {
        self.boot.ensure_outside_app_dirs(
            folder,
            "Không thể chọn thư mục bên trong dữ liệu ứng dụng làm nơi sao lưu.",
        ).map_err(|mut error| { error.code = "INVALID_BACKUP_DESTINATION".into(); error })?;
        if !folder.is_dir() {
            return Err(DomainError::new("PERMISSION_DENIED", "Thư mục không tồn tại.", false));
        }
        let probe = folder.join(format!(".knowledge-write-probe-{}", Uuid::new_v4()));
        fs::write(&probe, b"ok")
            .map_err(|_| DomainError::new("PERMISSION_DENIED", "Không có quyền ghi vào thư mục này.", false))?;
        let _ = fs::remove_file(&probe);
        Ok(true)
    }

    pub fn start_backup(
        &self,
        dest_path: &Path,
        kind: &str,
        includes_models: bool,
    ) -> Result<BackupCreatedReceipt, DomainError> {
        let _backup_guard = self.boot.try_acquire_backup_guard()?;
        self.boot.require_ready_for_mutation()?;
        let snapshot_gen = self.boot.db.current_meta()?.generation_id;
        let _model_guard = if includes_models {Some(self.boot.try_acquire_model_guard()?)} else {None};
        let receipt = create_backup_archive(&self.boot, dest_path, kind, includes_models)?;
        let req_id = format!("backup-receipt-{}", receipt.backup_id);
        self.boot.db.with_write(
            &req_id,
            Some(&snapshot_gen),
            "record_backup_receipt",
            &json!({ "backup_id": &receipt.backup_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT OR REPLACE INTO backup_receipts
                         (backup_id, kind, archive_path, archive_sha256, size_bytes, includes_models, knowledge_count, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            &receipt.backup_id,
                            kind,
                            &receipt.archive_path,
                            &receipt.archive_sha256,
                            receipt.size_bytes as i64,
                            if includes_models { 1 } else { 0 },
                            receipt.counts.topics,
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(())
            },
        )?;
        Ok(receipt)
    }

    /// Periodic scheduler tick (Spec F §11 & §5):
    /// 1) Executes scheduled auto-backup + retention pruning when due.
    /// 2) Reserves at most 1 daily-review notification per local day when due cards > 0 & time reached.
    ///    Returns `(notification_id, generation_id, title, body)` in `'reserved'` state; caller MUST invoke `finalize_notification_in_generation`.
    pub fn run_scheduled_tick(&self) -> Option<(String, String, String, String)> {
        if self.boot.require_ready_for_mutation().is_err() {
            return None;
        }
        let Ok(settings) = self.get_settings_snapshot(None) else {
            return None;
        };
        let now_ms = chrono::Utc::now().timestamp_millis();

        // 1. Auto-backup scheduler (DST-safe local calendar with 12h guard)
        let backup_enabled = settings.get("backup.enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let backup_folder = settings.get("backup.folder").and_then(|v| v.as_str()).map(|s| s.to_string());
        if backup_enabled {
            if let Some(folder_str) = backup_folder {
                let folder_path = Path::new(&folder_str);
                if folder_path.is_dir() && self.boot.ensure_outside_app_dirs(folder_path, "invalid backup folder").is_ok() {
                    let freq = settings.get("backup.frequency").and_then(|v| v.as_str()).unwrap_or("weekly");
                    let retention = settings.get("backup.retention").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
                    let last_auto_ms: Option<i64> = self
                        .boot
                        .db
                        .with_read(None, |c, _| {
                            Ok(c.query_row("SELECT MAX(created_at) FROM backup_receipts WHERE kind = 'auto'", [], |r| r.get(0)).ok().flatten())
                        })
                        .ok()
                        .and_then(|x| x.1);
                    let due_backup = match last_auto_ms {
                        None => true,
                        Some(last) => {
                            let next_due = compute_next_auto_backup_due_ms(last, Some(last), freq, last);
                            now_ms >= next_due
                        }
                    };
                    if due_backup {
                        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                        let dst = folder_path.join(format!("Knowledge-Auto-{stamp}.knowledgebackup"));
                        if self.start_backup(&dst, "auto", false).is_ok() {
                            prune_auto_backups(folder_path, retention);
                        }
                    }
                }
            }
        }

        // 2. Daily review notification reservation
        if self.boot.require_ready_for_mutation().is_err() {
            return None;
        }
        let notif_enabled = settings.get("notification.enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let daily_enabled = settings.get("notification.daily_review").and_then(|v| v.as_bool()).unwrap_or(false);
        if notif_enabled && daily_enabled {
            let quiet = settings.get("notification.quiet_while_learning").and_then(|v| v.as_bool()).unwrap_or(true);
            let rem_time = settings.get("notification.reminder_local_time").and_then(|v| v.as_str()).unwrap_or("20:00");
            let local_now = chrono::Local::now();
            let now_hhmm = local_now.format("%H:%M").to_string();
            let local_day = local_now.format("%Y-%m-%d").to_string();
            if now_hhmm.as_str() >= rem_time {
                let candidate = self
                    .boot
                    .db
                    .with_read(None, |conn, meta| {
                        let already_handled: bool = conn
                            .query_row(
                                "SELECT EXISTS(SELECT 1 FROM notification_outbox WHERE kind = 'daily_review' AND local_day = ?1 AND state IN ('reserved', 'delivered', 'discarded'))",
                                [&local_day],
                                |r| r.get::<_, i64>(0),
                            )
                            .unwrap_or(0)
                            == 1;
                        let (deferred_count, last_deferred_at): (i64, Option<i64>) = conn
                            .query_row(
                                "SELECT COUNT(*), MAX(created_at) FROM notification_outbox WHERE kind = 'daily_review' AND local_day = ?1 AND state = 'deferred'",
                                [&local_day],
                                |r| Ok((r.get(0)?, r.get(1)?)),
                            )
                            .unwrap_or((0, None));
                        let deferred_capped = deferred_count >= 3
                            || last_deferred_at.is_some_and(|t| now_ms.saturating_sub(t) < 30 * 60 * 1000);
                        let active_session: bool = quiet
                            && conn
                                .query_row("SELECT EXISTS(SELECT 1 FROM learning_sessions WHERE status = 'active')", [], |r| r.get::<_, i64>(0))
                                .unwrap_or(0)
                                == 1;
                        if already_handled || deferred_capped || active_session {
                            return Ok(None);
                        }
                        let due_card_ids: Vec<String> = conn
                            .prepare(
                                "SELECT fs.card_id
                                 FROM flashcard_schedules fs
                                 JOIN entities e ON e.id = fs.card_id AND e.deleted_at IS NULL AND e.status = 'valid'
                                 JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
                                 WHERE fs.due_at <= ?1",
                            )
                            .and_then(|mut st| {
                                st.query_map([now_ms], |r| r.get::<_, String>(0))
                                    .map(|rows| rows.filter_map(Result::ok).collect())
                            })
                            .unwrap_or_default();
                        let mut gate_cache = crate::app_services::learning_service::GateEvalCache::default();
                        let due_cards: i64 = due_card_ids
                            .iter()
                            .filter(|cid| {
                                matches!(
                                    crate::app_services::learning_service::evaluate_entity_gate_cached(
                                        conn,
                                        cid,
                                        &mut gate_cache,
                                    ),
                                    Ok(crate::domain::gate::GateDecision::Eligible)
                                )
                            })
                            .count() as i64;
                        if due_cards > 0 {
                            Ok(Some((meta.generation_id.clone(), due_cards)))
                        } else {
                            Ok(None)
                        }
                    })
                    .ok()
                    .and_then(|(_, x)| x);

                if let Some((gen_id, due_cards)) = candidate {
                    let nid = Uuid::new_v4().to_string();
                    let reserved = self.boot.db.with_write(
                        "",
                        Some(&gen_id),
                        "notification_reserve",
                        &json!({ "local_day": &local_day }),
                        |ctx| {
                            let handled_now: bool = ctx
                                .tx
                                .query_row(
                                    "SELECT EXISTS(SELECT 1 FROM notification_outbox WHERE kind = 'daily_review' AND local_day = ?1 AND state IN ('reserved', 'delivered', 'discarded'))",
                                    [&local_day],
                                    |r| r.get::<_, i64>(0),
                                )
                                .unwrap_or(0)
                                == 1;
                            if handled_now {
                                return Ok(false);
                            }
                            ctx.tx
                                .execute(
                                    "INSERT INTO notification_outbox (id, kind, local_day, state, created_at, delivered_at)
                                     VALUES (?1, 'daily_review', ?2, 'reserved', ?3, NULL)",
                                    params![&nid, &local_day, now_ms],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            Ok(true)
                        },
                    );
                    if let Ok((_, true, _)) = reserved {
                        return Some((
                            nid,
                            gen_id,
                            "Đến giờ ôn tập Knowledge".into(),
                            format!("Bạn có {due_cards} thẻ Flashcard đến hạn hôm nay."),
                        ));
                    }
                }
            }
        }
        None
    }

    /// Finalize reserved notification row after OS notification delivery attempt (DeepAI F5).
    pub fn finalize_notification(&self, notification_id: &str, new_state: &str) {
        self.finalize_notification_in_generation(notification_id, None, new_state);
    }

    pub fn finalize_notification_in_generation(
        &self,
        notification_id: &str,
        expected_generation: Option<&str>,
        new_state: &str,
    ) {
        if self.boot.require_ready_for_mutation().is_err() {
            return;
        }
        let safe_state = match new_state {
            "delivered" | "deferred" | "discarded" => new_state,
            _ => "deferred",
        };
        let now_ms = chrono::Utc::now().timestamp_millis();
        let delivered_at = if safe_state == "delivered" { Some(now_ms) } else { None };
        let _ = self.boot.db.with_write(
            "",
            expected_generation,
            "notification_finalize",
            &json!({ "id": notification_id, "state": safe_state }),
            |ctx| {
                ctx.tx
                    .execute(
                        "UPDATE notification_outbox SET state = ?1, delivered_at = ?2 WHERE id = ?3",
                        params![safe_state, delivered_at, notification_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(())
            },
        );
    }

    pub fn should_send_task_notification(&self) -> bool {
        let Ok(settings) = self.get_settings_snapshot(None) else {
            return false;
        };
        let enabled = settings.get("notification.enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let task_enabled = settings.get("notification.task_completion").and_then(|v| v.as_bool()).unwrap_or(true);
        if !enabled || !task_enabled {
            return false;
        }
        let quiet = settings.get("notification.quiet_while_learning").and_then(|v| v.as_bool()).unwrap_or(true);
        if !quiet {
            return true;
        }
        let active_session = self
            .boot
            .db
            .with_read(None, |c, _| {
                Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM learning_sessions WHERE status = 'active')", [], |r| r.get::<_, i64>(0))
                    .unwrap_or(0)
                    == 1)
            })
            .map(|(_, active)| active)
            .unwrap_or(false);
        !active_session
    }

    pub fn validate_restore_package(&self, archive_path: &Path) -> Result<RestorePreflightReport, DomainError> {
        validate_restore_archive(archive_path)
    }

    fn ensure_no_active_background_work(&self) -> Result<(), DomainError> {
        if self.boot.model_busy.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(DomainError::new("ACTIVE_JOB_CONFLICT","Model đang được sử dụng.",true));
        }
        if self.ai_runtime.is_busy() {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "Không thể thực hiện khi AI Offline đang chạy.",
                true,
            ));
        }
        if self.boot.dl_busy.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "Không thể thực hiện khi đang tải model AI.",
                true,
            ));
        }
        if self.boot.backup_busy.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "Không thể thực hiện khi đang tạo bản sao lưu.",
                true,
            ));
        }
        let (_, has_active_import) = self.boot.db.with_read(None, |conn, _| {
            Ok(conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM import_jobs WHERE state IN ('queued', 'preparing', 'waiting_resource', 'extracting', 'ocr', 'analyzing', 'validating', 'committing', 'cancelling'))",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                == 1)
        })?;
        if has_active_import {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "Không thể thực hiện khi đang có tác vụ nhập tài liệu chạy nền.",
                true,
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn restore_backup(&self, archive_path: &Path) -> Result<(String, String), DomainError> {
        self.restore_backup_transition(archive_path)
            .map(|(_, next, safety)| (next.generation_id, safety))
    }

    pub fn restore_backup_transition(&self, archive_path: &Path) -> Result<(Id, DbMeta, String), DomainError> {
        self.boot.enter_maintenance()?;
        let res = (|| {
            self.ensure_no_active_background_work()?;
            let _model_guard=self.boot.try_acquire_model_guard()?;
            let previous = self.boot.db.current_meta()?.generation_id;
            let (_, safety) = crate::infra::backup::execute_atomic_restore_in_maintenance(&self.boot, archive_path)?;
            let restored = self.get_settings_snapshot(None)?;
            self.ai_runtime.set_intent(if restored.get("ai.enabled").and_then(Value::as_bool)==Some(true) {AiIntent::On} else {AiIntent::Off});
            Ok((previous, self.boot.db.current_meta()?, safety))
        })();
        self.boot.leave_maintenance();
        res
    }

    pub fn get_model_catalog(&self, generation: Option<&str>) -> Result<Vec<ModelRowSnapshot>, DomainError> {
        Ok(self.get_model_catalog_versioned(generation)?.1)
    }

    pub fn get_model_catalog_versioned(&self, generation: Option<&str>) -> Result<(DbMeta,Vec<ModelRowSnapshot>), DomainError> {
        let rt_state = self.ai_runtime.runtime_state();
        let active_model = self.boot.download_model.lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "download lock poisoned", true))?;
        self.boot.db.with_read(generation, |conn, _| {
            let selected_id: Option<String> = conn.query_row("SELECT json_extract(value_json,'$') FROM settings WHERE key='ai.selected_model_id'",
                [], |r| r.get(0)).optional().map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?.flatten();
            let mut out = Vec::new();
            for entry in &MODEL_CATALOG {
                let rec: Option<(String, String, String, String, i64, Option<String>)> = conn
                    .query_row(
                        "SELECT transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, last_error
                         FROM model_installations WHERE model_id = ?1 AND manifest_revision=?2 AND expected_sha256=?3 AND expected_bytes=?4",
                        params![entry.id,entry.revision,entry.sha256,entry.expected_bytes as i64],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                    )
                    .optional().map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;

                let model_file = self.boot.data_dir.join("models").join(entry.id).join(entry.filename);
                let file_present = model_file.is_file();

                let (mut transfer, integrity, installation, compat, durable, mut err) = match rec {
                    Some(r) => (r.0, r.1, if file_present { r.2 } else { "absent".into() }, r.3, r.4 as u64, r.5),
                    None => (
                        "absent".into(),
                        "unchecked".into(),
                        if file_present { "present".into() } else { "absent".into() },
                        "unknown".into(),
                        0,
                        None,
                    ),
                };

                if *active_model != Some(entry.id)
                    && matches!(transfer.as_str(), "downloading" | "verifying")
                {
                    transfer = "failed".into();
                    err = Some("COMMIT_FAILED".into());
                }
                let is_selected = selected_id.as_deref() == Some(entry.id);
                out.push(ModelRowSnapshot {
                    id: entry.id.into(),
                    name: entry.name.into(),
                    repo: entry.repo.into(),
                    filename: entry.filename.into(),
                    revision: entry.revision.into(),
                    expected_bytes: entry.expected_bytes,
                    sha256: entry.sha256.into(),
                    quantization: entry.quantization.into(),
                    tier_label: entry.tier_label.into(),
                    size_label: entry.size_label.into(),
                    license: entry.license.into(),
                    manifest_approved: entry.manifest_approved,
                    transfer_state: transfer,
                    integrity_state: integrity,
                    installation_state: installation,
                    compatibility_state: compat,
                    runtime_state: if is_selected { rt_state } else { RuntimeState::Unloaded },
                    durable_bytes: durable,
                    is_selected,
                    last_error: err,
                });
            }
            Ok(out)
        })
    }

    pub fn test_installed_model(&self, model_id: &str) -> Result<ModelTestResult, DomainError> {
        let _model_guard=self.boot.try_acquire_model_guard()?;
        self.boot.require_ready_for_mutation()?;
        let generation=self.boot.db.current_meta()?.generation_id;
        let entry = find_model_manifest(model_id)
            .ok_or_else(|| DomainError::invalid_input("model_id", "unknown model"))?;
        let model_file = crate::infra::ai::downloader::VerifiedModel::open(&self.boot.data_dir,entry)?
            .ok_or_else(||DomainError::new("MODEL_INCOMPATIBLE","Model file is missing",false))?;
        let res = self.ai_runtime.run_technical_test(&model_file.path(), entry.context_size)?;
        self.boot.require_ready_for_mutation()?;
        self.boot.db.with_write(
            "",
            Some(&generation),
            "model_test_record",
            &json!({ "model_id": entry.id }),
            |ctx| {
                let now = WriteContext::now_ms();
                crate::infra::ai::manifest::record_verified_model(&ctx.tx,entry,&model_file,
                    Some(if res.passed { "compatible" } else { "incompatible" }),now)?;
                Ok(())
            },
        )?;
        Ok(res)
    }

    pub fn delete_installed_model(
        &self,
        request_id: &str,
        generation: Option<&str>,
        model_id: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        // Acquire exclusive guards before checking readiness to prevent races with downloads/backups
        let _backup_guard = self.boot.try_acquire_backup_guard()?;
        if self
            .boot
            .dl_busy
            .compare_exchange(false, true, std::sync::atomic::Ordering::SeqCst, std::sync::atomic::Ordering::SeqCst)
            .is_err()
        {
            return Err(DomainError::new("ACTIVE_JOB_CONFLICT", "Không thể xóa model khi đang tải model.", true));
        }
        struct DlFlagGuard<'a>(&'a std::sync::atomic::AtomicBool);
        impl Drop for DlFlagGuard<'_> {
            fn drop(&mut self) {
                self.0.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _dl_guard = DlFlagGuard(&self.boot.dl_busy);
        let _model_guard = self.boot.try_acquire_model_guard()?;

        self.boot.require_ready_for_mutation()?;
        if self.ai_runtime.is_busy() {
            return Err(DomainError::new("ACTIVE_JOB_CONFLICT", "Không thể xóa model khi AI đang chạy.", true));
        }
        let entry = find_model_manifest(model_id)
            .ok_or_else(|| DomainError::invalid_input("model_id", "unknown model"))?;
        let model_dir = self.boot.data_dir.join("models").join(entry.id);
        let (_, (ok, was_selected), events) = self.boot.db.with_write(
            request_id,
            generation,
            "delete_model",
            &json!({ "model_id": model_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let selected_raw: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT value_json FROM settings WHERE key = 'ai.selected_model_id'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let was_selected = selected_raw
                    .and_then(|s| serde_json::from_str::<Option<String>>(&s).ok())
                    .flatten()
                    .as_deref()
                    == Some(model_id);
                ctx.tx
                    .execute("DELETE FROM model_installations WHERE model_id = ?1", [model_id])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if was_selected {
                    ctx.tx
                        .execute("UPDATE settings SET value_json = 'null', field_rev = field_rev + 1, updated_at = ?1 WHERE key = 'ai.selected_model_id'", [now])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.tx
                        .execute("UPDATE settings SET value_json = 'false', field_rev = field_rev + 1, updated_at = ?1 WHERE key = 'ai.enabled'", [now])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.emit_event("settings.changed", json!({ "keys": ["ai.selected_model_id", "ai.enabled"] }));
                }
                ctx.emit_event("data.storage_changed", json!({ "category": "models" }));
                Ok((true, was_selected))
            },
        )?;
        if !events.is_empty() && was_selected {
            self.ai_runtime.set_intent(AiIntent::Off);
        }
        // On idempotent replay (events.is_empty()), only delete on-disk directory if DB confirms model is absent
        let still_present = if events.is_empty() {
            self.boot
                .db
                .with_read(generation, |conn, _| {
                    Ok(conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM model_installations WHERE model_id = ?1 AND installation_state = 'present')",
                            [model_id],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap_or(0)
                        == 1)
                })
                .map(|(_, present)| present)
                .unwrap_or(false)
        } else {
            false
        };
        if !still_present && model_dir.exists() {
            fs::remove_dir_all(&model_dir)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        }
        Ok((ok, events))
    }

    pub fn get_delete_knowledge_impact(&self, generation: Option<&str>) -> Result<DeleteAllImpact, DomainError> {
        Ok(self.get_delete_knowledge_impact_versioned(generation)?.1)
    }

    pub fn get_delete_knowledge_impact_versioned(&self,generation:Option<&str>) -> Result<(DbMeta,DeleteAllImpact),DomainError> {
        self.boot.db.with_read(generation, |conn, meta| {
            let locale: Option<String> = conn.query_row("SELECT json_extract(value_json,'$') FROM settings WHERE key='appearance.locale'",
                [], |r| r.get(0)).optional().map_err(|e| DomainError::new("READ_FAILED",e.to_string(),true))?;
            Ok(DeleteAllImpact {
                generation_id: meta.generation_id.clone(),
                topics: conn.query_row("SELECT COUNT(*) FROM topics WHERE deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                chapters: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'chapter' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                lessons: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'lesson' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                flashcards: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'flashcard' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                questions: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'question' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                required_confirmation: if locale.as_deref() == Some("en") { "DELETE".into() } else { "XÓA".into() },
            })
        })
    }

    /// Delete ALL knowledge cleanly (POP-43, Spec F §15):
    /// Verifies typed XÓA/DELETE (NFC+trim), swaps to a brand-new generation root preserving Settings,
    /// Models, and Backups while completely clearing topics/sources/history/FSRS/jobs/FTS!
    #[cfg(test)]
    pub fn delete_all_knowledge(&self, typed_confirmation: &str) -> Result<Id, DomainError> {
        self.delete_all_knowledge_transition(typed_confirmation)
            .map(|(_, next)| next.generation_id)
    }

    pub fn delete_all_knowledge_transition(&self, typed_confirmation: &str) -> Result<(Id, DbMeta), DomainError> {
        let expected = self.boot.db.current_meta()?.generation_id;
        self.delete_all_knowledge_transition_checked(typed_confirmation, &expected)
    }

    pub fn delete_all_knowledge_transition_checked(&self, typed_confirmation: &str, expected_generation: &str) -> Result<(Id, DbMeta), DomainError> {
        self.boot.enter_maintenance()?;
        let res = (|| {
            self.ensure_no_active_background_work()?;
            let _model_guard=self.boot.try_acquire_model_guard()?;
            let previous = self.boot.db.current_meta()?.generation_id;
            if expected_generation != previous {
                return Err(DomainError::new("STALE_GENERATION","Xác nhận xóa thuộc thế hệ dữ liệu cũ.",true));
            }
            let settings = self.get_settings_snapshot(None)?;
            let locale = settings.get("appearance.locale").and_then(|v| v.as_str()).unwrap_or("vi");
            if !verify_delete_all_confirmation(typed_confirmation, locale) {
                return Err(DomainError::new(
                    "INVALID_CONFIRMATION",
                    "Chuỗi xác nhận không khớp (nhập đúng XÓA / DELETE).",
                    false,
                ));
            }
            // Snapshot preserved model installations and backup receipts inside maintenance barrier (H4/M11)
            let (_, (preserved_models, preserved_backups)) = self.boot.db.with_read(None, |conn, _| {
                let mut m_stmt = conn
                    .prepare(
                        "SELECT model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state,
                                integrity_state, installation_state, compatibility_state, durable_bytes,
                                etag, last_error, updated_at
                         FROM model_installations",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let models: Vec<(String, String, String, i64, String, String, String, String, i64, Option<String>, Option<String>, i64)> = m_stmt
                    .query_map([], |r| {
                        Ok((
                            r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                            r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?,
                        ))
                    })
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();

                let mut b_stmt = conn
                    .prepare(
                        "SELECT backup_id, kind, archive_path, archive_sha256, size_bytes,
                                includes_models, knowledge_count, created_at
                         FROM backup_receipts",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let backups: Vec<(String, String, String, String, i64, i64, i64, i64)> = b_stmt
                    .query_map([], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
                    })
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();
                Ok((models, backups))
            })?;

            let new_gen = Uuid::new_v4().to_string();
            let new_root = format!("root-{new_gen}");
            let now = WriteContext::now_ms();
            // Populate preserved user settings, models, and backup receipts atomically BEFORE swapping pointer & retiring old root
            let swap_res = self.boot.swap_data_root(&new_root, &new_gen, |conn| {
                let tx = conn
                    .transaction()
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                for (k, v) in &settings {
                    let encoded = serde_json::to_string(v).unwrap_or_else(|_| "null".into());
                    tx.execute(
                        "INSERT OR REPLACE INTO settings (key, value_json, field_rev, updated_at) VALUES (?1, ?2, 1, ?3)",
                        params![k, encoded, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }
                for (mid, rev, sha, exp_b, t_st, i_st, ins_st, c_st, dur_b, etag, last_err, upd) in &preserved_models {
                    tx.execute(
                        "INSERT OR REPLACE INTO model_installations
                         (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state,
                          integrity_state, installation_state, compatibility_state, durable_bytes,
                          etag, last_error, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                        params![mid, rev, sha, exp_b, t_st, i_st, ins_st, c_st, dur_b, etag, last_err, upd],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }
                for (bid, kind, path, sha, sz, inc_m, k_cnt, cr) in &preserved_backups {
                    tx.execute(
                        "INSERT OR REPLACE INTO backup_receipts
                         (backup_id, kind, archive_path, archive_sha256, size_bytes,
                          includes_models, knowledge_count, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![bid, kind, path, sha, sz, inc_m, k_cnt, cr],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }
                tx.commit()
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(())
            });
            let meta = match swap_res {
                Ok(m) => m,
                Err(e) => {
                    if e.code != "RESTORE_RECOVERY_REQUIRED" {
                        let _ = fs::remove_dir_all(self.boot.data_dir.join(&new_root));
                    }
                    return Err(e);
                }
            };
            // Also wipe cached external copies of previously imported documents (M-06)
            if self.boot.cache_dir.is_dir() {
                if let Ok(rd) = fs::read_dir(&self.boot.cache_dir) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.is_dir() {
                            let _ = fs::remove_dir_all(&p);
                        } else {
                            let _ = fs::remove_file(&p);
                        }
                    }
                }
            }
            Ok((previous, meta))
        })();
        self.boot.leave_maintenance();
        res
    }
}

fn dir_logical_bytes(dir: &Path, seen_inodes: &mut HashSet<(u64, u64)>) -> u64 {
    if !dir.is_dir() {
        return 0;
    }
    let mut sum = 0u64;
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue; // Never traverse symlinks (Spec F §10.1)
        }
        if meta.is_dir() {
            sum = sum.saturating_add(dir_logical_bytes(&p, seen_inodes));
        } else if meta.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if !seen_inodes.insert((meta.dev(), meta.ino())) {
                    continue;
                }
            }
            sum = sum.saturating_add(meta.len());
        }
    }
    sum
}

// Work relative to opened directory descriptors so a replaced parent cannot
// redirect the unlink to a source, installed model, or external directory.
fn clear_quarantined_models(data: &Path, idle: bool, removed: &mut u64, skipped: &mut u64, failed: &mut usize) {
    use rustix::fs::{openat, statat, unlinkat, AtFlags, Dir, FileType, Mode, OFlags, CWD};
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let result = (|| -> rustix::io::Result<()> {
        let root = openat(CWD, data, flags, Mode::empty())?;
        let downloads = openat(&root, "downloads", flags, Mode::empty())?;
        let quarantine = openat(&downloads, "quarantine", flags, Mode::empty())?;
        for item in Dir::read_from(&quarantine)? {
            let item = match item { Ok(item) => item, Err(_) => { *failed += 1; continue; } };
            let name = item.file_name();
            if !name.to_bytes().ends_with(b".quarantined") { continue; }
            let Ok(stat) = statat(&quarantine, name, AtFlags::SYMLINK_NOFOLLOW) else { *failed += 1; continue; };
            let size = stat.st_size.max(0) as u64;
            if !idle || FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
                *skipped += size;
            } else if unlinkat(&quarantine, name, AtFlags::empty()).is_ok() {
                *removed += size;
            } else {
                *failed += 1;
                *skipped += size;
            }
        }
        Ok(())
    })();
    if result.is_err_and(|e| e != rustix::io::Errno::NOENT) { *failed += 1; }
}

fn clear_dir_recursive(dir: &Path, removed: &mut u64, skipped: &mut u64, failed: &mut usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            *skipped += meta.len();
            continue;
        }
        if meta.is_dir() {
            clear_dir_recursive(&p, removed, skipped, failed);
            let _ = fs::remove_dir(&p);
        } else if meta.is_file() {
            let sz = meta.len();
            match fs::remove_file(&p) {
                Ok(()) => *removed += sz,
                Err(_) => {
                    *skipped += sz;
                    *failed += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_services::library_service::LibraryService;
    use tempfile::tempdir;

    #[test]
    fn backup_restore_fault_injection_and_delete_all_preserve_settings() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let lib = LibraryService::new(boot.clone());
        let rt = Arc::new(LocalAiRuntime::new());
        let set_svc = SettingsService::new(boot.clone(), rt);

        // 1. Update setting + create topic + create cache file
        let gen1 = boot.db.current_meta().unwrap().generation_id;
        let mut patch = BTreeMap::new();
        patch.insert("appearance.theme".into(), json!("dark"));
        set_svc.update_settings("rs-1", Some(&gen1), &patch).unwrap();
        lib.create_topic("rt-1", Some(&gen1), "Chủ đề Quan Trọng", "Mô tả", None).unwrap();
        fs::write(dir.path().join("cache").join("thumb.png"), vec![1u8; 4096]).unwrap();

        let storage = set_svc.get_storage_snapshot().unwrap();
        assert!(storage.cache_bytes >= 4096);
        assert!(storage.free_bytes > 0);
        let cleared = set_svc.clear_cache().unwrap();
        assert!(cleared.removed_bytes_logical >= 4096);

        // 2. Create verified ZIP64 .knowledgebackup outside data_dir
        let backup_file = dir.path().join("Knowledge-Backup-Test.knowledgebackup");
        let receipt = set_svc.start_backup(&backup_file, "manual", false).unwrap();
        assert_eq!(receipt.counts.topics, 1);

        // 3. Delete-All requires exact XÓA, bumps generation, wipes topics, retires old root-v1 (F1), preserves dark theme!
        assert!(set_svc.delete_all_knowledge("wrong").is_err());
        let gen2 = set_svc.delete_all_knowledge("  XÓA ").unwrap();
        assert_ne!(gen2, gen1);
        assert!(!dir.path().join("data").join("root-v1").exists());
        assert_eq!(lib.get_library_snapshot(Some(&gen2), None, None).unwrap().len(), 0);
        assert_eq!(set_svc.get_settings_snapshot(Some(&gen2)).unwrap()["appearance.theme"], json!("dark"));

        // 4. Atomic Restore brings topic back under brand-new gen3 + creates mandatory safety backup!
        let (gen3, safety_path) = set_svc.restore_backup(&backup_file).unwrap();
        assert_ne!(gen3, gen2);
        assert!(Path::new(&safety_path).is_file());
        let restored_topics = lib.get_library_snapshot(Some(&gen3), None, None).unwrap();
        assert_eq!(restored_topics.len(), 1);
        assert_eq!(restored_topics[0].title, "Chủ đề Quan Trọng");

        // 5. Fault injection: corrupt byte in backup archive MUST fail preflight & never touch live DB
        let corrupt = dir.path().join("corrupt.knowledgebackup");
        let mut raw = fs::read(&backup_file).unwrap();
        raw[0] ^= 0xFF;
        fs::write(&corrupt, &raw).unwrap();
        assert!(set_svc.validate_restore_package(&corrupt).is_err());

        // 6. Verify notification outbox finalize_notification (F5)
        let now_ms = chrono::Utc::now().timestamp_millis();
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute(
                "INSERT INTO notification_outbox (id, kind, local_day, state, created_at, delivered_at)
                 VALUES ('n1', 'daily_review', '2026-11-25', 'reserved', ?1, NULL)",
                params![now_ms],
            )
            .unwrap();
        }
        set_svc.finalize_notification("n1", "discarded");
        let state_after: String = boot
            .db
            .with_read(None, |c, _| {
                Ok(c.query_row("SELECT state FROM notification_outbox WHERE id = 'n1'", [], |r| r.get(0)).unwrap())
            })
            .unwrap()
            .1;
        assert_eq!(state_after, "discarded");

        // 7. Verify restore rollback leaves live models/ untouched & cleans orphaned root-* on corrupt sqlite (F6)
        let live_model = dir.path().join("data").join("models").join("live.gguf");
        fs::create_dir_all(live_model.parent().unwrap()).unwrap();
        fs::write(&live_model, b"LIVE_MODEL_BYTES").unwrap();

        let bad_pkg = dir.path().join("bad-db-restore.knowledgebackup");
        {
            use sha2::{Digest, Sha256};
            use std::io::Write;
            let sqlite_bad = b"NOT_A_VALID_SQLITE_FILE".to_vec();
            let model_bad = b"CORRUPTED_OVERRIDE".to_vec();
            let mut h_db = Sha256::new();
            h_db.update(&sqlite_bad);
            let sha_db = hex::encode(h_db.finalize());
            let mut h_m = Sha256::new();
            h_m.update(&model_bad);
            let sha_m = hex::encode(h_m.finalize());

            let manifest = json!({
                "format_version": 1,
                "backup_id": "b-f6",
                "kind": "manual",
                "created_at": now_ms,
                "database_generation_id": "g-old",
                "schema_version": 1,
                "includes_models": true,
                "counts": { "topics": 0, "chapters": 0, "lessons": 0, "flashcards": 0, "questions": 0 },
                "entries": [
                    { "relative_path": "database/snapshot.sqlite", "sha256": sha_db, "byte_length": sqlite_bad.len() },
                    { "relative_path": "models/live.gguf", "sha256": sha_m, "byte_length": model_bad.len() }
                ]
            });
            let f = fs::File::create(&bad_pkg).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
            zw.start_file("database/snapshot.sqlite", opts).unwrap();
            zw.write_all(&sqlite_bad).unwrap();
            zw.start_file("models/live.gguf", opts).unwrap();
            zw.write_all(&model_bad).unwrap();
            zw.finish().unwrap();
        }
        assert!(set_svc.restore_backup(&bad_pkg).is_err());
        assert_eq!(fs::read(&live_model).unwrap(), b"LIVE_MODEL_BYTES");
        let active_name = boot.db.active_root_dir().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        let leftover_roots: Vec<_> = fs::read_dir(dir.path().join("data"))
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("root-") && n != &active_name)
            .collect();
        assert!(leftover_roots.is_empty(), "failed restore left orphaned roots: {leftover_roots:?}");
    }

    #[test]
    fn build_metadata_uses_the_released_version() {
        // About (menu.rs) and the backup manifest both read CARGO_PKG_VERSION.
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.3");
    }

    #[test]
    fn delete_all_preserves_models_and_backup_receipts_and_blocks_internal_backup_dest() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let set_svc = SettingsService::new(boot.clone(), Arc::new(LocalAiRuntime::new()));

        // Validate backup folder inside app data dir is rejected (H7)
        let inside = dir.path().join("data").join("nested_backup");
        fs::create_dir_all(&inside).unwrap();
        assert_eq!(
            set_svc.validate_backup_folder(&inside).unwrap_err().code,
            "INVALID_BACKUP_DESTINATION"
        );
        let blocked_archive = inside.join("nested.knowledgebackup");
        assert_eq!(
            set_svc.start_backup(&blocked_archive, "manual", false).unwrap_err().code,
            "INVALID_BACKUP_DESTINATION"
        );
        assert!(!blocked_archive.exists(), "a rejected destination must not receive an archive");

        // Seed model installation + backup receipt then delete_all_knowledge (H4)
        let now_ms = WriteContext::now_ms();
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute(
                "INSERT INTO model_installations
                 (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state,
                  integrity_state, installation_state, compatibility_state, durable_bytes, updated_at)
                 VALUES ('qwen3-0.6b', 'rev1', 'abcd', 100, 'completed', 'verified', 'present', 'compatible', 100, ?1)",
                params![now_ms],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO backup_receipts
                 (backup_id, kind, archive_path, archive_sha256, size_bytes, includes_models, knowledge_count, created_at)
                 VALUES ('bk-keep-1', 'manual', '/tmp/a.kbackup', 'deadbeef', 1234, 0, 1, ?1)",
                params![now_ms],
            )
            .unwrap();
        }

        let new_gen = set_svc.delete_all_knowledge("XÓA").unwrap();
        let (model_cnt, bk_cnt): (i64, i64) = boot
            .db
            .with_read(Some(&new_gen), |c, _| {
                let m: i64 = c.query_row("SELECT COUNT(*) FROM model_installations WHERE model_id = 'qwen3-0.6b'", [], |r| r.get(0)).unwrap();
                let b: i64 = c.query_row("SELECT COUNT(*) FROM backup_receipts WHERE backup_id = 'bk-keep-1'", [], |r| r.get(0)).unwrap();
                Ok((m, b))
            })
            .unwrap()
            .1;
        assert_eq!(model_cnt, 1, "model_installations must survive delete_all_knowledge");
        assert_eq!(bk_cnt, 1, "backup_receipts must survive delete_all_knowledge");
    }

    #[test]
    fn regression_wave1_cache_wipe_shortcut_replay_and_backup_integrity() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let set_svc = SettingsService::new(boot.clone(), Arc::new(LocalAiRuntime::new()));

        // M-06: delete_all_knowledge clears cache_dir files
        let stale_cache = dir.path().join("cache").join("open_external").join("leaked.pdf");
        fs::create_dir_all(stale_cache.parent().unwrap()).unwrap();
        fs::write(&stale_cache, b"SECRET_PDF").unwrap();
        let gen2 = set_svc.delete_all_knowledge("XÓA").unwrap();
        assert!(!stale_cache.exists(), "delete_all_knowledge must wipe cache_dir");

        // M-02: save_shortcut single-tx + idempotent replay
        let (s1, _) = set_svc.save_shortcut("r-sc-1", Some(&gen2), "nav.search", "⌘ ⇧ F").unwrap();
        let (s2, _) = set_svc.save_shortcut("r-sc-1", Some(&gen2), "nav.search", "⌘ ⇧ F").unwrap();
        assert_eq!(s1.values["shortcuts.overrides"]["nav.search"], json!("⌘ ⇧ F"));
        assert_eq!(s2.values["shortcuts.overrides"]["nav.search"], json!("⌘ ⇧ F"));

        // H-02: backup with non-content-addressed source path or non-catalog model is rejected
        let now_ms = WriteContext::now_ms();
        let bad_src_pkg = dir.path().join("bad-source-path.knowledgebackup");
        {
            use sha2::{Digest, Sha256};
            use std::io::Write;
            let blob = b"fake-blob";
            let sha = hex::encode(Sha256::digest(blob));
            let manifest = json!({
                "format_version": 1,
                "backup_id": "b-h02",
                "kind": "manual",
                "created_at": now_ms,
                "database_generation_id": "g-old",
                "schema_version": 1,
                "includes_models": false,
                "counts": { "topics": 0, "chapters": 0, "lessons": 0, "flashcards": 0, "questions": 0 },
                "entries": [
                    { "relative_path": "sources/not-a-sha-name", "sha256": sha, "byte_length": blob.len() }
                ]
            });
            let f = fs::File::create(&bad_src_pkg).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
            zw.start_file("sources/not-a-sha-name", opts).unwrap();
            zw.write_all(blob).unwrap();
            zw.finish().unwrap();
        }
        assert!(set_svc.validate_restore_package(&bad_src_pkg).is_err());

        // H-03: restored backup reconciles active learning_sessions -> paused & running import_jobs -> interrupted
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute(
                "INSERT INTO import_batches (id, request_id, target_mode, created_at)
                 VALUES ('b1', 'req-b1', 'separate', ?1)",
                params![now_ms],
            ).unwrap();
            conn.execute(
                "INSERT INTO import_jobs (id, batch_id, source_display_name, source_format, stage, state, job_version, created_at, updated_at)
                 VALUES ('j-active', 'b1', 'a.md', 'markdown', 'extracting', 'extracting', 1, ?1, ?1)",
                params![now_ms],
            ).unwrap();
            conn.execute(
                "INSERT INTO learning_sessions (id, session_key, scope_kind, mode, submode, status, lease_id, planned_count, cursor_index, active_duration_ms, session_version, started_at, last_interaction_at)
                 VALUES ('s-active', 'k1', 'global', 'flashcard', 'due', 'active', 'lease-1', 1, 0, 0, 1, ?1, ?1)",
                params![now_ms],
            ).unwrap();
        }
        let bk_path = dir.path().join("reconcile-test.knowledgebackup");
        // Manually create backup via infra::backup directly so we can snapshot active rows
        let receipt = crate::infra::backup::create_backup_archive(&boot, &bk_path, "manual", false).unwrap();
        assert_eq!(receipt.counts.topics, 0);
        // Mark current live rows idle so restore isn't blocked by live active job/session
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute("UPDATE import_jobs SET state = 'cancelled' WHERE id = 'j-active'", []).unwrap();
            conn.execute("UPDATE learning_sessions SET status = 'paused', lease_id = NULL WHERE id = 's-active'", []).unwrap();
        }
        let (gen3, _) = set_svc.restore_backup(&bk_path).unwrap();
        let (j_state, s_status): (String, String) = boot
            .db
            .with_read(Some(&gen3), |c, _| {
                let js: String = c.query_row("SELECT state FROM import_jobs WHERE id = 'j-active'", [], |r| r.get(0)).unwrap();
                let ss: String = c.query_row("SELECT status FROM learning_sessions WHERE id = 's-active'", [], |r| r.get(0)).unwrap();
                Ok((js, ss))
            })
            .unwrap()
            .1;
        assert_eq!(j_state, "interrupted");
        assert_eq!(s_status, "paused");

        // POP-36 regression: direct ai.enabled=false while busy rejects ACTIVE_JOB_CONFLICT,
        // while PendingOffFinish / PendingOffCancel armed by request_ai_shutdown succeeds.
        set_svc.ai_runtime.set_state_for_test(crate::infra::ai::runtime::RuntimeState::Running);
        set_svc.ai_runtime.set_intent(AiIntent::On);
        let mut off_patch = BTreeMap::new();
        off_patch.insert("ai.enabled".to_string(), json!(false));
        assert_eq!(
            set_svc.update_settings("req-ai-off-conflict", Some(&gen3), &off_patch).unwrap_err().code,
            "ACTIVE_JOB_CONFLICT"
        );
        set_svc.ai_runtime.set_intent(AiIntent::PendingOffFinish);
        let (snap_off, _) = set_svc
            .update_settings("req-ai-off-safe", Some(&gen3), &off_patch)
            .unwrap();
        assert_eq!(snap_off.values["ai.enabled"], json!(false));
        set_svc.ai_runtime.set_state_for_test(crate::infra::ai::runtime::RuntimeState::Unloaded);
    }
}
