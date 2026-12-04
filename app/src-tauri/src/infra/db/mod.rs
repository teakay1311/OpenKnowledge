use crate::domain::types::{
    canonical_json_sha256, normalize_entity_name, normalize_search_key, AppLifecycleState, DomainError, EventEnvelope, TemplatePayload,
    CURRENT_SCHEMA_VERSION, SYSTEM_UNCLASSIFIED_FOLDER_ID, SYSTEM_UNCLASSIFIED_FOLDER_NAME,
};
use crate::infra::blob_store::BlobStore;
use chrono::Utc;
use fs2::FileExt;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;
use uuid::Uuid;

pub const SOURCE_BLOB_IN_USE_PREDICATE: &str = "(
    EXISTS (
        SELECT 1 FROM document_versions dv
        JOIN topic_documents td ON td.source_version_id = dv.id AND td.detached_at IS NULL
        JOIN topics t ON t.id = td.topic_id AND t.deleted_at IS NULL
        WHERE dv.blob_sha256 = sb.sha256
    )
    OR EXISTS (
        SELECT 1 FROM document_versions dv
        JOIN source_references sr ON sr.source_version_id = dv.id
        JOIN content_revisions cr ON cr.id IN (
            SELECT e.current_revision_id FROM entities e
            JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
            WHERE e.deleted_at IS NULL AND e.current_revision_id IS NOT NULL
        )
        JOIN json_each(cr.source_ref_ids_json) je ON je.value = sr.id
        WHERE dv.blob_sha256 = sb.sha256
    )
    OR EXISTS (
        SELECT 1 FROM document_versions dv
        JOIN source_references sr ON sr.source_version_id = dv.id
        JOIN content_drafts d ON d.entity_id IN (
            SELECT e.id FROM entities e
            JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
            WHERE e.deleted_at IS NULL
        )
        JOIN json_each(CASE WHEN json_valid(d.source_ref_ids_json) THEN d.source_ref_ids_json ELSE '[]' END) je
          ON je.value = sr.id
        WHERE dv.blob_sha256 = sb.sha256
    )
    OR EXISTS (
        SELECT 1 FROM import_jobs ij
        WHERE ij.staged_blob_sha256 = sb.sha256
          AND ij.state NOT IN ('completed', 'partial', 'cancelled', 'skipped')
          AND ij.hidden_receipt = 0
    )
)";

const MIGRATION_0001: &str = include_str!("migrations/0001_init.sql");

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RootPointer {
    pub active_root: String,
    pub database_generation_id: String,
    pub pointer_version: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pending_retirements: Vec<RootRetirement>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RootRetirement {
    root: String,
    trash: String,
    device: u64,
    inode: u64,
}

#[derive(Debug, Clone)]
pub struct DbMeta {
    pub generation_id: String,
    pub schema_version: i64,
    pub data_revision: i64,
    pub event_sequence: i64,
}

pub struct WriteContext<'a> {
    pub tx: Transaction<'a>,
    pub generation_id: String,
    pub data_revision: i64,
    pub event_sequence: i64,
    pub pending_events: Vec<EventEnvelope<Value>>,
    mutated: bool,
}

impl<'a> WriteContext<'a> {
    pub fn mark_mutated(&mut self) {
        if !self.mutated {
            self.mutated = true;
            self.data_revision += 1;
        }
    }

    pub fn emit_event(&mut self, event_type: &str, payload: Value) {
        self.mark_mutated();
        self.event_sequence += 1;
        let event = EventEnvelope {
            event_id: Uuid::new_v4().to_string(),
            event_type: event_type.to_string(),
            database_generation_id: self.generation_id.clone(),
            data_revision: self.data_revision,
            sequence: self.event_sequence,
            payload,
        };
        self.pending_events.push(event);
    }

    pub fn now_ms() -> i64 {
        Utc::now().timestamp_millis()
    }
}

pub struct DbManager {
    base_dir: PathBuf,
    active_db_path: Mutex<PathBuf>,
    writer_lock: Arc<Mutex<Connection>>,
    lifecycle: Arc<RwLock<AppLifecycleState>>,
    _instance_lock: File,
}

impl DbManager {
    pub fn open_or_init(base_dir: &Path) -> Result<Self, DomainError> {
        Self::open_or_init_with_lifecycle(base_dir, Arc::new(RwLock::new(AppLifecycleState::Ready)))
    }

