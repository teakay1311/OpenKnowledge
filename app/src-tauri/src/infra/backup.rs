use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::types::{DomainError, CURRENT_SCHEMA_VERSION};
use crate::infra::ai::downloader::{verify_file_sha256, verify_gguf_header};
use crate::infra::ai::manifest::MODEL_CATALOG;
use crate::infra::db::{open_configured_connection, reconcile_interrupted_runtime_state, verify_db_integrity};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const BACKUP_FORMAT: &str = "knowledge_backup";
pub const BACKUP_FORMAT_VERSION: u32 = 1;
const MAX_BACKUP_ENTRIES: usize = 100_000;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RESTORE_UNCOMPRESSED_BYTES: u64 = 8 * 1024 * 1024 * 1024; // 8 GiB cap

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntryMeta {
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupCounts {
    pub topics: i64,
    pub chapters: i64,
    pub lessons: i64,
    pub flashcards: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub format: String,
    pub format_version: u32,
    pub schema_version: i64,
    pub backup_id: String,
    pub created_at: String,
    pub app_build: String,
    pub snapshot_revision: i64,
    pub kind: String, // "manual" | "auto" | "safety"
    pub includes_models: bool,
    pub counts: BackupCounts,
    pub entries: Vec<BackupEntryMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupCreatedReceipt {
    pub backup_id: String,
    pub archive_path: String,
    pub archive_sha256: String,
    pub size_bytes: u64,
    pub counts: BackupCounts,
    pub includes_models: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestorePreflightReport {
    pub valid: bool,
    pub manifest: BackupManifest,
    pub archive_sha256: String,
    pub size_bytes: u64,
}

fn sha256_file(path: &Path) -> Result<(String, u64), DomainError> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    if !meta.is_file() {
        return Err(DomainError::new(
            "BACKUP_FAILED",
            "expected regular file for backup/restore",
            false,
        ));
    }
    let mut f = File::open(path)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex::encode(hasher.finalize()), total))
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn validate_archive_entry_path(name: &str) -> Result<(), DomainError> {
    if name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains('\0')
        || name.contains(':')
    {
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("unsafe archive entry path: {name}"),
            false,
        ));
    }
    if name == "manifest.json" || name == "database/snapshot.sqlite" {
        return Ok(());
    }
    if let Some(rest) = name.strip_prefix("sources/") {
        if is_sha256_hex(rest) {
            return Ok(());
        }
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("invalid content-addressed source path: {name}"),
            false,
        ));
    }
    if let Some(rest) = name.strip_prefix("models/") {
        if MODEL_CATALOG
            .iter()
            .any(|m| format!("{}/{}", m.id, m.filename) == rest)
        {
            return Ok(());
        }
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("model entry outside pinned catalog allowlist: {name}"),
            false,
        ));
    }
    Err(DomainError::new(
        "RESTORE_INVALID",
        format!("entry outside backup allowlist: {name}"),
        false,
    ))
}

fn validate_manifest_entry_binding(e: &BackupEntryMeta) -> Result<(), DomainError> {
    if let Some(rest) = e.relative_path.strip_prefix("sources/") {
        if rest != e.sha256 {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("source entry {} filename does not match declared sha256", e.relative_path),
                false,
            ));
        }
    } else if let Some(rest) = e.relative_path.strip_prefix("models/") {
        let Some(cat) = MODEL_CATALOG
            .iter()
            .find(|m| format!("{}/{}", m.id, m.filename) == rest)
        else {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("model entry {} not in pinned catalog", e.relative_path),
                false,
            ));
        };
        if e.sha256 != cat.sha256 || e.size_bytes != cat.expected_bytes {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("model entry {} does not match pinned catalog SHA-256/size", e.relative_path),
                false,
            ));
        }
    }
    Ok(())
}

