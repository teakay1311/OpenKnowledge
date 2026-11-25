use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::settings_policy::{
    validate_setting_entry, validate_shortcut_binding, verify_delete_all_confirmation,
};
use crate::domain::types::{DomainError, EventEnvelope, Id};
use crate::infra::ai::manifest::{find_model_manifest, MODEL_CATALOG};
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime, ModelTestResult, RuntimeState};
use crate::infra::backup::{
    create_backup_archive, execute_atomic_restore, prune_auto_backups, validate_restore_archive,
    BackupCreatedReceipt, RestorePreflightReport,
};
use crate::infra::db::{default_settings_map, WriteContext};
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
    pub topics: i64,
    pub chapters: i64,
    pub lessons: i64,
    pub flashcards: i64,
    pub questions: i64,
    pub required_confirmation: String,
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
        let (_, map) = self.boot.db.with_read(generation, |conn, _| {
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
        Ok(map)
    }

    pub fn update_settings(
        &self,
        request_id: &str,
        generation: Option<&str>,
        patch: &BTreeMap<String, Value>,
    ) -> Result<(BTreeMap<String, Value>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        for (k, v) in patch {
            validate_setting_entry(k, v)?;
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
                    let encoded = serde_json::to_string(v).unwrap_or_else(|_| "null".into());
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
        let full = self.get_settings_snapshot(generation)?;
        Ok((full, events))
    }

    pub fn save_shortcut(
        &self,
        request_id: &str,
        generation: Option<&str>,
        action_id: &str,
        keys: &str,
    ) -> Result<(BTreeMap<String, Value>, Vec<EventEnvelope<Value>>), DomainError> {
        let cur = self.get_settings_snapshot(generation)?;
        let mut overrides: HashMap<String, String> = cur
            .get("shortcuts.overrides")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        validate_shortcut_binding(action_id, keys, &overrides)?;
        overrides.insert(action_id.to_string(), keys.trim().to_string());
        let mut patch = BTreeMap::new();
        patch.insert("shortcuts.overrides".into(), serde_json::to_value(&overrides).unwrap());
        self.update_settings(request_id, generation, &patch)
    }

    /// Reset all 31 settings to Part O defaults (POP-42), retaining knowledge, FSRS, models, and backups (F3-29).
    pub fn reset_settings(
        &self,
        request_id: &str,
        generation: Option<&str>,
    ) -> Result<(BTreeMap<String, Value>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if self.ai_runtime.is_busy() {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "AI đang xử lý tài liệu; vui lòng dừng AI qua POP-36 trước khi đặt lại cài đặt.",
                true,
            ));
        }
        self.ai_runtime.set_intent(AiIntent::Off);
        let mut patch = BTreeMap::new();
        for (k, v) in default_settings_map() {
            patch.insert(k.to_string(), v);
        }
        self.update_settings(request_id, generation, &patch)
    }

    /// Measure real logical bytes across non-overlapping categories with hardlink dedup (Spec F §10.1).
    pub fn get_storage_snapshot(&self) -> Result<StorageSnapshot, DomainError> {
        let active_root = self.boot.db.active_root_dir()?;
        let mut seen = HashSet::new();
        let sources_bytes = dir_logical_bytes(&active_root.join("sources"), &mut seen);
        let database_bytes = dir_logical_bytes(&active_root.join("database"), &mut seen);
        let models_bytes = dir_logical_bytes(&self.boot.data_dir.join("models"), &mut seen);
        let cache_bytes = dir_logical_bytes(&self.boot.cache_dir, &mut seen);
        let temp_downloads_bytes = dir_logical_bytes(&self.boot.data_dir.join("downloads"), &mut seen)
            + dir_logical_bytes(&active_root.join("staging"), &mut seen)
            + dir_logical_bytes(&active_root.join("checkpoints"), &mut seen);
        let safety_backups_bytes = dir_logical_bytes(&self.boot.data_dir.join("safety_backups"), &mut seen);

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
            data_dir: self.boot.data_dir.to_string_lossy().to_string(),
            partial_error: None,
        })
    }

    /// Safely clear ONLY regenerable cache files under `cache_dir` (DAT-04, Spec F §10.1).
    pub fn clear_cache(&self) -> Result<CacheClearResult, DomainError> {
        let mut removed_bytes_logical = 0u64;
        let mut skipped_bytes = 0u64;
        let mut failed_count = 0usize;

        if self.boot.cache_dir.is_dir() {
            clear_dir_recursive(
                &self.boot.cache_dir,
                &mut removed_bytes_logical,
                &mut skipped_bytes,
                &mut failed_count,
            );
        }
        Ok(CacheClearResult {
            removed_bytes_logical,
            skipped_bytes,
            failed_count,
        })
    }

    pub fn validate_backup_folder(&self, folder: &Path) -> Result<bool, DomainError> {
        if folder.starts_with(&self.boot.data_dir) {
            return Err(DomainError::new(
                "INVALID_INPUT",
                "Không thể chọn thư mục bên trong dữ liệu ứng dụng làm nơi sao lưu.",
                false,
            ));
        }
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
        self.boot.require_ready_for_mutation()?;
        let receipt = create_backup_archive(&self.boot, dest_path, kind, includes_models)?;
        let conn = self.boot.db.lock_writer()?;
        let now = WriteContext::now_ms();
        let _ = conn.execute(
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
        );
        Ok(receipt)
    }

    /// Periodic scheduler tick (Spec F §11 & §5):
    /// 1) Executes scheduled auto-backup + retention pruning when due.
    /// 2) Reserves at most 1 daily-review notification per local day when due cards > 0 & time reached.
    pub fn run_scheduled_tick(&self) -> Option<(String, String)> {
        let Ok(settings) = self.get_settings_snapshot(None) else {
            return None;
        };
        let now_ms = chrono::Utc::now().timestamp_millis();

        // 1. Auto-backup scheduler
        let backup_enabled = settings.get("backup.enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let backup_folder = settings.get("backup.folder").and_then(|v| v.as_str()).map(|s| s.to_string());
        if backup_enabled {
            if let Some(folder_str) = backup_folder {
                let folder_path = Path::new(&folder_str);
                if folder_path.is_dir() && !folder_path.starts_with(&self.boot.data_dir) {
                    let freq = settings.get("backup.frequency").and_then(|v| v.as_str()).unwrap_or("weekly");
                    let retention = settings.get("backup.retention").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
                    let interval_ms: i64 = if freq == "daily" { 86_400_000 } else { 7 * 86_400_000 };
                    let last_auto_ms: Option<i64> = self
                        .boot
                        .db
                        .with_read(None, |c, _| {
                            Ok(c.query_row("SELECT MAX(created_at) FROM backup_receipts WHERE kind = 'auto'", [], |r| r.get(0)).ok().flatten())
                        })
                        .ok()
                        .and_then(|x| x.1);
                    let due_backup = last_auto_ms.map(|t| now_ms - t >= interval_ms).unwrap_or(true);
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
        let notif_enabled = settings.get("notification.enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let daily_enabled = settings.get("notification.daily_review").and_then(|v| v.as_bool()).unwrap_or(false);
        if notif_enabled && daily_enabled {
            let quiet = settings.get("notification.quiet_while_learning").and_then(|v| v.as_bool()).unwrap_or(true);
            let rem_time = settings.get("notification.reminder_local_time").and_then(|v| v.as_str()).unwrap_or("20:00");
            let local_now = chrono::Local::now();
            let now_hhmm = local_now.format("%H:%M").to_string();
            let local_day = local_now.format("%Y-%m-%d").to_string();
            if now_hhmm.as_str() >= rem_time {
                if let Ok(conn) = self.boot.db.lock_writer() {
                    let already_sent: bool = conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM notification_outbox WHERE kind = 'daily_review' AND local_day = ?1)",
                            [&local_day],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap_or(0)
                        == 1;
                    let active_session: bool = quiet
                        && conn
                            .query_row("SELECT EXISTS(SELECT 1 FROM learning_sessions WHERE status = 'active')", [], |r| r.get::<_, i64>(0))
                            .unwrap_or(0)
                            == 1;
                    let due_cards: i64 = conn
                        .query_row("SELECT COUNT(*) FROM flashcard_schedules WHERE due_at <= ?1", [now_ms], |r| r.get(0))
                        .unwrap_or(0);
                    if !already_sent && !active_session && due_cards > 0 {
                        let nid = Uuid::new_v4().to_string();
                        let _ = conn.execute(
                            "INSERT INTO notification_outbox (id, kind, local_day, state, created_at, delivered_at)
                             VALUES (?1, 'daily_review', ?2, 'delivered', ?3, ?3)",
                            params![&nid, &local_day, now_ms],
                        );
                        return Some((
                            "Đến giờ ôn tập Knowledge".into(),
                            format!("Bạn có {due_cards} thẻ Flashcard đến hạn hôm nay."),
                        ));
                    }
                }
            }
        }
        None
    }

    pub fn validate_restore_package(&self, archive_path: &Path) -> Result<RestorePreflightReport, DomainError> {
        validate_restore_archive(archive_path)
    }

    pub fn restore_backup(&self, archive_path: &Path) -> Result<(String, String), DomainError> {
        execute_atomic_restore(&self.boot, archive_path)
    }

    pub fn get_model_catalog(&self, generation: Option<&str>) -> Result<Vec<ModelRowSnapshot>, DomainError> {
        let settings = self.get_settings_snapshot(generation)?;
        let selected_id = settings.get("ai.selected_model_id").and_then(|v| v.as_str()).map(|s| s.to_string());
        let rt_state = self.ai_runtime.runtime_state();

        let (_, rows) = self.boot.db.with_read(generation, |conn, _| {
            let mut out = Vec::new();
            for entry in &MODEL_CATALOG {
                let rec: Option<(String, String, String, String, i64, Option<String>)> = conn
                    .query_row(
                        "SELECT transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, last_error
                         FROM model_installations WHERE model_id = ?1",
                        [entry.id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                    )
                    .optional()
                    .ok()
                    .flatten();

                let model_file = self.boot.data_dir.join("models").join(entry.id).join(entry.filename);
                let file_present = model_file.is_file();

                let (transfer, integrity, installation, compat, durable, err) = match rec {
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
        })?;
        Ok(rows)
    }

    pub fn test_installed_model(&self, model_id: &str) -> Result<ModelTestResult, DomainError> {
        let entry = find_model_manifest(model_id)
            .ok_or_else(|| DomainError::invalid_input("model_id", "unknown model"))?;
        let model_file = self.boot.data_dir.join("models").join(entry.id).join(entry.filename);
        if !model_file.is_file() {
            return Err(DomainError::not_found("SOURCE_NOT_FOUND", "Model chưa được cài trên máy."));
        }
        let res = self.ai_runtime.run_technical_test(&model_file, entry.context_size)?;
        let conn = self.boot.db.lock_writer()?;
        let now = WriteContext::now_ms();
        let _ = conn.execute(
            "INSERT INTO model_installations
             (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'complete', 'valid', 'present', ?5, ?4, ?6)
             ON CONFLICT(model_id) DO UPDATE SET compatibility_state = excluded.compatibility_state, updated_at = excluded.updated_at",
            params![entry.id, entry.revision, entry.sha256, entry.expected_bytes as i64, if res.passed { "compatible" } else { "incompatible" }, now],
        );
        Ok(res)
    }

    pub fn delete_installed_model(
        &self,
        request_id: &str,
        generation: Option<&str>,
        model_id: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if self.ai_runtime.is_busy() {
            return Err(DomainError::new("ACTIVE_JOB_CONFLICT", "Không thể xóa model khi AI đang chạy.", true));
        }
        let entry = find_model_manifest(model_id)
            .ok_or_else(|| DomainError::invalid_input("model_id", "unknown model"))?;
        let model_dir = self.boot.data_dir.join("models").join(entry.id);
        if model_dir.exists() {
            fs::remove_dir_all(&model_dir)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        }
        let settings = self.get_settings_snapshot(generation)?;
        let was_selected = settings.get("ai.selected_model_id").and_then(|v| v.as_str()) == Some(model_id);
        let (_, ok, events) = self.boot.db.with_write(
            request_id,
            generation,
            "delete_model",
            &json!({ "model_id": model_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let _ = ctx.tx.execute("DELETE FROM model_installations WHERE model_id = ?1", [model_id]);
                if was_selected {
                    let _ = ctx.tx.execute("UPDATE settings SET value_json = 'null', updated_at = ?1 WHERE key = 'ai.selected_model_id'", [now]);
                    let _ = ctx.tx.execute("UPDATE settings SET value_json = 'false', updated_at = ?1 WHERE key = 'ai.enabled'", [now]);
                    self.ai_runtime.set_intent(AiIntent::Off);
                    ctx.emit_event("settings.changed", json!({ "keys": ["ai.selected_model_id", "ai.enabled"] }));
                }
                ctx.emit_event("data.storage_changed", json!({ "category": "models" }));
                Ok(true)
            },
        )?;
        Ok((ok, events))
    }

    pub fn get_delete_knowledge_impact(&self, generation: Option<&str>) -> Result<DeleteAllImpact, DomainError> {
        let settings = self.get_settings_snapshot(generation)?;
        let locale = settings.get("appearance.locale").and_then(|v| v.as_str()).unwrap_or("vi");
        let (_, imp) = self.boot.db.with_read(generation, |conn, _| {
            Ok(DeleteAllImpact {
                topics: conn.query_row("SELECT COUNT(*) FROM topics WHERE deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                chapters: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'chapter' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                lessons: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'lesson' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                flashcards: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'flashcard' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                questions: conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'question' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
                required_confirmation: if locale == "en" { "DELETE".into() } else { "XÓA".into() },
            })
        })?;
        Ok(imp)
    }

    /// Delete ALL knowledge cleanly (POP-43, Spec F §15):
    /// Verifies typed XÓA/DELETE (NFC+trim), swaps to a brand-new generation root preserving Settings,
    /// Models, and Backups while completely clearing topics/sources/history/FSRS/jobs/FTS!
    pub fn delete_all_knowledge(&self, typed_confirmation: &str) -> Result<Id, DomainError> {
        let settings = self.get_settings_snapshot(None)?;
        let locale = settings.get("appearance.locale").and_then(|v| v.as_str()).unwrap_or("vi");
        if !verify_delete_all_confirmation(typed_confirmation, locale) {
            return Err(DomainError::new(
                "INVALID_INPUT",
                "Chuỗi xác nhận không khớp (nhập đúng XÓA / DELETE).",
                false,
            ));
        }

        self.boot.enter_maintenance()?;
        let res = (|| -> Result<Id, DomainError> {
            let new_gen = Uuid::new_v4().to_string();
            let new_root = format!("root-{}", &new_gen[..8]);
            let meta = self.boot.db.swap_active_root(&new_root, &new_gen)?;
            self.boot.refresh_blob_store()?;

            // Restore preserved user settings (31 keys) into the clean generation!
            let now = WriteContext::now_ms();
            let conn = self.boot.db.lock_writer()?;
            for (k, v) in &settings {
                let encoded = serde_json::to_string(v).unwrap_or_else(|_| "null".into());
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value_json, field_rev, updated_at) VALUES (?1, ?2, 1, ?3)",
                    params![k, encoded, now],
                );
            }
            Ok(meta.generation_id)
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
        let cleared = set_svc.clear_cache().unwrap();
        assert!(cleared.removed_bytes_logical >= 4096);

        // 2. Create verified ZIP64 .knowledgebackup outside data_dir
        let backup_file = dir.path().join("Knowledge-Backup-Test.knowledgebackup");
        let receipt = set_svc.start_backup(&backup_file, "manual", false).unwrap();
        assert_eq!(receipt.counts.topics, 1);

        // 3. Delete-All requires exact XÓA, bumps generation, wipes topics, preserves dark theme!
        assert!(set_svc.delete_all_knowledge("wrong").is_err());
        let gen2 = set_svc.delete_all_knowledge("  XÓA ").unwrap();
        assert_ne!(gen2, gen1);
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
    }
}
