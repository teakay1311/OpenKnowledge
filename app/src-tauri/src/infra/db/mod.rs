use crate::domain::types::{
    canonical_json_sha256, normalize_entity_name, DomainError, EventEnvelope,
    CURRENT_SCHEMA_VERSION, SYSTEM_UNCLASSIFIED_FOLDER_ID, SYSTEM_UNCLASSIFIED_FOLDER_NAME,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use uuid::Uuid;

const MIGRATION_0001: &str = include_str!("migrations/0001_init.sql");

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RootPointer {
    pub active_root: String,
    pub database_generation_id: String,
    pub pointer_version: i64,
    pub updated_at: i64,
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
}

impl DbManager {
    pub fn open_or_init(base_dir: &Path) -> Result<Self, DomainError> {
        fs::create_dir_all(base_dir)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;

        let pointer_path = base_dir.join("root_pointer.json");
        let pointer = if pointer_path.exists() {
            let raw = fs::read_to_string(&pointer_path).map_err(|e| {
                DomainError::new("RESTORE_RECOVERY_REQUIRED", e.to_string(), false)
            })?;
            serde_json::from_str::<RootPointer>(&raw).map_err(|e| {
                DomainError::new("RESTORE_RECOVERY_REQUIRED", e.to_string(), false)
            })?
        } else {
            let gen_id = Uuid::new_v4().to_string();
            let root_name = "root-v1".to_string();
            let ptr = RootPointer {
                active_root: root_name,
                database_generation_id: gen_id,
                pointer_version: 1,
                updated_at: Utc::now().timestamp_millis(),
            };
            write_root_pointer_atomic(&pointer_path, &ptr)?;
            ptr
        };

        let active_root_dir = base_dir.join(&pointer.active_root);
        let db_dir = active_root_dir.join("database");
        fs::create_dir_all(&db_dir)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        let db_path = db_dir.join("knowledge.sqlite");

        let conn = open_configured_connection(&db_path)?;
        initialize_schema(&conn, &pointer.database_generation_id)?;

        Ok(Self {
            base_dir: base_dir.to_path_buf(),
            active_db_path: Mutex::new(db_path),
            writer_lock: Arc::new(Mutex::new(conn)),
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
        let mut conn_guard = self.lock_writer()?;
        let mut path_guard = self
            .active_db_path
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "db path lock poisoned", true))?;

        let new_db_dir = self.base_dir.join(new_root_name).join("database");
        fs::create_dir_all(&new_db_dir)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        let new_db_path = new_db_dir.join("knowledge.sqlite");

        let new_conn = open_configured_connection(&new_db_path)?;
        initialize_schema(&new_conn, new_generation_id)?;
        // Stamp new generation_id cleanly inside restored DB
        let now = Utc::now().timestamp_millis();
        new_conn
            .execute(
                "UPDATE db_meta SET generation_id = ?1, updated_at = ?2 WHERE singleton = 1",
                params![new_generation_id, now],
            )
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;

        verify_db_integrity(&new_conn)?;

        let pointer_path = self.base_dir.join("root_pointer.json");
        let prev_ver = fs::read_to_string(&pointer_path)
            .ok()
            .and_then(|s| serde_json::from_str::<RootPointer>(&s).ok())
            .map(|p| p.pointer_version)
            .unwrap_or(0);

        let next_pointer = RootPointer {
            active_root: new_root_name.to_string(),
            database_generation_id: new_generation_id.to_string(),
            pointer_version: prev_ver + 1,
            updated_at: now,
        };
        write_root_pointer_atomic(&pointer_path, &next_pointer)?;

        let meta = read_meta(&new_conn)?;
        *conn_guard = new_conn;
        *path_guard = new_db_path;
        Ok(meta)
    }

    /// Create a consistent SQLite snapshot using the official Online Backup API (Spec F §11.4)
    pub fn backup_to_file(&self, dest_path: &Path) -> Result<DbMeta, DomainError> {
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
        Ok(meta)
    }
}

pub fn open_configured_connection(db_path: &Path) -> Result<Connection, DomainError> {
    let conn = Connection::open(db_path)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    Ok(conn)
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
        .filter_map(Result::ok)
        .collect();
    if !fk_violations.is_empty() {
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("sqlite foreign_key_check violations: {:?}", fk_violations),
            false,
        ));
    }
    Ok(())
}

fn initialize_schema(conn: &Connection, generation_id: &str) -> Result<(), DomainError> {
    conn.execute_batch(MIGRATION_0001)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", format!("migration failed: {e}"), false))?;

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
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(ptr)
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
    fs::write(&tmp, &data)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    let file = fs::File::open(&tmp)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    let _ = file.sync_all();
    drop(file);
    fs::rename(&tmp, path)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    if let Some(dir) = path.parent() {
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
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
}