    pub fn open_or_init_with_lifecycle(
        base_dir: &Path,
        lifecycle: Arc<RwLock<AppLifecycleState>>,
    ) -> Result<Self, DomainError> {
        fs::create_dir_all(base_dir)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;

        let lock_path = base_dir.join(".instance.lock");
        let instance_lock = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        instance_lock.try_lock_exclusive().map_err(|_| {
            DomainError::new(
                "INSTANCE_LOCKED",
                "Một phiên bản Knowledge khác đang sử dụng thư mục dữ liệu này.",
                false,
            )
        })?;

        let pointer_path = base_dir.join("root_pointer.json");
        let (pointer, fresh) = match read_root_pointer(&pointer_path)? {
            Some(pointer) => (pointer, false),
            None => {
                for entry in fs::read_dir(base_dir).map_err(recovery_required)? {
                    let entry = entry.map_err(recovery_required)?;
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with("root-") || name.starts_with("trash-")
                        || (name.starts_with("root_pointer.") && name.ends_with(".tmp"))
                        || name == "database"
                        || name.starts_with("knowledge.sqlite")
                    {
                        return Err(recovery_required("missing pointer for existing data"));
                    }
                }
                (RootPointer {
                    active_root: "root-v1".into(),
                    database_generation_id: Uuid::new_v4().to_string(),
                    pointer_version: 1,
                    updated_at: Utc::now().timestamp_millis(),
                    pending_retirements: Vec::new(),
                }, true)
            }
        };

        let active_root_dir = base_dir.join(&pointer.active_root);
        let db_dir = active_root_dir.join("database");
        let db_path = db_dir.join("knowledge.sqlite");
        let conn = if fresh {
            fs::create_dir(&active_root_dir).map_err(recovery_required)?;
            fs::create_dir(&db_dir).map_err(recovery_required)?;
            open_configured_connection(&db_path)?
        } else {
            for path in [&active_root_dir, &db_dir] {
                if !fs::symlink_metadata(path).map_err(recovery_required)?.is_dir() {
                    return Err(recovery_required("invalid database directory"));
                }
            }
            if !fs::symlink_metadata(&db_path).map_err(recovery_required)?.is_file() {
                return Err(recovery_required("invalid database file"));
            }
            let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_WRITE)
                .map_err(recovery_required)?;
            let _ = conn.busy_timeout(Duration::from_millis(5000));
            let meta = read_meta(&conn).map_err(|e| recovery_required(e.message_key))?;
            if meta.schema_version < 1 || meta.schema_version > CURRENT_SCHEMA_VERSION {
                return Err(DomainError::new("SCHEMA_UNSUPPORTED", "Database schema is not supported by this application.", false));
            }
            if meta.generation_id != pointer.database_generation_id {
                return Err(recovery_required("root pointer generation does not match database"));
            }
            configure_connection(&conn)?;
            conn
        };
        initialize_schema(&conn, &pointer.database_generation_id)?;
        if fresh {
            make_database_durable(&conn, &db_path)?;
            write_root_pointer_atomic(&pointer_path, &pointer)?;
        }

