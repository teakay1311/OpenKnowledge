use crate::domain::types::{AppLifecycleState, DomainError};
use crate::infra::blob_store::BlobStore;
use crate::infra::db::{DbManager, DbMeta};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub struct AppBootstrap {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub db: Arc<DbManager>,
    pub blobs: Arc<RwLock<BlobStore>>,
    pub lifecycle: Arc<RwLock<AppLifecycleState>>,
}

impl AppBootstrap {
    pub fn start(data_dir: &Path, cache_dir: &Path) -> Result<Self, DomainError> {
        let lifecycle = Arc::new(RwLock::new(AppLifecycleState::Booting));
        let _ = std::fs::create_dir_all(cache_dir);

        if let Ok(mut st) = lifecycle.write() {
            *st = AppLifecycleState::Recovering;
        }

        let db = match DbManager::open_or_init(data_dir) {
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
        let blobs = Arc::new(RwLock::new(BlobStore::new(&active_root)?));

        // Reconcile interrupted non-terminal import jobs on startup (Spec B §7.2)
        {
            let conn = db.lock_writer()?;
            let now = chrono::Utc::now().timestamp_millis();
            let _ = conn.execute(
                "UPDATE import_jobs
                 SET state = 'interrupted', updated_at = ?1
                 WHERE state IN ('preparing', 'extracting', 'ocr', 'analyzing', 'validating', 'committing', 'cancelling')",
                rusqlite::params![now],
            );
            // Release stale foreground leases from previous crash
            let _ = conn.execute(
                "UPDATE learning_sessions
                 SET status = 'paused', lease_id = NULL
                 WHERE status = 'active'",
                [],
            );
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
        })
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

    pub fn refresh_blob_store(&self) -> Result<DbMeta, DomainError> {
        let root = self.db.active_root_dir()?;
        let next = BlobStore::new(&root)?;
        if let Ok(mut guard) = self.blobs.write() {
            *guard = next;
        }
        self.db.current_meta()
    }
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
}
