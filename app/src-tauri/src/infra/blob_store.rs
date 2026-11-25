use crate::domain::types::DomainError;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

const STREAM_BUF_SIZE: usize = 1024 * 1024; // 1 MiB baseline (Spec B §3)

#[derive(Debug, Clone)]
pub struct StagedBlob {
    pub sha256: String,
    pub relative_path: String,
    pub absolute_path: PathBuf,
    pub byte_length: u64,
}

/// Content-addressed immutable blob store under `<active_root>/sources/<sha256>`.
/// Enforces no-symlink traversal, 1 MiB streaming SHA-256 copy, before/after stat check,
/// and reference pinning so GC never unlinks in-use blobs.
pub struct BlobStore {
    root_dir: PathBuf,
    pins: Mutex<HashMap<String, usize>>,
}

impl BlobStore {
    pub fn new(active_root: &Path) -> Result<Self, DomainError> {
        let sources = active_root.join("sources");
        let staging = active_root.join("staging");
        fs::create_dir_all(&sources)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        fs::create_dir_all(&staging)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
        Ok(Self {
            root_dir: active_root.to_path_buf(),
            pins: Mutex::new(HashMap::new()),
        })
    }

    pub fn sources_dir(&self) -> PathBuf {
        self.root_dir.join("sources")
    }

    pub fn staging_dir(&self) -> PathBuf {
        self.root_dir.join("staging")
    }

    /// Stage an external file safely: regular file only (no symlink following),
    /// stream copy + SHA-256, verify source size/mtime unchanged during copy, atomic rename.
    pub fn stage_external_file(&self, external_path: &Path) -> Result<StagedBlob, DomainError> {
        let meta_before = fs::symlink_metadata(external_path)
            .map_err(|e| DomainError::new("SOURCE_NOT_FOUND", e.to_string(), false))?;
        if !meta_before.is_file() {
            return Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                "only regular files can be imported (no directories or symlinks)",
                false,
            ));
        }

        let size_before = meta_before.len();
        let mtime_before = meta_before.modified().ok();

        let mut src = File::open(external_path)
            .map_err(|e| DomainError::new("PERMISSION_DENIED", e.to_string(), false))?;
        let tmp_name = format!("blob-{}.tmp", Uuid::new_v4());
        let tmp_path = self.staging_dir().join(tmp_name);
        let mut dst = File::create(&tmp_path)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; STREAM_BUF_SIZE];
        let mut total_bytes: u64 = 0;

        loop {
            let n = src
                .read(&mut buf)
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            dst.write_all(&buf[..n])
                .map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
            total_bytes += n as u64;
        }
        dst.sync_all()
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        drop(dst);

        // Verify source file did not mutate while copying (Spec B §3)
        let meta_after = fs::symlink_metadata(external_path)
            .map_err(|e| DomainError::new("SOURCE_NOT_FOUND", e.to_string(), true))?;
        if meta_after.len() != size_before || meta_after.modified().ok() != mtime_before {
            let _ = fs::remove_file(&tmp_path);
            return Err(DomainError::new(
                "SOURCE_CHANGED_DURING_COPY",
                "external file changed while staging; retry import",
                true,
            ));
        }

        let sha = hex::encode(hasher.finalize());
        let rel = format!("sources/{}", sha);
        let final_path = self.root_dir.join(&rel);

        if final_path.exists() {
            let _ = fs::remove_file(&tmp_path);
        } else {
            fs::rename(&tmp_path, &final_path)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
            if let Ok(d) = File::open(self.sources_dir()) {
                let _ = d.sync_all();
            }
        }

        self.pin(&sha);

        Ok(StagedBlob {
            sha256: sha,
            relative_path: rel,
            absolute_path: final_path,
            byte_length: total_bytes,
        })
    }

    pub fn stage_bytes(&self, bytes: &[u8]) -> Result<StagedBlob, DomainError> {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let sha = hex::encode(hasher.finalize());
        let rel = format!("sources/{}", sha);
        let final_path = self.root_dir.join(&rel);

        if !final_path.exists() {
            let tmp_path = self.staging_dir().join(format!("bytes-{}.tmp", Uuid::new_v4()));
            let mut f = File::create(&tmp_path)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
            f.write_all(bytes)
                .map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
            f.sync_all()
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
            drop(f);
            fs::rename(&tmp_path, &final_path)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        }
        self.pin(&sha);
        Ok(StagedBlob {
            sha256: sha,
            relative_path: rel,
            absolute_path: final_path,
            byte_length: bytes.len() as u64,
        })
    }

    pub fn resolve_blob_path(&self, sha256: &str) -> Result<PathBuf, DomainError> {
        if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(DomainError::invalid_input("sha256", "invalid blob hash"));
        }
        let path = self.sources_dir().join(sha256);
        if !path.is_file() {
            return Err(DomainError::not_found("SOURCE_NOT_FOUND", "blob missing on disk"));
        }
        Ok(path)
    }

    pub fn pin(&self, sha256: &str) {
        if let Ok(mut pins) = self.pins.lock() {
            *pins.entry(sha256.to_string()).or_insert(0) += 1;
        }
    }

    pub fn release(&self, sha256: &str) {
        if let Ok(mut pins) = self.pins.lock() {
            if let Some(cnt) = pins.get_mut(sha256) {
                if *cnt <= 1 {
                    pins.remove(sha256);
                } else {
                    *cnt -= 1;
                }
            }
        }
    }

    pub fn is_pinned(&self, sha256: &str) -> bool {
        self.pins
            .lock()
            .map(|p| p.get(sha256).copied().unwrap_or(0) > 0)
            .unwrap_or(true)
    }

    pub fn gc_unpinned_orphan(&self, sha256: &str) -> Result<bool, DomainError> {
        if self.is_pinned(sha256) {
            return Ok(false);
        }
        let path = self.sources_dir().join(sha256);
        if path.is_file() {
            fs::remove_file(&path)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn blob_store_dedups_by_sha256_and_honors_pins() {
        let dir = tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let sample = dir.path().join("doc.txt");
        fs::write(&sample, b"Knowledge offline content").unwrap();

        let b1 = store.stage_external_file(&sample).unwrap();
        let b2 = store.stage_external_file(&sample).unwrap();
        assert_eq!(b1.sha256, b2.sha256);
        assert_eq!(b1.byte_length, 25);
        assert!(store.is_pinned(&b1.sha256));
        assert!(!store.gc_unpinned_orphan(&b1.sha256).unwrap());

        store.release(&b1.sha256);
        assert!(store.is_pinned(&b1.sha256)); // pinned twice
        store.release(&b1.sha256);
        assert!(!store.is_pinned(&b1.sha256));
        assert!(store.gc_unpinned_orphan(&b1.sha256).unwrap());
    }
}