        Ok(Self {
            base_dir: base_dir.to_path_buf(),
            active_db_path: Mutex::new(db_path),
            writer_lock: Arc::new(Mutex::new(conn)),
            lifecycle,
            _instance_lock: instance_lock,
        })
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn active_root_dir(&self) -> Result<PathBuf, DomainError> {
        let p = self
            .active_db_path
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "db path lock poisoned", true))?;
        Ok(p.parent()
            .and_then(|d| d.parent())
            .unwrap_or(&self.base_dir)
            .to_path_buf())
    }

    pub fn active_db_path(&self) -> Result<PathBuf, DomainError> {
        let p = self
            .active_db_path
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "db path lock poisoned", true))?;
        Ok(p.clone())
    }

    pub fn current_meta(&self) -> Result<DbMeta, DomainError> {
        let conn = self.lock_writer()?;
        read_meta(&conn)
    }

    pub fn lock_writer(&self) -> Result<MutexGuard<'_, Connection>, DomainError> {
        self.writer_lock
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "writer lock poisoned", true))
    }

    /// Execute an atomic read snapshot returning `(DbMeta, T)` from one SQLite transaction.
    pub fn with_read<T, F>(&self, expected_generation: Option<&str>, f: F) -> Result<(DbMeta, T), DomainError>
    where
        F: FnOnce(&Connection, &DbMeta) -> Result<T, DomainError>,
    {
        let mut conn = self.lock_writer()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        let meta = read_meta(&tx)?;
        if let Some(expected) = expected_generation {
            if !expected.is_empty() && expected != meta.generation_id {
                return Err(DomainError::new(
                    "DATABASE_GENERATION_CHANGED",
                    "database_generation_changed",
                    false,
                ));
            }
        }
        let result = f(&tx, &meta)?;
        tx.commit()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        Ok((meta, result))
    }

    /// Execute an atomic write via `BEGIN IMMEDIATE` with global `(generation_id, request_id)` idempotency
    /// and post-commit EventOutbox persistence.
    pub fn with_write<P, R, F>(
        &self,
        request_id: &str,
        expected_generation: Option<&str>,
        command: &str,
        payload: &P,
        f: F,
    ) -> Result<(DbMeta, R, Vec<EventEnvelope<Value>>), DomainError>
    where
        P: Serialize,
        R: Serialize + DeserializeOwned,
        F: FnOnce(&mut WriteContext<'_>) -> Result<R, DomainError>,
    {
        let payload_val = serde_json::to_value(payload)
            .map_err(|e| DomainError::invalid_input("payload", &e.to_string()))?;
        let payload_hash = canonical_json_sha256(&payload_val);

        let lifecycle_guard = self
            .lifecycle
            .read()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "lifecycle lock", true))?;
        match *lifecycle_guard {
            AppLifecycleState::Ready => {}
            AppLifecycleState::Quiescing | AppLifecycleState::Maintenance => {
                return Err(DomainError::new(
                    "ACTIVE_JOB_CONFLICT",
                    "application is in maintenance mode",
                    true,
                ));
            }
            _ => {
                return Err(DomainError::new(
                    "RESTORE_RECOVERY_REQUIRED",
                    "application is not ready for writes",
                    false,
                ));
            }
        }

        let mut conn = self.lock_writer()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

        let meta = read_meta(&tx)?;
        if let Some(expected) = expected_generation {
            if !expected.is_empty() && expected != meta.generation_id {
                return Err(DomainError::new(
                    "DATABASE_GENERATION_CHANGED",
                    "database_generation_changed",
                    false,
                ));
            }
        }

        // Check global idempotency receipt BEFORE any mutation or CAS check (Spec I §1)
        if !request_id.is_empty() {
            let existing: Option<(String, String, String, i64, i64)> = tx
                .query_row(
                    "SELECT command, payload_hash, response_json, data_revision, sequence
                     FROM operation_log
                     WHERE generation_id = ?1 AND request_id = ?2",
                    params![&meta.generation_id, request_id],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

            if let Some((prev_cmd, prev_hash, prev_resp, prev_rev, prev_seq)) = existing {
                if prev_cmd != command || prev_hash != payload_hash {
                    return Err(DomainError::new(
                        "IDEMPOTENCY_CONFLICT",
                        "request_id reused with different command or payload",
                        false,
                    ));
                }
                let replayed: R = serde_json::from_str(&prev_resp).map_err(|e| {
                    DomainError::new("COMMIT_FAILED", format!("corrupt receipt: {e}"), false)
                })?;
                let replay_meta = DbMeta {
                    generation_id: meta.generation_id,
                    schema_version: meta.schema_version,
                    data_revision: prev_rev,
                    event_sequence: prev_seq,
                };
                return Ok((replay_meta, replayed, Vec::new()));
            }
        }

        let mut ctx = WriteContext {
            tx,
            generation_id: meta.generation_id.clone(),
            data_revision: meta.data_revision,
            event_sequence: meta.event_sequence,
            pending_events: Vec::new(),
            mutated: false,
        };

        let result = f(&mut ctx)?;
        let now = WriteContext::now_ms();

        persist_write_metadata(&ctx)?;

        // Persist idempotency receipt
        if !request_id.is_empty() {
            let resp_json = serde_json::to_string(&result)
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
            ctx.tx
                .execute(
                    "INSERT INTO operation_log
                     (generation_id, request_id, command, payload_hash, response_json, data_revision, sequence, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        &ctx.generation_id,
                        request_id,
                        command,
                        &payload_hash,
                        resp_json,
                        ctx.data_revision,
                        ctx.event_sequence,
                        now
                    ],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        }

        let final_meta = DbMeta {
            generation_id: ctx.generation_id,
            schema_version: meta.schema_version,
            data_revision: ctx.data_revision,
            event_sequence: ctx.event_sequence,
        };
        let events = ctx.pending_events;
        ctx.tx
            .commit()
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

        Ok((final_meta, result, events))
    }

    /// Atomic root swap for Restore or Delete-All generation bump (Spec F §13, A §10)
    pub fn swap_active_root(
        &self,
        new_root_name: &str,
        new_generation_id: &str,
    ) -> Result<DbMeta, DomainError> {
        self.swap_active_root_with_init(new_root_name, new_generation_id, |_| Ok(()))
    }

    pub fn swap_active_root_with_init<F>(
        &self,
        new_root_name: &str,
        new_generation_id: &str,
        init_fn: F,
    ) -> Result<DbMeta, DomainError>
    where
        F: FnOnce(&mut Connection) -> Result<(), DomainError>,
    {
        self.swap_active_root_with_hooks(new_root_name, new_generation_id, init_fn, || {})
    }

    pub fn swap_active_root_with_hooks<F, H>(
        &self,
        new_root_name: &str,
        new_generation_id: &str,
        init_fn: F,
        after_swap_fn: H,
    ) -> Result<DbMeta, DomainError>
    where
        F: FnOnce(&mut Connection) -> Result<(), DomainError>,
        H: FnOnce(),
    {
        if !valid_directory_name(new_root_name, "root-") {
            return Err(DomainError::invalid_input("new_root_name", "invalid root directory name"));
        }
        if new_generation_id.trim().is_empty() {
            return Err(DomainError::invalid_input("new_generation_id", "generation id must not be empty"));
        }
        let mut conn_guard = self.lock_writer()?;
        let mut path_guard = self.active_db_path.lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "db path lock poisoned", true))?;
        let pointer_path = self.base_dir.join("root_pointer.json");
        let mut pointer = read_root_pointer(&pointer_path)?
            .ok_or_else(|| recovery_required("missing active root pointer"))?;
        let old_root = self.base_dir.join(&pointer.active_root);
        if new_root_name == pointer.active_root
            || old_root.join("database/knowledge.sqlite") != *path_guard
            || pointer.database_generation_id != read_meta(&conn_guard)?.generation_id
        {
            return Err(recovery_required("invalid active root for swap"));
        }
        let old_identity = fs::symlink_metadata(&old_root).map_err(recovery_required)?;
        if !old_identity.is_dir() {
            return Err(recovery_required("invalid active root directory"));
        }

        let new_db_dir = self.base_dir.join(new_root_name).join("database");
        fs::create_dir_all(&new_db_dir)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        let new_db_path = new_db_dir.join("knowledge.sqlite");

        let mut new_conn = open_configured_connection(&new_db_path)?;
        initialize_schema(&new_conn, new_generation_id)?;
        // Stamp new generation_id cleanly inside restored DB
        let now = Utc::now().timestamp_millis();
        new_conn
            .execute(
                "UPDATE db_meta SET generation_id = ?1, updated_at = ?2 WHERE singleton = 1",
                params![new_generation_id, now],
            )
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;

        init_fn(&mut new_conn)?;

        verify_db_integrity(&new_conn)?;
        let meta = read_meta(&new_conn)?;

        make_database_durable(&new_conn, &new_db_path)?;
        pointer.pending_retirements.push(RootRetirement {
            root: pointer.active_root,
            trash: format!("trash-{}", Uuid::new_v4()),
            device: old_identity.dev(),
            inode: old_identity.ino(),
        });
        pointer.active_root = new_root_name.to_string();
        pointer.database_generation_id = new_generation_id.to_string();
        pointer.pointer_version += 1;
        pointer.updated_at = now;
        write_root_pointer_atomic(&pointer_path, &pointer)?;

        *conn_guard = new_conn;
        *path_guard = new_db_path;
        after_swap_fn();
        Ok(meta)
    }

    /// Retry only retirements recorded in the committed pointer. Unknown roots are preserved.
    pub fn finish_root_retirements(&self) -> Result<(), DomainError> {
        let conn = self.lock_writer()?;
        let pointer_path = self.base_dir.join("root_pointer.json");
        let mut pointer = read_root_pointer(&pointer_path)?
            .ok_or_else(|| recovery_required("missing active root pointer"))?;
        if pointer.database_generation_id != read_meta(&conn)?.generation_id
            || self.base_dir.join(&pointer.active_root).join("database/knowledge.sqlite") != self.active_db_path()?
        {
            return Err(recovery_required("refusing retirement with an unverified active root"));
        }
        if pointer.pending_retirements.is_empty() {
            return Ok(());
        }
        // Confirm the pointer and earlier rename are durable before making an irreversible change.
        fs::File::open(&self.base_dir).and_then(|f| f.sync_all()).map_err(recovery_required)?;
        let previous = pointer.pending_retirements.len();
        pointer.pending_retirements.retain(|entry| {
            if let Err(error) = retire_root(&self.base_dir, &pointer.active_root, entry) {
                eprintln!("Knowledge deferred data-root retirement: {error}");
                return true;
            }
            false
        });
        if pointer.pending_retirements.len() != previous {
            write_root_pointer_atomic(&pointer_path, &pointer)?;
        }
        Ok(())
    }

    /// Create a consistent SQLite snapshot using the official Online Backup API (Spec F §11.4)
    pub fn backup_to_file(&self, dest_path: &Path) -> Result<DbMeta, DomainError> {
        let (meta, _) = self.backup_to_file_with_lock(dest_path, |_, _| Ok(()))?;
        Ok(meta)
    }

    /// Create a consistent SQLite snapshot and run `after_backup` while still holding `writer_lock`.
    pub fn backup_to_file_with_lock<F, T>(
        &self,
        dest_path: &Path,
        after_backup: F,
    ) -> Result<(DbMeta, T), DomainError>
    where
        F: FnOnce(&Connection, &DbMeta) -> Result<T, DomainError>,
    {
        let src_conn = self.lock_writer()?;
        let meta = read_meta(&src_conn)?;
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), false))?;
        }
        let mut dst_conn = Connection::open(dest_path)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), false))?;
        {
            let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
            backup
                .run_to_completion(250, std::time::Duration::from_millis(5), None)
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        }
        verify_db_integrity(&dst_conn)?;
        let extra = after_backup(&src_conn, &meta)?;
        Ok((meta, extra))
    }

    /// Safely garbage-collect `gc_pending` source blobs under `writer_lock` -> `blobs` lock order.
    pub fn gc_pending_source_blobs(&self, blobs: &RwLock<BlobStore>) -> Result<usize, DomainError> {
        self.collect_source_blobs(blobs, None, &mut Vec::new())
    }

    pub(crate) fn gc_pending_source_blobs_with_events(
        &self, blobs: &RwLock<BlobStore>, generation: &str,
    ) -> Vec<EventEnvelope<Value>> {
        let mut events = Vec::new();
        // Metadata can commit even when removing a file fails. Return every committed event.
        let _ = self.collect_source_blobs(blobs, Some(generation), &mut events);
        events
    }

    fn collect_source_blobs(
        &self, blobs: &RwLock<BlobStore>, generation: Option<&str>, events: &mut Vec<EventEnvelope<Value>>,
    ) -> Result<usize, DomainError> {
        let mut conn = self.lock_writer()?;
        if let Some(expected) = generation {
            if read_meta(&conn)?.generation_id != expected {
                return Ok(0);
            }
        }
        let query = format!(
            "SELECT sb.sha256 FROM source_blobs sb
             WHERE sb.state = 'gc_pending'
               AND NOT {SOURCE_BLOB_IN_USE_PREDICATE}"
        );
        let candidates: Vec<String> = {
            let mut st = conn
                .prepare(&query)
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let rows = st
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .collect::<Result<Vec<String>, _>>()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            rows
        };
        if candidates.is_empty() {
            return Ok(0);
        }
        let blob_guard = blobs
            .read()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?;
        let mut removed = 0usize;
        for sha in &candidates {
            // Keep writer -> blob -> pin lock order through both commits and unlink.
            let done = blob_guard.with_unpinned_source(sha, |path| {
                {
                let meta = read_meta(&conn)?;
                let tx = conn.transaction().map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                let mut ctx = WriteContext { tx, generation_id: meta.generation_id,
                    data_revision: meta.data_revision, event_sequence: meta.event_sequence,
                    pending_events: Vec::new(), mutated: false };
                let versions: Vec<String> = {
                    let mut st = ctx.tx.prepare("SELECT id FROM document_versions WHERE blob_sha256=?1")
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows = st.query_map([sha], |r| r.get(0))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    rows.collect::<Result<Vec<_>, _>>().map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                };
                let refs = ctx.tx.execute(
                    "UPDATE source_references SET availability='missing' WHERE availability!='missing'
                     AND source_version_id IN (SELECT id FROM document_versions WHERE blob_sha256=?1)", [sha])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                let docs = ctx.tx.execute("UPDATE document_versions SET blob_sha256=NULL,is_missing=1 WHERE blob_sha256=?1", [sha])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if refs + docs > 0 {
                    ctx.emit_event("library.metadata_changed", json!({"subtype":"source_availability_changed","source_version_ids":versions}));
                }
                persist_write_metadata(&ctx)?;
                let WriteContext { tx, pending_events, .. } = ctx;
                tx.commit().map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                events.extend(pending_events);
                }
                // gc_pending is durable until the file deletion and final DB cleanup succeed.
                blob_guard.remove_unpinned_source_file(path)?;
                conn.execute("DELETE FROM source_blobs WHERE sha256=?1 AND state='gc_pending'", [sha])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(())
            })?;
            if done.is_some() { removed += 1; }
        }
        Ok(removed)
    }
}

