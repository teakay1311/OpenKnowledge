use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::types::{DomainError, CURRENT_SCHEMA_VERSION};
use crate::infra::db::{open_configured_connection, verify_db_integrity};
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
    let allowed = name == "manifest.json"
        || name == "database/snapshot.sqlite"
        || name.starts_with("sources/")
        || name.starts_with("models/");
    if !allowed {
        return Err(DomainError::new(
            "RESTORE_INVALID",
            format!("entry outside backup allowlist: {name}"),
            false,
        ));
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
    // Guard: destination must never reside inside active data root
    if dest_path.starts_with(&boot.data_dir) && kind != "safety" {
        return Err(DomainError::new(
            "INVALID_INPUT",
            "Không thể lưu bản sao lưu vào bên trong thư mục dữ liệu ứng dụng.",
            false,
        ));
    }

    let backup_id = Uuid::new_v4().to_string();
    let stage_dir = boot.data_dir.join("staging_backup").join(&backup_id);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;

    let db_snap_path = stage_dir.join("snapshot.sqlite");
    let meta = boot.db.backup_to_file(&db_snap_path)?;

    // Read counts and referenced blobs directly from the consistent snapshot DB!
    let snap_conn = open_configured_connection(&db_snap_path)?;
    let counts = BackupCounts {
        topics: snap_conn.query_row("SELECT COUNT(*) FROM topics WHERE deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
        chapters: snap_conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'chapter' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
        lessons: snap_conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'lesson' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
        flashcards: snap_conn.query_row("SELECT COUNT(*) FROM entities WHERE kind = 'flashcard' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap_or(0),
    };
    let blob_shas: Vec<String> = {
        let mut st = snap_conn
            .prepare("SELECT sha256 FROM source_blobs WHERE state = 'ready'")
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let rows = st.query_map([], |r| r.get(0)).unwrap().filter_map(Result::ok).collect();
        rows
    };
    drop(snap_conn);

    // Pin blobs during archive write
    {
        let blobs = boot.blobs.read().unwrap();
        for sha in &blob_shas {
            blobs.pin(sha);
        }
    }

    let tmp_archive = dest_path.with_extension("knowledgebackup.tmp");
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    }

    let write_res: Result<BackupManifest, DomainError> = (|| {
        let out_file = File::create(&tmp_archive)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let mut zw = ZipWriter::new(out_file);
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(true);

        let mut entries = Vec::new();

        // 1. database/snapshot.sqlite
        let (db_sha, db_size) = sha256_file(&db_snap_path)?;
        write_file_into_zip(&mut zw, "database/snapshot.sqlite", &db_snap_path, opts)?;
        entries.push(BackupEntryMeta {
            relative_path: "database/snapshot.sqlite".into(),
            size_bytes: db_size,
            sha256: db_sha,
        });

        // 2. sources/<sha256>
        for sha in &blob_shas {
            let src_path = active_root.join("sources").join(sha);
            if src_path.is_file() {
                let (actual_sha, sz) = sha256_file(&src_path)?;
                if actual_sha != *sha {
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
        }

        // 3. Optional verified models
        if includes_models {
            let models_root = boot.data_dir.join("models");
            if models_root.is_dir() {
                for mid in ["qwen3-0.6b", "qwen3-1.7b"] {
                    let mdir = models_root.join(mid);
                    if let Ok(rd) = fs::read_dir(&mdir) {
                        for ent in rd.flatten() {
                            let p = ent.path();
                            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("gguf") {
                                let fname = ent.file_name().to_string_lossy().to_string();
                                let (msha, msz) = sha256_file(&p)?;
                                let rel = format!("models/{mid}/{fname}");
                                write_file_into_zip(&mut zw, &rel, &p, opts)?;
                                entries.push(BackupEntryMeta {
                                    relative_path: rel,
                                    size_bytes: msz,
                                    sha256: msha,
                                });
                            }
                        }
                    }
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
        Ok(manifest)
    })();

    // Always release blob pins & staging dir
    {
        let blobs = boot.blobs.read().unwrap();
        for sha in &blob_shas {
            blobs.release(sha);
        }
    }
    let _ = fs::remove_dir_all(&stage_dir);

    let manifest = match write_res {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_file(&tmp_archive);
            return Err(e);
        }
    };

    // Re-read verify staged archive before atomic rename!
    validate_restore_archive(&tmp_archive)?;

    fs::rename(&tmp_archive, dest_path)
        .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
    if let Some(dir) = dest_path.parent() {
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }

    let (archive_sha256, size_bytes) = sha256_file(dest_path)?;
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
    for i in 0..archive.len() {
        let ent = archive
            .by_index(i)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
        let name = ent.name().to_string();
        validate_archive_entry_path(&name)?;
        if !seen_casefold.insert(name.to_lowercase()) {
            return Err(DomainError::new(
                "RESTORE_INVALID",
                format!("duplicate/case-colliding entry: {name}"),
                false,
            ));
        }
    }

    let manifest: BackupManifest = {
        let m_ent = archive
            .by_name("manifest.json")
            .map_err(|_| DomainError::new("RESTORE_INVALID", "missing manifest.json", false))?;
        let mut buf = Vec::new();
        m_ent
            .take(MAX_MANIFEST_BYTES)
            .read_to_end(&mut buf)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
        serde_json::from_slice(&buf)
            .map_err(|e| DomainError::new("RESTORE_INVALID", format!("invalid manifest JSON: {e}"), false))?
    };

    if manifest.format != BACKUP_FORMAT || manifest.format_version != BACKUP_FORMAT_VERSION {
        return Err(DomainError::new("SCHEMA_UNSUPPORTED", "unsupported backup format version", false));
    }
    if manifest.schema_version > CURRENT_SCHEMA_VERSION {
        return Err(DomainError::new("SCHEMA_UNSUPPORTED", "backup schema newer than app version", false));
    }

    // Verify exact entry set & SHA-256 of EVERY listed entry
    let mut expected_map: BTreeMap<String, &BackupEntryMeta> = BTreeMap::new();
    for e in &manifest.entries {
        validate_archive_entry_path(&e.relative_path)?;
        expected_map.insert(e.relative_path.clone(), e);
    }
    if !expected_map.contains_key("database/snapshot.sqlite") {
        return Err(DomainError::new("RESTORE_INVALID", "backup missing database/snapshot.sqlite", false));
    }

    let temp_check_dir = std::env::temp_dir().join(format!("kb-restore-preflight-{}", Uuid::new_v4()));
    fs::create_dir_all(&temp_check_dir)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

    let verify_res: Result<(), DomainError> = (|| {
        for (rel, exp) in &expected_map {
            let mut zf = archive
                .by_name(rel)
                .map_err(|_| DomainError::new("RESTORE_INVALID", format!("missing entry {rel}"), false))?;
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; 256 * 1024];
            let mut total = 0u64;
            let mut db_out = if rel == "database/snapshot.sqlite" {
                Some(File::create(temp_check_dir.join("check.sqlite")).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?)
            } else {
                None
            };
            loop {
                let n = zf.read(&mut buf).map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                if let Some(ref mut f) = db_out {
                    f.write_all(&buf[..n]).map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
                }
                total += n as u64;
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
    let preflight = validate_restore_archive(archive_path)?;
    boot.enter_maintenance()?;

    let res = (|| -> Result<(String, String), DomainError> {
        // Mandatory safety backup before touching active pointer
        let safety_dir = boot.data_dir.join("safety_backups");
        fs::create_dir_all(&safety_dir)
            .map_err(|e| DomainError::new("BACKUP_FAILED", e.to_string(), true))?;
        let safety_path = safety_dir.join(format!("safety-{}.knowledgebackup", Utc::now().format("%Y%m%d-%H%M%S")));
        let _safety = create_backup_archive(boot, &safety_path, "safety", false)?;

        let new_gen = Uuid::new_v4().to_string();
        let new_root_name = format!("root-{}", &new_gen[..8]);
        let new_root_dir = boot.data_dir.join(&new_root_name);
        fs::create_dir_all(new_root_dir.join("database"))
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        fs::create_dir_all(new_root_dir.join("sources"))
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

        let f = File::open(archive_path)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;
        let mut archive = ZipArchive::new(f)
            .map_err(|e| DomainError::new("RESTORE_INVALID", e.to_string(), false))?;

        for e in &preflight.manifest.entries {
            let mut zf = archive
                .by_name(&e.relative_path)
                .map_err(|_| DomainError::new("RESTORE_INVALID", "entry vanished", false))?;
            let dst = if e.relative_path == "database/snapshot.sqlite" {
                new_root_dir.join("database").join("knowledge.sqlite")
            } else if let Some(rest) = e.relative_path.strip_prefix("sources/") {
                new_root_dir.join("sources").join(rest)
            } else if let Some(rest) = e.relative_path.strip_prefix("models/") {
                let mp = boot.data_dir.join("models").join(rest);
                if let Some(p) = mp.parent() {
                    let _ = fs::create_dir_all(p);
                }
                mp
            } else {
                continue;
            };
            let mut out = File::create(&dst)
                .map_err(|err| DomainError::new("STORAGE_INSUFFICIENT", err.to_string(), true))?;
            std::io::copy(&mut zf, &mut out)
                .map_err(|err| DomainError::new("STORAGE_INSUFFICIENT", err.to_string(), true))?;
            let _ = out.sync_all();
        }

        let new_meta = boot.db.swap_active_root(&new_root_name, &new_gen)?;
        boot.refresh_blob_store()?;
        Ok((new_meta.generation_id, safety_path.to_string_lossy().to_string()))
    })();

    boot.leave_maintenance();
    res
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