/// Create a consistent `.knowledgebackup` ZIP64 archive using SQLite Online Backup API,
/// SHA-256 entry manifest, staging file, verification, fsync, and atomic rename (Spec F §11.4).
pub fn create_backup_archive(
    boot: &AppBootstrap,
    dest_path: &Path,
    kind: &str,
    includes_models: bool,
) -> Result<BackupCreatedReceipt, DomainError> {
    let active_root = boot.db.active_root_dir()?;
    // Guard: destination must never reside inside app data or cache dirs (unless internal safety backup)
    if kind != "safety" {
        boot.ensure_outside_app_dirs(
            dest_path,
            "Không thể lưu bản sao lưu vào bên trong thư mục dữ liệu ứng dụng.",
        ).map_err(|mut error| { error.code = "INVALID_BACKUP_DESTINATION".into(); error })?;
    }

    let backup_id = Uuid::new_v4().to_string();
    let stage_dir = boot.data_dir.join("staging_backup").join(&backup_id);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;

    let tmp_archive = dest_path.with_extension(format!("knowledgebackup.{}.tmp", &backup_id[..8]));
    let mut pinned_shas: Vec<String> = Vec::new();
    let mut renamed = false;

    let write_res: Result<(BackupManifest, String, u64), DomainError> = (|| {
        let db_snap_path = stage_dir.join("snapshot.sqlite");
        let query = format!(
            "SELECT sb.sha256 FROM source_blobs sb
             WHERE sb.state = 'ready'
               AND {}",
            crate::infra::db::SOURCE_BLOB_IN_USE_PREDICATE
        );
        let (meta, (counts, blob_shas)) = boot.db.backup_to_file_with_lock(&db_snap_path, |conn, _| {
            let counts = BackupCounts {
                topics: conn
                    .query_row("SELECT COUNT(*) FROM topics WHERE deleted_at IS NULL", [], |r| r.get(0))
                    .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?,
                chapters: conn
                    .query_row("SELECT COUNT(*) FROM entities WHERE kind = 'chapter' AND deleted_at IS NULL", [], |r| r.get(0))
                    .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?,
                lessons: conn
                    .query_row("SELECT COUNT(*) FROM entities WHERE kind = 'lesson' AND deleted_at IS NULL", [], |r| r.get(0))
                    .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?,
                flashcards: conn
                    .query_row("SELECT COUNT(*) FROM entities WHERE kind = 'flashcard' AND deleted_at IS NULL", [], |r| r.get(0))
                    .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?,
            };
            let mut st = conn
                .prepare(&query)
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
            let blob_shas = st
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?
                .collect::<Result<Vec<String>, _>>()
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;

            let blobs = boot
                .blobs
                .read()
                .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob store lock poisoned", true))?;
            for sha in &blob_shas {
                blobs.pin(sha);
                pinned_shas.push(sha.clone());
            }
            Ok((counts, blob_shas))
        })?;

        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        }

        let out_file = File::create(&tmp_archive)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let mut zw = ZipWriter::new(out_file);
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(true);
        let stored_opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(true);

        let mut entries = Vec::new();
        let mut missing_safety_shas: Vec<String> = Vec::new();

        // 1. sources/<sha256> (checked before database/snapshot.sqlite so safety backup can mark missing blobs)
        for sha in &blob_shas {
            let src_path = active_root.join("sources").join(sha);
            if !fs::symlink_metadata(&src_path).map(|m| m.is_file()).unwrap_or(false) {
                if kind == "safety" {
                    missing_safety_shas.push(sha.clone());
                    continue;
                }
                return Err(DomainError::new(
                    "SOURCE_NOT_FOUND",
                    format!("Thiếu tệp nguồn cục bộ ({sha}) khi tạo bản sao lưu."),
                    false,
                ));
            }
            let (actual_sha, sz) = sha256_file(&src_path)?;
            if actual_sha != *sha {
                if kind == "safety" {
                    missing_safety_shas.push(sha.clone());
                    continue;
                }
                return Err(DomainError::new(
                    "BACKUP_FAILED",
                    "source blob checksum changed unexpectedly during backup",
                    false,
                ));
            }
            let rel = format!("sources/{sha}");
            write_file_into_zip(&mut zw, &rel, &src_path, opts)?;
            entries.push(BackupEntryMeta {
                relative_path: rel,
                size_bytes: sz,
                sha256: actual_sha,
            });
        }

        if !missing_safety_shas.is_empty() {
            let snap_conn = open_configured_connection(&db_snap_path)?;
            for sha in &missing_safety_shas {
                snap_conn
                    .execute(
                        "UPDATE document_versions SET blob_sha256 = NULL, is_missing = 1 WHERE blob_sha256 = ?1",
                        [sha],
                    )
                    .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
                snap_conn
                    .execute("DELETE FROM source_blobs WHERE sha256 = ?1", [sha])
                    .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
            }
            drop(snap_conn);
        }

        // 2. database/snapshot.sqlite
        let (db_sha, db_size) = sha256_file(&db_snap_path)?;
        write_file_into_zip(&mut zw, "database/snapshot.sqlite", &db_snap_path, opts)?;
        entries.push(BackupEntryMeta {
            relative_path: "database/snapshot.sqlite".into(),
            size_bytes: db_size,
            sha256: db_sha,
        });

        // 3. Optional verified models (strictly pinned catalog entries, Stored to avoid multi-GB deflate)
        if includes_models {
            let models_root = boot.data_dir.join("models");
            for entry in MODEL_CATALOG {
                let p = models_root.join(entry.id).join(entry.filename);
                if fs::symlink_metadata(&p).map(|m| m.is_file()).unwrap_or(false) {
                    verify_file_sha256(&p, entry.sha256, entry.expected_bytes)?;
                    let rel = format!("models/{}/{}", entry.id, entry.filename);
                    write_file_into_zip(&mut zw, &rel, &p, stored_opts)?;
                    entries.push(BackupEntryMeta {
                        relative_path: rel,
                        size_bytes: entry.expected_bytes,
                        sha256: entry.sha256.to_string(),
                    });
                }
            }
        }

        let manifest = BackupManifest {
            format: BACKUP_FORMAT.into(),
            format_version: BACKUP_FORMAT_VERSION,
            schema_version: CURRENT_SCHEMA_VERSION,
            backup_id: backup_id.clone(),
            created_at: Utc::now().to_rfc3339(),
            app_build: env!("CARGO_PKG_VERSION").into(),
            snapshot_revision: meta.data_revision,
            kind: kind.to_string(),
            includes_models,
            counts: counts.clone(),
            entries,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), false))?;
        zw.start_file("manifest.json", opts)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        zw.write_all(&manifest_bytes)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let inner_file = zw
            .finish()
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let _ = inner_file.sync_all();

        // Re-read verify staged archive before atomic rename and reuse its computed SHA-256 & size!
        let preflight = validate_restore_archive(&tmp_archive)?;

        fs::rename(&tmp_archive, dest_path)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        renamed = true;
        Ok((manifest, preflight.archive_sha256, preflight.size_bytes))
    })();

    // Always release blob pins, staging dir & orphaned tmp_archive
    if let Ok(blobs) = boot.blobs.read() {
        for sha in &pinned_shas {
            blobs.release(sha);
        }
    }
    let _ = fs::remove_dir_all(&stage_dir);
    if !renamed {
        let _ = fs::remove_file(&tmp_archive);
    }

    let (manifest, archive_sha256, size_bytes) = write_res?;
    if let Some(dir) = dest_path.parent() {
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }

    Ok(BackupCreatedReceipt {
        backup_id: manifest.backup_id,
        archive_path: dest_path.to_string_lossy().to_string(),
        archive_sha256,
        size_bytes,
        counts: manifest.counts,
        includes_models,
        created_at: manifest.created_at,
    })
}