fn persist_write_metadata(ctx: &WriteContext<'_>) -> Result<(), DomainError> {
    let now = WriteContext::now_ms();
        // Persist updated db_meta
        if ctx.mutated {
            ctx.tx
                .execute(
                    "UPDATE db_meta
                     SET data_revision = ?1, event_sequence = ?2, updated_at = ?3
                     WHERE singleton = 1",
                    params![ctx.data_revision, ctx.event_sequence, now],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        }

        // Persist outbox events in same transaction
        for ev in &ctx.pending_events {
            let ev_payload = serde_json::to_string(&ev.payload).unwrap_or_else(|_| "{}".into());
            ctx.tx
                .execute(
                    "INSERT INTO event_outbox
                     (sequence, event_id, event_type, generation_id, data_revision, payload_json, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        ev.sequence,
                        &ev.event_id,
                        &ev.event_type,
                        &ev.database_generation_id,
                        ev.data_revision,
                        ev_payload,
                        now
                    ],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        }

    Ok(())
}

fn recovery_required(error: impl std::fmt::Display) -> DomainError {
    DomainError::new("RESTORE_RECOVERY_REQUIRED", error.to_string(), false)
}

fn valid_directory_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|suffix| {
        !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    })
}

fn read_root_pointer(path: &Path) -> Result<Option<RootPointer>, DomainError> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(recovery_required(e)),
        Ok(meta) if !meta.is_file() => return Err(recovery_required("invalid root pointer file")),
        Ok(_) => {}
    }
    let raw = fs::read_to_string(path).map_err(recovery_required)?;
    let pointer: RootPointer = serde_json::from_str(&raw).map_err(recovery_required)?;
    if !valid_directory_name(&pointer.active_root, "root-")
        || pointer.database_generation_id.is_empty() || pointer.pointer_version < 1
    {
        return Err(recovery_required("invalid root pointer contents"));
    }
    Ok(Some(pointer))
}

