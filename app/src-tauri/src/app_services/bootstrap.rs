use crate::domain::types::{AppLifecycleState, DomainError};
use crate::infra::blob_store::BlobStore;
use crate::infra::db::{reconcile_interrupted_runtime_state, DbManager, DbMeta};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub struct BackupBusyGuard<'a>(&'a AtomicBool);

impl Drop for BackupBusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub struct ModelAccessGuard(Arc<AtomicBool>);
impl Drop for ModelAccessGuard {
    fn drop(&mut self) { self.0.store(false, Ordering::SeqCst); }
}

pub struct AppBootstrap {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub db: Arc<DbManager>,
    pub blobs: Arc<RwLock<BlobStore>>,
    pub lifecycle: Arc<RwLock<AppLifecycleState>>,
    pub dl_busy: Arc<AtomicBool>,
    pub download_model: Arc<Mutex<Option<&'static str>>>,
    pub model_busy: Arc<AtomicBool>,
    pub backup_busy: Arc<AtomicBool>,
    pub remember_window: Arc<AtomicBool>,
}

impl AppBootstrap {
    pub fn start(data_dir: &Path, cache_dir: &Path) -> Result<Self, DomainError> {
        let lifecycle = Arc::new(RwLock::new(AppLifecycleState::Booting));
        let _ = std::fs::create_dir_all(cache_dir);

        if let Ok(mut st) = lifecycle.write() {
            *st = AppLifecycleState::Recovering;
        }

        let db = match DbManager::open_or_init_with_lifecycle(data_dir, lifecycle.clone()) {
            Ok(d) => Arc::new(d),
            Err(e) => {
                if let Ok(mut st) = lifecycle.write() {
                    *st = AppLifecycleState::RecoveryRequired;
                }
                return Err(e);
            }
        };

        if let Ok(mut st) = lifecycle.write() {
            *st = AppLifecycleState::Migrating;
        }

        let active_root = db.active_root_dir()?;
        // Sweep orphaned staging & import checkpoint temp files left behind by interrupted runs
        if let Ok(entries) = std::fs::read_dir(active_root.join("staging")) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("tmp") {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let _ = std::fs::remove_dir_all(data_dir.join("staging_backup"));
        if let Ok(entries) = std::fs::read_dir(data_dir.join("models")) {
            for ent in entries.flatten() {
                let name = ent.file_name();
                if name.to_string_lossy().starts_with(".staging-") && ent.path().is_dir() {
                    let _ = std::fs::remove_dir_all(ent.path());
                }
            }
        }
        let blobs = Arc::new(RwLock::new(BlobStore::new(&active_root)?));
        if let Err(error) = db.finish_root_retirements() {
            eprintln!("Knowledge deferred startup retirement: {}", error.message_key);
        }

        // Reconcile interrupted non-terminal import jobs on startup (Spec B §7.2)
        let remember_window_initial = {
            let conn = db.lock_writer()?;
            let now = chrono::Utc::now().timestamp_millis();
            reconcile_interrupted_runtime_state(&conn, now)?;
            let cleanup = format!("UPDATE source_blobs SET state='gc_pending' WHERE state='ready' AND NOT {}",
                crate::infra::db::SOURCE_BLOB_IN_USE_PREDICATE.replace("sb.sha256","source_blobs.sha256"));
            conn.execute(&cleanup,[]).map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
            conn.query_row(
                "SELECT value_json FROM settings WHERE key = 'advanced.remember_window'",
                [],
                |r| r.get::<_, String>(0),
            )
            .ok()
            .and_then(|raw| serde_json::from_str::<bool>(&raw).ok())
            .unwrap_or(true)
        };

        if let Err(error) = db.gc_pending_source_blobs(&blobs) {
            eprintln!("Knowledge deferred gc_pending cleanup: {}", error.message_key);
        }

        if let Ok(mut st) = lifecycle.write() {
            *st = AppLifecycleState::Ready;
        }

        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            cache_dir: cache_dir.to_path_buf(),
            db,
            blobs,
            lifecycle,
            dl_busy: Arc::new(AtomicBool::new(false)),
            download_model: Arc::new(Mutex::new(None)),
            model_busy: Arc::new(AtomicBool::new(false)),
            backup_busy: Arc::new(AtomicBool::new(false)),
            remember_window: Arc::new(AtomicBool::new(remember_window_initial)),
        })
    }

    // App-wide model-file lease: owned guard also spans the asynchronous downloader.
    // Lock order: backup -> download -> model access -> short DB transaction. Never wait on a busy lease.
    pub fn try_acquire_model_guard(&self) -> Result<ModelAccessGuard, DomainError> {
        self.model_busy.compare_exchange(false,true,Ordering::SeqCst,Ordering::SeqCst)
            .map_err(|_|DomainError::new("ACTIVE_JOB_CONFLICT","Model đang được sử dụng bởi tác vụ khác.",true))?;
        Ok(ModelAccessGuard(self.model_busy.clone()))
    }

    pub fn try_acquire_backup_guard(&self) -> Result<BackupBusyGuard<'_>, DomainError> {
        if self
            .backup_busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "Đang có một tiến trình sao lưu khác chạy nền.",
                true,
            ));
        }
        Ok(BackupBusyGuard(&self.backup_busy))
    }

    pub fn state(&self) -> AppLifecycleState {
        self.lifecycle
            .read()
            .map(|s| *s)
            .unwrap_or(AppLifecycleState::RecoveryRequired)
    }

    pub fn require_ready_for_mutation(&self) -> Result<(), DomainError> {
        match self.state() {
            AppLifecycleState::Ready => Ok(()),
            AppLifecycleState::Quiescing | AppLifecycleState::Maintenance => Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "application is in maintenance mode",
                true,
            )),
            _ => Err(DomainError::new(
                "RESTORE_RECOVERY_REQUIRED",
                "application is not ready for writes",
                false,
            )),
        }
    }

    pub fn enter_maintenance(&self) -> Result<(), DomainError> {
        let mut st = self
            .lifecycle
            .write()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "lifecycle lock", true))?;
        if *st != AppLifecycleState::Ready {
            return Err(DomainError::new(
                "ACTIVE_JOB_CONFLICT",
                "cannot enter maintenance unless Ready",
                true,
            ));
        }
        *st = AppLifecycleState::Maintenance;
        Ok(())
    }

    pub fn leave_maintenance(&self) {
        if let Ok(mut st) = self.lifecycle.write() {
            if *st == AppLifecycleState::Maintenance || *st == AppLifecycleState::Quiescing {
                *st = AppLifecycleState::Ready;
            }
        }
    }

    pub fn swap_data_root<F>(&self, root_name: &str, generation: &str, init: F) -> Result<DbMeta, DomainError>
    where
        F: FnOnce(&mut rusqlite::Connection) -> Result<(), DomainError>,
    {
        let next = BlobStore::new(&self.data_dir.join(root_name))?;
        let blobs_lock = &self.blobs;
        let result = self.db.swap_active_root_with_hooks(root_name, generation, init, || {
            if let Ok(mut blobs) = blobs_lock.write() {
                *blobs = next;
            }
        });
        match result {
            Ok(meta) => {
                if let Err(error) = self.db.finish_root_retirements() {
                    eprintln!("Knowledge deferred data-root retirement: {}", error.message_key);
                }
                Ok(meta)
            }
            Err(error) => {
                if error.code == "RESTORE_RECOVERY_REQUIRED" {
                    if let Ok(mut state) = self.lifecycle.write() {
                        *state = AppLifecycleState::RecoveryRequired;
                    }
                }
                Err(error)
            }
        }
    }

    pub fn sync_remember_window_from_db(&self) {
        if let Ok((_, rem)) = self.db.with_read(None, |conn, _| {
            Ok(conn
                .query_row(
                    "SELECT value_json FROM settings WHERE key = 'advanced.remember_window'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .ok()
                .and_then(|raw| serde_json::from_str::<bool>(&raw).ok())
                .unwrap_or(true))
        }) {
            self.remember_window
                .store(rem, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Resolve symlinks & `..` components on the nearest existing ancestor and reject any path
    /// pointing inside `data_dir` or `cache_dir`.
    pub fn ensure_outside_app_dirs(&self, path: &Path, message: &str) -> Result<(), DomainError> {
        let resolved = resolve_path_canonical(path, 0)?;
        let data_canon = resolve_path_canonical(&self.data_dir, 0).unwrap_or_else(|_| self.data_dir.clone());
        let cache_canon = resolve_path_canonical(&self.cache_dir, 0).unwrap_or_else(|_| self.cache_dir.clone());
        if resolved.starts_with(&data_canon) || resolved.starts_with(&cache_canon) {
            return Err(DomainError::new("INVALID_INPUT", message, false));
        }
        Ok(())
    }
}

fn resolve_path_canonical(path: &Path, depth: u8) -> Result<PathBuf, DomainError> {
    if depth > 16 {
        return Err(DomainError::new("INVALID_INPUT", "Đường dẫn chứa vòng lặp liên kết (symlink loop).", false));
    }
    let abs = if path.is_relative() {
        std::env::current_dir()
            .map_err(|e| DomainError::new("INVALID_INPUT", e.to_string(), false))?
            .join(path)
    } else {
        path.to_path_buf()
    };
    if let Ok(canon) = std::fs::canonicalize(&abs) {
        return Ok(canon);
    }

    // Walk component-by-component so symlinks (including dangling symlinks) and `..` are resolved accurately.
    let mut cur = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::Prefix(_) | Component::RootDir => {
                cur.push(comp.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if let Ok(c) = std::fs::canonicalize(&cur) {
                    cur = c;
                }
                cur.pop();
            }
            Component::Normal(part) => {
                cur.push(part);
                if let Ok(meta) = std::fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        if let Ok(c) = std::fs::canonicalize(&cur) {
                            cur = c;
                        } else if let Ok(target) = std::fs::read_link(&cur) {
                            let next = if target.is_absolute() {
                                target
                            } else {
                                cur.parent().unwrap_or_else(|| Path::new("/")).join(target)
                            };
                            cur = resolve_path_canonical(&next, depth + 1)?;
                        }
                    } else if let Ok(c) = std::fs::canonicalize(&cur) {
                        cur = c;
                    }
                }
            }
        }
    }
    Ok(cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn bootstrap_starts_ready_and_reconciles_interrupted_jobs() {
        let dir = tempdir().unwrap();
        let data = dir.path().join("data");
        let cache = dir.path().join("cache");

        {
            let boot = AppBootstrap::start(&data, &cache).unwrap();
            assert_eq!(boot.state(), AppLifecycleState::Ready);
            let conn = boot.db.lock_writer().unwrap();
            let now = chrono::Utc::now().timestamp_millis();
            conn.execute(
                "INSERT INTO import_batches (id, request_id, target_mode, created_at)
                 VALUES ('b1', 'r1', 'separate', ?1)",
                [now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO import_jobs (id, batch_id, source_display_name, source_format, stage, state, created_at, updated_at)
                 VALUES ('j1', 'b1', 'Doc.pdf', 'pdf', 'ocr', 'ocr', ?1, ?1)",
                [now],
            )
            .unwrap();
        }

        // Re-open simulating crash restart
        let boot2 = AppBootstrap::start(&data, &cache).unwrap();
        assert_eq!(boot2.state(), AppLifecycleState::Ready);
        let (_, state) = boot2
            .db
            .with_read(None, |conn, _| {
                let s: String = conn
                    .query_row("SELECT state FROM import_jobs WHERE id = 'j1'", [], |r| r.get(0))
                    .unwrap();
                Ok(s)
            })
            .unwrap();
        assert_eq!(state, "interrupted");
    }

    #[test]
    fn ensure_outside_app_dirs_blocks_dotdot_tail_and_dangling_symlink() {
        let dir = tempdir().unwrap();
        let data = dir.path().join("data");
        let cache = dir.path().join("cache");
        let boot = AppBootstrap::start(&data, &cache).unwrap();

        // Non-existent nested `..` resolving back into data_dir must be rejected (H-12)
        let dotdot_target = data.join("nonexistent").join("..").join("evil.knowledgebackup");
        assert!(boot.ensure_outside_app_dirs(&dotdot_target, "blocked").is_err());

        // Dangling symlink pointing inside data_dir must be rejected (H-12)
        #[cfg(unix)]
        {
            let link_path = dir.path().join("dangling_out.knowledgebackup");
            std::os::unix::fs::symlink(data.join("secret_write.knowledgebackup"), &link_path).unwrap();
            assert!(boot.ensure_outside_app_dirs(&link_path, "blocked").is_err());
        }

        // Legitimate outside path is allowed
        let ok_target = dir.path().join("exports").join("ok.knowledgebackup");
        assert!(boot.ensure_outside_app_dirs(&ok_target, "blocked").is_ok());
    }
}