/// Preflight-validate a `.knowledgebackup` archive (entry allowlist, SHA-256 of every entry, SQLite integrity & FK).
pub fn validate_restore_archive(archive_path: &Path) -> Result<RestorePreflightReport, DomainError> {
    let (archive_sha256, size_bytes) = sha256_file(archive_path)?;
    let f = File::open(archive_path)
        .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
    let mut archive = ZipArchive::new(f)
        .map_err(|e| DomainError::new("RESTORE_INVALID", format!("corrupt backup zip: {e}"), false))?;

    if archive.len() > MAX_BACKUP_ENTRIES {
        return Err(DomainError::new("RESTORE_INVALID", "archive entry count exceeds limit", false));
    }

    let mut seen_casefold = HashSet::new();
    let mut archive_entries = HashSet::new();
    for i in 0..archive.len() {
        let ent = archive
            .by_index(i)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
        if ent.is_dir() {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                "archive must not contain directory entries",
                false,
            ));
        }
        let name = ent.name().to_string();
        validate_archive_entry_path(&name)?;
        if !seen_casefold.insert(name.to_lowercase()) {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("duplicate/case-colliding entry: {name}"),
                false,
            ));
        }
        archive_entries.insert(name);
    }

    let manifest: BackupManifest = {
        let m_ent = archive
            .by_name("manifest.json")
            .map_err(|_| DomainError::new("RESTORE_INVALID", "missing manifest.json", false))?;
        let mut buf = Vec::new();
        m_ent
            .take(MAX_MANIFEST_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
        if buf.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(DomainError::new("RESTORE_INVALID", "manifest exceeds size limit", false));
        }
        serde_json::from_slice(&buf)
            .map_err(|e| DomainError::new("RESTORE_INVALID", format!("invalid manifest JSON: {e}"), false))?
    };

    if manifest.format != BACKUP_FORMAT || manifest.format_version != BACKUP_FORMAT_VERSION {
        return Err(DomainError::new("SCHEMA_UNSUPPORTED", "unsupported backup format version", false));
    }
    if manifest.schema_version < 1 || manifest.schema_version > CURRENT_SCHEMA_VERSION {
        return Err(DomainError::new("SCHEMA_UNSUPPORTED", "unsupported backup schema version", false));
    }

    // Verify exact entry set & SHA-256 of EVERY listed entry (reject duplicates & unmanifested entries)
    let mut expected_map: BTreeMap<String, &BackupEntryMeta> = BTreeMap::new();
    let mut total_expected_bytes: u64 = 0;
    for e in &manifest.entries {
        validate_archive_entry_path(&e.relative_path)?;
        validate_manifest_entry_binding(e)?;
        if e.relative_path == "manifest.json" || expected_map.insert(e.relative_path.clone(), e).is_some() {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("duplicate or invalid manifest entry: {}", e.relative_path),
                false,
            ));
        }
        total_expected_bytes = total_expected_bytes.saturating_add(e.size_bytes);
        if total_expected_bytes > MAX_RESTORE_UNCOMPRESSED_BYTES {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                "backup uncompressed size exceeds safety limit",
                false,
            ));
        }
    }
    if !expected_map.contains_key("database/snapshot.sqlite") {
        return Err(DomainError::new("RESTORE_INVALID", "backup missing database/snapshot.sqlite", false));
    }
    for name in &archive_entries {
        if name != "manifest.json" && !expected_map.contains_key(name) {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("unmanifested archive entry: {name}"),
                false,
            ));
        }
    }

    let temp_check_dir = std::env::temp_dir().join(format!("kb-restore-preflight-{}", Uuid::new_v4()));
    fs::create_dir_all(&temp_check_dir)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

    let verify_res: Result<(), DomainError> = (|| {
        let mut buf = vec![0u8; 256 * 1024];
        for (rel, exp) in &expected_map {
            let zf = archive
                .by_name(rel)
                .map_err(|_| DomainError::new("RESTORE_INVALID", format!("missing entry {rel}"), false))?;
            let mut limited = zf.take(exp.size_bytes.saturating_add(1));
            let mut hasher = Sha256::new();
            let mut total = 0u64;
            let mut db_out = if rel == "database/snapshot.sqlite" {
                Some(File::create(temp_check_dir.join("check.sqlite")).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?)
            } else {
                None
            };
            loop {
                let n = limited.read(&mut buf).map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
                if n == 0 {
                    break;
                }
                total = total.saturating_add(n as u64);
                if total > exp.size_bytes {
                    return Err(DomainError::new(
                        "RESTORE_INVALID",
                        format!("entry {rel} exceeds declared size"),
                        false,
                    ));
                }
                hasher.update(&buf[..n]);
                if let Some(ref mut f) = db_out {
                    f.write_all(&buf[..n]).map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
                }
            }
            let actual_sha = hex::encode(hasher.finalize());
            if total != exp.size_bytes || actual_sha != exp.sha256 {
                return Err(DomainError::new(
                    "RESTORE_INVALID",
                    format!("entry {rel} failed SHA-256 verification"),
                    false,
                ));
            }
        }
        let check_conn = open_configured_connection(&temp_check_dir.join("check.sqlite"))?;
        verify_db_integrity(&check_conn)?;
        let db_schema: i64 = check_conn
            .query_row("SELECT schema_version FROM db_meta WHERE singleton = 1", [], |r| r.get(0))
            .map_err(|_| DomainError::new("RESTORE_INVALID", "snapshot missing db_meta schema_version", false))?;
        if db_schema < 1 || db_schema > CURRENT_SCHEMA_VERSION || db_schema != manifest.schema_version {
            return Err(DomainError::new(
                "SCHEMA_UNSUPPORTED",
                "snapshot schema_version mismatches manifest or app version",
                false,
            ));
        }
        // Preflight works on a disposable copy. Older snapshots lack the draft refs column.
        crate::infra::db::ensure_editor_schema_columns(&check_conn)?;
        // Safety snapshots mark unpackageable blobs as missing before validation, so the
        // same reference check applies to every archive kind.
        {
            let query = format!("SELECT sb.sha256 FROM source_blobs sb WHERE sb.state='ready' AND {}",
                crate::infra::db::SOURCE_BLOB_IN_USE_PREDICATE);
            let mut st = check_conn.prepare(&query)
                .map_err(|_| DomainError::new("RESTORE_INVALID", "snapshot missing source_blobs/document_versions tables", false))?;
            let referenced: Vec<String> = st
                .query_map([], |r| r.get(0))
                .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?
                .collect::<Result<Vec<String>, _>>()
                .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
            for sha in referenced {
                let rel = format!("sources/{sha}");
                if !expected_map.contains_key(&rel) {
                    return Err(DomainError::new(
                        "RESTORE_INVALID",
                        format!("backup missing referenced source blob {rel}"),
                        false,
                    ));
                }
            }
        }
        Ok(())
    })();

    let _ = fs::remove_dir_all(&temp_check_dir);
    verify_res?;

    Ok(RestorePreflightReport {
        valid: true,
        manifest,
        archive_sha256,
        size_bytes,
    })
}