fn retire_root(base: &Path, active: &str, entry: &RootRetirement) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let invalid = || Error::new(ErrorKind::InvalidData, "unverified root retirement");
    if entry.root == active || !valid_directory_name(&entry.root, "root-")
        || !valid_directory_name(&entry.trash, "trash-")
    {
        return Err(invalid());
    }
    let matches = |path: &Path| match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() && (m.dev(), m.ino()) == (entry.device, entry.inode) => Ok(true),
        Ok(_) => Err(invalid()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    let trash = base.join(&entry.trash);
    if !matches(&trash)? {
        let root = base.join(&entry.root);
        if !matches(&root)? {
            return Ok(());
        }
        fs::rename(root, &trash)?;
        fs::File::open(base)?.sync_all()?;
    }
    fs::remove_dir_all(trash)?;
    fs::File::open(base)?.sync_all()
}

fn make_database_durable(conn: &Connection, path: &Path) -> Result<(), DomainError> {
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
    if busy != 0 {
        return Err(DomainError::new("COMMIT_FAILED", "database checkpoint is busy", true));
    }
    let database_dir = path.parent().ok_or_else(|| recovery_required("invalid database path"))?;
    let root = database_dir.parent().ok_or_else(|| recovery_required("invalid database root"))?;
    let flush = || -> std::io::Result<()> {
        fs::File::open(path)?.sync_all()?;
        fs::File::open(database_dir)?.sync_all()?;
        let sources = root.join("sources");
        if sources.is_dir() {
            fs::File::open(sources)?.sync_all()?;
        }
        fs::File::open(root)?.sync_all()
    };
    flush().map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))
}

pub fn open_configured_connection(db_path: &Path) -> Result<Connection, DomainError> {
    let conn = Connection::open(db_path)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    configure_connection(&conn)?;
    Ok(conn)
}

fn configure_connection(conn: &Connection) -> Result<(), DomainError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))
}

pub fn verify_db_integrity(conn: &Connection) -> Result<(), DomainError> {
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
    if integrity.to_lowercase() != "ok" {
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("sqlite integrity_check failed: {integrity}"),
            false,
        ));
    }
    let mut stmt = conn
        .prepare("PRAGMA foreign_key_check")
        .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
    let fk_violations: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
    if !fk_violations.is_empty() {
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("sqlite foreign_key_check violations: {:?}", fk_violations),
            false,
        ));
    }
    Ok(())
}

/// Reconcile non-terminal import jobs and active foreground learning leases on startup or after restore.
pub fn reconcile_interrupted_runtime_state(conn: &Connection, now: i64) -> Result<(), DomainError> {
    conn.execute(
        "UPDATE import_jobs
         SET state = 'interrupted', updated_at = ?1
         WHERE state IN ('queued', 'preparing', 'waiting_resource', 'extracting', 'ocr', 'analyzing', 'validating', 'committing', 'cancelling')",
        params![now],
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", format!("job reconciliation failed: {e}"), false))?;
    conn.execute(
        "UPDATE learning_sessions
         SET status = 'paused', lease_id = NULL
         WHERE status = 'active'",
        [],
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", format!("session reconciliation failed: {e}"), false))?;
    conn.execute(
        "UPDATE source_references SET availability = 'missing'
         WHERE availability = 'available' AND source_version_id IN (
             SELECT id FROM document_versions WHERE is_missing = 1
         )",
        [],
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", format!("source reconciliation failed: {e}"), false))?;
    reconcile_cloze_search_index(conn)
}

pub(crate) fn cloze_index_title<'a>(
    title: &'a str,
    payload: Option<&TemplatePayload>,
    parent_title: Option<&str>,
) -> std::borrow::Cow<'a, str> {
    let (prefix, fallback, answer) = match payload {
        Some(TemplatePayload::QT04 { blanks, .. }) => (
            "Điền từ:", "Luyện tập",
            blanks.first().and_then(|blank| blank.accepted_answers.first()).map(String::as_str),
        ),
        Some(TemplatePayload::FT03 { blanks, .. }) => (
            "Điền khuyết:", "Thẻ ghi nhớ", blanks.first().map(|blank| blank.answer.as_str()),
        ),
        Some(TemplatePayload::GT04 { mapping: Some(mapping), word_bank: Some(bank), .. }) => (
            "Hoàn thiện:", "Trò chơi",
            mapping.values().next()
                .and_then(|id| bank.iter().find(|token| &token.id == id))
                .map(|token| token.text.as_str()),
        ),
        _ => return title.into(),
    };
    // Older generated titles used the first blank's answer verbatim.
    if title.strip_prefix(prefix).map(str::trim) != answer || answer.is_none() {
        return title.into();
    }
    let parent = parent_title
        .filter(|parent| !parent.trim().is_empty() && Some(parent.trim()) != answer)
        .unwrap_or(fallback);
    format!("{prefix} {parent}").into()
}

fn reconcile_cloze_search_index(conn: &Connection) -> Result<(), DomainError> {
    let error = |e: rusqlite::Error| {
        DomainError::new("STORAGE_UNAVAILABLE", format!("search reconciliation failed: {e}"), false)
    };
    let mut stmt = conn.prepare(
        "SELECT f.rowid, f.title_raw, f.title_norm, cr.payload_json, parent.title
         FROM search_fts f JOIN entities e ON e.id = f.entity_id
         JOIN content_revisions cr ON cr.id = e.current_revision_id
         LEFT JOIN entities p ON p.id = e.parent_id
         LEFT JOIN content_revisions parent ON parent.id = p.current_revision_id
         WHERE e.template_id IN ('Q-T04', 'F-T03', 'G-T04') AND e.deleted_at IS NULL
           AND f.group_kind = 'practice'",
    ).map_err(error)?;
    let rows = stmt.query_map([], |row| Ok((
        row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
        row.get::<_, String>(3)?, row.get::<_, Option<String>>(4)?,
    ))).map_err(error)?.collect::<Result<Vec<_>, _>>().map_err(error)?;
    drop(stmt);
    let mut update = conn.prepare("UPDATE search_fts SET title_raw = ?1, title_norm = ?2 WHERE rowid = ?3")
        .map_err(error)?;
    for (id, old_title, old_norm, payload, parent) in rows {
        let parsed = serde_json::from_str::<TemplatePayload>(&payload).ok();
        let title = cloze_index_title(&old_title, parsed.as_ref(), parent.as_deref());
        let normalized = normalize_search_key(&title);
        if title != old_title || normalized != old_norm {
            update.execute(params![title.as_ref(), normalized, id]).map_err(error)?;
        }
    }
    Ok(())
}

fn initialize_schema(conn: &Connection, generation_id: &str) -> Result<(), DomainError> {
    // Deduplicate any legacy active review_events before creating the partial UNIQUE index
    let needs_review_dedup: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'review_events')
             AND NOT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_review_events_card_session_occ')",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        == 1;
    if needs_review_dedup {
        conn.execute(
            "UPDATE review_events
             SET undone_at = COALESCE(undone_at, committed_at)
             WHERE undone_at IS NULL
               AND rowid NOT IN (
                 SELECT MAX(rowid)
                 FROM review_events
                 WHERE undone_at IS NULL
                 GROUP BY card_id, session_id, occurrence_id
               )",
            [],
        )
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", format!("review_events dedup failed: {e}"), false))?;
    }

    conn.execute_batch(MIGRATION_0001)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", format!("migration failed: {e}"), false))?;
    ensure_editor_schema_columns(conn)?;

    let now = Utc::now().timestamp_millis();
    conn.execute(
        "INSERT OR IGNORE INTO db_meta
         (singleton, generation_id, schema_version, data_revision, event_sequence, created_at, updated_at)
         VALUES (1, ?1, ?2, 0, 0, ?3, ?3)",
        params![generation_id, CURRENT_SCHEMA_VERSION, now],
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;

    // Seed protected system folder "Chưa phân loại"
    conn.execute(
        "INSERT OR IGNORE INTO folders
         (id, name, normalized_name, is_system, metadata_rev, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, 1, ?4, ?4)",
        params![
            SYSTEM_UNCLASSIFIED_FOLDER_ID,
            SYSTEM_UNCLASSIFIED_FOLDER_NAME,
            normalize_entity_name(SYSTEM_UNCLASSIFIED_FOLDER_NAME),
            now
        ],
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;

    // Seed authoritative 31 default settings from Part O
    seed_default_settings(conn, now)?;
    Ok(())
}

pub(crate) fn ensure_editor_schema_columns(conn: &Connection) -> Result<(), DomainError> {
    let schema_error = |error: rusqlite::Error| DomainError::new(
        "STORAGE_UNAVAILABLE", format!("editor schema upgrade failed: {error}"), false,
    );
    for (table, column, migration) in [
        ("content_drafts", "source_ref_ids_json",
         "ALTER TABLE content_drafts ADD COLUMN source_ref_ids_json TEXT NOT NULL DEFAULT '[]'"),
        ("review_issues", "proposal_dependencies_json",
         "ALTER TABLE review_issues ADD COLUMN proposal_dependencies_json TEXT"),
    ] {
        let has_column: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            params![table, column], |row| row.get(0),
        ).map_err(schema_error)?;
        if !has_column {
            conn.execute(migration, []).map_err(schema_error)?;
        }
    }
    Ok(())
}

pub fn default_settings_map() -> Vec<(&'static str, Value)> {
    vec![
        ("appearance.theme", json!("system")),
        ("appearance.locale", json!("vi")),
        ("appearance.ui_scale", json!(100)),
        ("appearance.reading_scale", json!(100)),
        ("audio.enabled", json!(false)),
        ("audio.volume", json!(40)),
        ("audio.events.correct", json!(true)),
        ("audio.events.wrong", json!(true)),
        ("audio.events.complete", json!(true)),
        ("audio.events.flip", json!(false)),
        ("audio.events.game", json!(false)),
        ("audio.events.task", json!(false)),
        ("notification.enabled", json!(false)),
        ("notification.daily_review", json!(false)),
        ("notification.reminder_local_time", json!("20:00")),
        ("notification.task_completion", json!(true)),
        ("notification.quiet_while_learning", json!(true)),
        ("advanced.performance", json!("auto")),
        ("advanced.motion", json!("system")),
        ("advanced.sidebar", json!("auto")),
        ("advanced.remember_window", json!(true)),
        ("advanced.prefer_resume", json!(true)),
        ("advanced.focus_on_entry", json!(false)),
        ("advanced.show_fsrs_intervals", json!(true)),
        ("ai.enabled", json!(false)),
        ("ai.selected_model_id", Value::Null),
        ("backup.enabled", json!(false)),
        ("backup.frequency", json!("weekly")),
        ("backup.retention", json!(3)),
        ("backup.folder", Value::Null),
        ("shortcuts.overrides", json!({})),
    ]
}

pub fn seed_default_settings(conn: &Connection, now: i64) -> Result<(), DomainError> {
    for (k, v) in default_settings_map() {
        let encoded = serde_json::to_string(&v).unwrap_or_else(|_| "null".to_string());
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value_json, field_rev, updated_at)
             VALUES (?1, ?2, 1, ?3)",
            params![k, encoded, now],
        )
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    }
    Ok(())
}