/// Execute atomic crash-safe Restore (Spec F §13, A §10):
/// 1. Preflight archive
/// 2. Enter maintenance barrier
/// 3. Create mandatory safety backup
/// 4. Extract DB + sources into fresh `root-<uuid>`
/// 5. Atomic `swap_active_root` with brand-new `database_generation_id`
/// 6. Refresh BlobStore & exit maintenance
pub fn execute_atomic_restore(
    boot: &AppBootstrap,
    archive_path: &Path,
) -> Result<(String, String), DomainError> {
    boot.enter_maintenance()?;
    let res = boot.try_acquire_model_guard().and_then(|_guard| execute_atomic_restore_in_maintenance(boot, archive_path));
    boot.leave_maintenance();
    res
}

/// Caller must already hold `boot.enter_maintenance()` and call `boot.leave_maintenance()` afterward.
pub fn execute_atomic_restore_in_maintenance(
    boot: &AppBootstrap,
    archive_path: &Path,
) -> Result<(String, String), DomainError> {
    let preflight = validate_restore_archive(archive_path)?;

    let new_gen = Uuid::new_v4().to_string();
    let new_root_name = format!("root-{new_gen}");
    let new_root_dir = boot.data_dir.join(&new_root_name);
    let staged_models_dir = boot
        .data_dir
        .join("models")
        .join(format!(".staging-{}", &new_gen[..8]));
    let mut swapped = false;
    let mut prepared = false;

    let res = (|| -> Result<(String, String), DomainError> {
        // Mandatory safety backup before touching active pointer
        let safety_dir = boot.data_dir.join("safety_backups");
        fs::create_dir_all(&safety_dir)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let safety_path = safety_dir.join(format!(
            "safety-{}-{}.knowledgebackup",
            Utc::now().format("%Y%m%d-%H%M%S"),
            &Uuid::new_v4().to_string()[..6]
        ));
        let _safety = create_backup_archive(boot, &safety_path, "safety", false)?;

        fs::create_dir(&new_root_dir)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        prepared = true;
        fs::create_dir(new_root_dir.join("database"))
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        fs::create_dir_all(new_root_dir.join("sources"))
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

        let f = File::open(archive_path)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
        let mut archive = ZipArchive::new(f)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;

        let mut buf = vec![0u8; 256 * 1024];
        for e in &preflight.manifest.entries {
            validate_manifest_entry_binding(e)?;
            let zf = archive
                .by_name(&e.relative_path)
                .map_err(|_| DomainError::new("RESTORE_INVALID", "entry vanished", false))?;
            if zf.is_dir() {
                return Err(DomainError::new("RESTORE_INVALID", "unexpected directory entry", false));
            }
            let is_model = e.relative_path.starts_with("models/");
            let dst = if e.relative_path == "database/snapshot.sqlite" {
                new_root_dir.join("database").join("knowledge.sqlite")
            } else if let Some(rest) = e.relative_path.strip_prefix("sources/") {
                new_root_dir.join("sources").join(rest)
            } else if let Some(rest) = e.relative_path.strip_prefix("models/") {
                let mp = staged_models_dir.join(rest);
                if let Some(p) = mp.parent() {
                    let _ = fs::create_dir_all(p);
                }
                mp
            } else {
                continue;
            };
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut out = File::create(&dst)
                .map_err(|err| DomainError::new("STORAGE_INSUFFICIENT", err.to_string(), true))?;
            // Re-verify size + SHA-256 inline during extraction (eliminates TOCTOU & zip bomb)
            let mut limited = zf.take(e.size_bytes.saturating_add(1));
            let mut hasher = Sha256::new();
            let mut written = 0u64;
            loop {
                let n = limited
                    .read(&mut buf)
                    .map_err(|err| DomainError::new("RESTORE_INVALID", err.to_string(), false))?;
                if n == 0 {
                    break;
                }
                written = written.saturating_add(n as u64);
                if written > e.size_bytes {
                    return Err(DomainError::new("RESTORE_INVALID", "entry size exceeded during restore", false));
                }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n])
                    .map_err(|err| DomainError::new("STORAGE_INSUFFICIENT", err.to_string(), true))?;
            }
            let actual_sha = hex::encode(hasher.finalize());
            if written != e.size_bytes || actual_sha != e.sha256 {
                return Err(DomainError::new(
                    "RESTORE_INVALID",
                    format!("entry {} checksum mismatch during restore", e.relative_path),
                    false,
                ));
            }
            out.sync_all().map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
            drop(out);
            if is_model {
                verify_gguf_header(&dst).map_err(|_| {
                    DomainError::new(
                        "RESTORE_INVALID",
                        format!("model entry {} failed GGUF header verification", e.relative_path),
                        false,
                    )
                })?;
            }
        }

        // Move verified catalog models into place BEFORE flipping the root pointer so errors never hide a committed generation
        if staged_models_dir.is_dir() {
            let live_models_dir = boot.data_dir.join("models");
            move_dir_recursive(&staged_models_dir, &live_models_dir)
                .map_err(|err| DomainError::new("STORAGE_INSUFFICIENT", err.to_string(), true))?;
            let _ = fs::remove_dir_all(&staged_models_dir);
        }

        // Hash outside SQLite and outside the root-swap writer lock. The caller
        // holds the maintenance and model leases across verification and publication.
        let verified = MODEL_CATALOG.iter().map(|entry|
            crate::infra::ai::downloader::VerifiedModel::open(&boot.data_dir,entry)
        ).collect::<Result<Vec<_>,_>>()?;
        let new_meta = boot.swap_data_root(&new_root_name, &new_gen, |conn| {
            let now=Utc::now().timestamp_millis();
            reconcile_interrupted_runtime_state(conn, now)?;
            let tx=conn.transaction().map_err(|e|DomainError::new("RESTORE_INVALID",e.to_string(),false))?;
            for (entry,file) in MODEL_CATALOG.iter().zip(&verified) {
                if let Some(file)=file {
                    crate::infra::ai::manifest::record_verified_model(&tx,entry,file,None,now)?;
                } else {
                    // A snapshot can describe an installation on a different machine.
                    tx.execute("DELETE FROM model_installations WHERE model_id=?1",[entry.id])
                        .map_err(|e|DomainError::new("RESTORE_INVALID",e.to_string(),false))?;
                }
            }
            tx.commit().map_err(|e|DomainError::new("RESTORE_INVALID",e.to_string(),false))
        })?;
        swapped = true;
        // Refresh cached settings after DB and BlobStore have both switched.
        boot.sync_remember_window_from_db();
        Ok((new_meta.generation_id, safety_path.to_string_lossy().to_string()))
    })();

    let _ = fs::remove_dir_all(&staged_models_dir);
    if prepared && !swapped && res.as_ref().is_err_and(|error| error.code != "RESTORE_RECOVERY_REQUIRED") {
        let _ = fs::remove_dir_all(&new_root_dir);
    }
    res
}

fn move_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            move_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            if fs::rename(&p, &target).is_err() {
                fs::copy(&p, &target)?;
                let _ = fs::remove_file(&p);
            }
        }
    }
    Ok(())
}

fn write_file_into_zip<W: Write + std::io::Seek>(
    zw: &mut ZipWriter<W>,
    entry_name: &str,
    src_path: &Path,
    opts: SimpleFileOptions,
) -> Result<(), DomainError> {
    zw.start_file(entry_name, opts)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    let mut f = File::open(src_path)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    std::io::copy(&mut f, zw)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    Ok(())
}

/// Keep strictly the newest `retention` auto-backup archives in `folder`.
pub fn prune_auto_backups(folder: &Path, retention: usize) {
    if retention == 0 || !folder.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = rd
        .flatten()
        .filter_map(|ent| {
            let p = ent.path();
            let name = p.file_name()?.to_str()?;
            if name.starts_with("Knowledge-Auto-") && name.ends_with(".knowledgebackup") {
                let mtime = ent.metadata().ok()?.modified().ok()?;
                Some((mtime, p))
            } else {
                None
            }
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_path) in files.into_iter().skip(retention) {
        let _ = fs::remove_file(old_path);
    }
}