fn read_meta(conn: &Connection) -> Result<DbMeta, DomainError> {
    conn.query_row(
        "SELECT generation_id, schema_version, data_revision, event_sequence
         FROM db_meta WHERE singleton = 1",
        [],
        |row| {
            Ok(DbMeta {
                generation_id: row.get(0)?,
                schema_version: row.get(1)?,
                data_revision: row.get(2)?,
                event_sequence: row.get(3)?,
            })
        },
    )
    .map_err(|e| DomainError::new("READ_FAILED", format!("db_meta unreadable: {e}"), false))
}

fn write_root_pointer_atomic(path: &Path, ptr: &RootPointer) -> Result<(), DomainError> {
    let tmp = path.with_file_name(format!("root_pointer.{}.tmp", Uuid::new_v4()));
    let res: Result<(), DomainError> = (|| {
        let data = serde_json::to_vec_pretty(ptr)
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
        fs::write(&tmp, &data)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        let file = fs::File::open(&tmp)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        file.sync_all().map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        drop(file);
        fs::rename(&tmp, path)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        if let Some(dir) = path.parent() {
            fs::File::open(dir).and_then(|d| d.sync_all()).map_err(recovery_required)?;
        }
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn db_initializes_with_31_defaults_and_system_folder() {
        let dir = tempdir().unwrap();
        let db = DbManager::open_or_init(dir.path()).unwrap();
        let (meta, (folder_count, settings_count)) = db
            .with_read(None, |conn, _| {
                let fc: i64 = conn
                    .query_row("SELECT COUNT(*) FROM folders WHERE id = ?1", [SYSTEM_UNCLASSIFIED_FOLDER_ID], |r| r.get(0))
                    .unwrap();
                let sc: i64 = conn
                    .query_row("SELECT COUNT(*) FROM settings", [], |r| r.get(0))
                    .unwrap();
                Ok((fc, sc))
            })
            .unwrap();
        assert_eq!(meta.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(folder_count, 1);
        assert_eq!(settings_count, 31);
    }

    #[test]
    fn idempotency_replays_same_payload_and_rejects_mismatch() {
        let dir = tempdir().unwrap();
        let db = DbManager::open_or_init(dir.path()).unwrap();
        let gen = db.current_meta().unwrap().generation_id;

        let (m1, r1, ev1) = db
            .with_write("req-1", Some(&gen), "create_folder", &json!({"name": "A"}), |ctx| {
                ctx.emit_event("library.metadata_changed", json!({"folder_id": "f1"}));
                Ok(json!({"id": "f1"}))
            })
            .unwrap();
        assert_eq!(m1.data_revision, 1);
        assert_eq!(ev1.len(), 1);

        // Replay identical request -> returns exact response, 0 new events, same revision
        let (m2, r2, ev2): (_, Value, _) = db
            .with_write("req-1", Some(&gen), "create_folder", &json!({"name": "A"}), |_| {
                panic!("must not re-execute handler on idempotent replay");
            })
            .unwrap();
        assert_eq!(m2.data_revision, 1);
        assert_eq!(r1, r2);
        assert!(ev2.is_empty());

        // Same request_id with different payload -> IDEMPOTENCY_CONFLICT (F3-24)
        let err = db
            .with_write::<_, Value, _>("req-1", Some(&gen), "create_folder", &json!({"name": "B"}), |_| {
                Ok(json!({}))
            })
            .unwrap_err();
        assert_eq!(err.code, "IDEMPOTENCY_CONFLICT");
    }

    #[test]
    fn sql_guards_reject_invalid_template_and_non_flashcard_schedule() {
        let dir = tempdir().unwrap();
        let db = DbManager::open_or_init(dir.path()).unwrap();
        let conn = db.lock_writer().unwrap();
        let now = Utc::now().timestamp_millis();

        conn.execute(
            "INSERT INTO topics (id, folder_id, title, normalized_name, kind, created_at, updated_at)
             VALUES ('t1', ?1, 'Test', 'test', 'structured', ?2, ?2)",
            params![SYSTEM_UNCLASSIFIED_FOLDER_ID, now],
        )
        .unwrap();

        // Wrong template on slide must fail CHECK
        let bad_tpl = conn.execute(
            "INSERT INTO entities (id, topic_id, parent_id, kind, template_id, created_at, updated_at)
             VALUES ('e1', 't1', 'p1', 'slide', 'F-T01', ?1, ?1)",
            params![now],
        );
        assert!(bad_tpl.is_err());

        // Schedule referencing a chapter entity must fail trigger
        conn.execute(
            "INSERT INTO entities (id, topic_id, parent_id, kind, template_id, created_at, updated_at)
             VALUES ('ch1', 't1', NULL, 'chapter', NULL, ?1, ?1)",
            params![now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO content_revisions (id, entity_id, origin, payload_json, payload_hash, semantic_hash, created_at)
             VALUES ('rev1', 'ch1', 'source', '{\"title\":\"C1\"}', 'h1', 's1', ?1)",
            params![now],
        )
        .unwrap();
        let bad_sched = conn.execute(
            "INSERT INTO flashcard_schedules (card_id, recall_revision_id, schedule_version, state, stability, difficulty, due_at, last_review_at, updated_at)
             VALUES ('ch1', 'rev1', 1, 'learning', 1.0, 5.0, ?1, ?1, ?1)",
            params![now],
        );
        assert!(bad_sched.is_err());

        // Immutable content_revisions update must fail trigger
        let bad_upd = conn.execute("UPDATE content_revisions SET title = 'mutated' WHERE id = 'rev1'", []);
        assert!(bad_upd.is_err());
    }

    #[test]
    fn root_swap_changes_generation_and_blocks_old_generation_writes() {
        let dir = tempdir().unwrap();
        let db = DbManager::open_or_init(dir.path()).unwrap();
        let old_gen = db.current_meta().unwrap().generation_id;

        let new_gen = Uuid::new_v4().to_string();
        let new_meta = db.swap_active_root("root-v2", &new_gen).unwrap();
        assert_eq!(new_meta.generation_id, new_gen);

        // Old generation write rejected (F3-23)
        let err = db
            .with_write::<_, Value, _>("req-old", Some(&old_gen), "test", &json!({}), |_| Ok(json!({})))
            .unwrap_err();
        assert_eq!(err.code, "DATABASE_GENERATION_CHANGED");
    }
    #[test]
    fn existing_data_with_a_missing_pointer_or_db_enters_recovery() {
        let dir = tempdir().unwrap();
        let db = DbManager::open_or_init(dir.path()).unwrap();
        let db_path = db.active_db_path().unwrap();
        let pointer = dir.path().join("root_pointer.json");
        let saved = dir.path().join("saved-pointer");
        drop(db);
        fs::rename(&pointer, &saved).unwrap();
        assert_eq!(DbManager::open_or_init(dir.path()).err().unwrap().code, "RESTORE_RECOVERY_REQUIRED");
        assert!(db_path.exists());
        assert!(!pointer.exists());
        fs::rename(&saved, &pointer).unwrap();
        fs::rename(&db_path, dir.path().join("saved-db")).unwrap();
        let previous = fs::read(&pointer).unwrap();
        assert_eq!(DbManager::open_or_init(dir.path()).err().unwrap().code, "RESTORE_RECOVERY_REQUIRED");
        assert!(!db_path.exists());
        assert_eq!(fs::read(&pointer).unwrap(), previous);
    }

    #[test]
    fn retirements_resume_only_for_roots_recorded_by_a_committed_swap() {
        for already_renamed in [false, true] {
            let dir = tempdir().unwrap();
            let db = DbManager::open_or_init(dir.path()).unwrap();
            let old = db.active_root_dir().unwrap();
            let unknown = dir.path().join("root-unknown");
            fs::create_dir(&unknown).unwrap();
            fs::write(unknown.join("source"), b"retain").unwrap();
            let err = db.swap_active_root_with_init("root-aborted", "aborted", |_| {
                Err(DomainError::new("COMMIT_FAILED", "fixture interruption", true))
            }).unwrap_err();
            assert_eq!(err.code, "COMMIT_FAILED");
            assert_eq!(db.active_root_dir().unwrap(), old);
            assert!(old.is_dir());
            db.swap_active_root("root-replacement", "replacement").unwrap();
            let pointer_path = dir.path().join("root_pointer.json");
            let pointer = read_root_pointer(&pointer_path).unwrap().unwrap();
            let trash = dir.path().join(&pointer.pending_retirements[0].trash);
            drop(db);
            if already_renamed { fs::rename(&old, &trash).unwrap(); }
            for _ in 0..2 {
                let db = DbManager::open_or_init(dir.path()).unwrap();
                assert_eq!(db.current_meta().unwrap().generation_id, "replacement");
                db.finish_root_retirements().unwrap();
                assert!(!old.exists());
                assert!(!trash.exists());
                assert_eq!(fs::read(unknown.join("source")).unwrap(), b"retain");
                assert!(dir.path().join("root-aborted").exists());
                assert!(read_root_pointer(&pointer_path).unwrap().unwrap().pending_retirements.is_empty());
            }
        }
    }

}
