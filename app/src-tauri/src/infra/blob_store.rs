use crate::domain::types::DomainError;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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
    pins: Arc<Mutex<HashMap<String, usize>>>,
}

pub(crate) struct PinnedSourceBlob {
    sha256: String,
    path: PathBuf,
    metadata: fs::Metadata,
    pins: Arc<Mutex<HashMap<String, usize>>>,
}

impl PinnedSourceBlob {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn verify(&self, byte_length: u64) -> bool {
        BlobStore::existing_blob_matches(&self.path, &self.sha256, byte_length) && self.is_current()
    }

    pub(crate) fn is_current(&self) -> bool {
        fs::symlink_metadata(&self.path).is_ok_and(|current| {
            current.is_file()
                && current.dev() == self.metadata.dev()
                && current.ino() == self.metadata.ino()
                && current.len() == self.metadata.len()
                && current.modified().ok() == self.metadata.modified().ok()
        })
    }
}

impl Drop for PinnedSourceBlob {
    fn drop(&mut self) {
        release_pin(&self.pins, &self.sha256);
    }
}

fn release_pin(pins: &Mutex<HashMap<String, usize>>, sha256: &str) {
    if let Ok(mut pins) = pins.lock() {
        if let Some(count) = pins.get_mut(sha256) {
            if *count <= 1 {
                pins.remove(sha256);
            } else {
                *count -= 1;
            }
        }
    }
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
            pins: Arc::new(Mutex::new(HashMap::new())),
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

        let parent = external_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let name = external_path.file_name().ok_or_else(|| DomainError::invalid_input("path", "missing filename"))?;
        let parent = fs::canonicalize(parent).map_err(|e| DomainError::new("PERMISSION_DENIED", e.to_string(), false))?;
        let mut src = crate::infra::safe_file::open_regular_beneath(&parent, Path::new(name))
            .map_err(|e| DomainError::new("PERMISSION_DENIED", e.to_string(), false))?;
        let opened = src.metadata().map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        if opened.dev() != meta_before.dev() || opened.ino() != meta_before.ino() {
            return Err(DomainError::new("SOURCE_CHANGED_DURING_COPY", "source replaced before staging", true));
        }
        let tmp_name = format!("blob-{}.tmp", Uuid::new_v4());
        let tmp_path = self.staging_dir().join(tmp_name);
        let stage_res: Result<(String, u64), DomainError> = (|| {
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
            if !meta_after.is_file() || meta_after.dev() != opened.dev() || meta_after.ino() != opened.ino() || meta_after.len() != size_before || meta_after.modified().ok() != mtime_before {
                return Err(DomainError::new(
                    "SOURCE_CHANGED_DURING_COPY",
                    "external file changed while staging; retry import",
                    true,
                ));
            }
            Ok((hex::encode(hasher.finalize()), total_bytes))
        })();

        let (sha, total_bytes) = match stage_res {
            Ok(v) => v,
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(err);
            }
        };
        let sha = sha.to_ascii_lowercase();
        let rel = format!("sources/{}", sha);
        let final_path = self.root_dir.join(&rel);

        self.pin(&sha);
        if Self::existing_blob_matches(&final_path, &sha, total_bytes) {
            let _ = fs::remove_file(&tmp_path);
        } else if let Err(e) = fs::rename(&tmp_path, &final_path) {
            self.release(&sha);
            let _ = fs::remove_file(&tmp_path);
            return Err(DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true));
        } else {
            self.sync_sources_dir();
        }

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
        let sha = hex::encode(hasher.finalize()).to_ascii_lowercase();
        let rel = format!("sources/{}", sha);
        let final_path = self.root_dir.join(&rel);
        let total_bytes = bytes.len() as u64;

        self.pin(&sha);
        if !Self::existing_blob_matches(&final_path, &sha, total_bytes) {
            let tmp_path = self.staging_dir().join(format!("bytes-{}.tmp", Uuid::new_v4()));
            let write_res: Result<(), DomainError> = (|| {
                let mut f = File::create(&tmp_path)
                    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
                f.write_all(bytes)
                    .map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
                f.sync_all()
                    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
                drop(f);
                fs::rename(&tmp_path, &final_path)
                    .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
                self.sync_sources_dir();
                Ok(())
            })();
            if let Err(err) = write_res {
                self.release(&sha);
                let _ = fs::remove_file(&tmp_path);
                return Err(err);
            }
        }
        Ok(StagedBlob {
            sha256: sha,
            relative_path: rel,
            absolute_path: final_path,
            byte_length: total_bytes,
        })
    }

    fn sync_sources_dir(&self) {
        if let Ok(d) = File::open(self.sources_dir()) {
            let _ = d.sync_all();
        }
    }

    fn existing_blob_matches(path: &Path, expected_sha: &str, expected_bytes: u64) -> bool {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        if !meta.is_file() || meta.len() != expected_bytes {
            return false;
        }
        let Ok(mut f) = File::open(path) else {
            return false;
        };
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut read_bytes = 0u64;
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    read_bytes += n as u64;
                    hasher.update(&buf[..n]);
                }
                Err(_) => return false,
            }
        }
        read_bytes == expected_bytes && hex::encode(hasher.finalize()) == expected_sha
    }

    fn normalize_sha256_hex(sha256: &str) -> Result<String, DomainError> {
        if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(DomainError::invalid_input("sha256", "invalid blob hash"));
        }
        Ok(sha256.to_ascii_lowercase())
    }

    pub fn resolve_blob_path(&self, sha256: &str) -> Result<PathBuf, DomainError> {
        let sha = Self::normalize_sha256_hex(sha256)?;
        let path = self.sources_dir().join(&sha);
        if !fs::symlink_metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
            return Err(DomainError::not_found("SOURCE_NOT_FOUND", "blob missing on disk"));
        }
        Ok(path)
    }

    pub fn pin(&self, sha256: &str) {
        let key = sha256.to_ascii_lowercase();
        if let Ok(mut pins) = self.pins.lock() {
            *pins.entry(key).or_insert(0) += 1;
        }
    }

    pub fn release(&self, sha256: &str) {
        release_pin(&self.pins, &sha256.to_ascii_lowercase());
    }

    pub(crate) fn pin_source(&self, sha256: &str) -> Result<Option<PinnedSourceBlob>, DomainError> {
        let sha256 = Self::normalize_sha256_hex(sha256)?;
        let path = self.sources_dir().join(&sha256);
        let mut pins = self.pins.lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob pin lock poisoned", true))?;
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return Ok(None);
        };
        if !metadata.is_file() {
            return Ok(None);
        }
        *pins.entry(sha256.clone()).or_insert(0) += 1;
        Ok(Some(PinnedSourceBlob { sha256, path, metadata, pins: self.pins.clone() }))
    }

    pub fn is_pinned(&self, sha256: &str) -> bool {
        let key = sha256.to_ascii_lowercase();
        self.pins
            .lock()
            .map(|p| p.get(&key).copied().unwrap_or(0) > 0)
            .unwrap_or(true)
    }

    pub fn gc_unpinned_orphan(&self, sha256: &str) -> Result<GcOutcome, DomainError> {
        Ok(self.with_unpinned_source(sha256, |path| self.remove_unpinned_source_file(path))?
            .unwrap_or(GcOutcome::Pinned))
    }

    /// The callback must not acquire the pin mutex again. DB callers hold the writer first.
    pub(crate) fn with_unpinned_source<T>(&self, sha256: &str, work: impl FnOnce(&Path) -> Result<T, DomainError>) -> Result<Option<T>, DomainError> {
        let sha = Self::normalize_sha256_hex(sha256)?;
        let pins = self
            .pins
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "blob pin lock poisoned", true))?;
        if pins.get(&sha).copied().unwrap_or(0) > 0 {
            return Ok(None);
        }
        let path = self.sources_dir().join(&sha);
        work(&path).map(Some)
    }

    pub(crate) fn remove_unpinned_source_file(&self, path: &Path) -> Result<GcOutcome, DomainError> {
        if fs::symlink_metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
            fs::remove_file(&path)
                .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
            self.sync_sources_dir();
            return Ok(GcOutcome::Removed);
        }
        Ok(GcOutcome::NotFound)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GcOutcome {
    Removed,
    NotFound,
    Pinned,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn postrelease_stages_a_relative_filename_without_a_parent() {
        if std::env::var_os("KNOWLEDGE_RELATIVE_SOURCE_CHILD").is_some() {
            let store = BlobStore::new(Path::new("isolated-storage")).unwrap();
            let blob = store.stage_external_file(Path::new("doc.txt")).unwrap();
            assert_eq!(fs::read(blob.absolute_path).unwrap(), b"relative document");
            return;
        }
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("doc.txt"), b"relative document").unwrap();
        // Run in a child so changing cwd cannot interfere with other parallel tests.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "infra::blob_store::tests::postrelease_stages_a_relative_filename_without_a_parent"])
            .env("KNOWLEDGE_RELATIVE_SOURCE_CHILD", "1").current_dir(directory.path()).status().unwrap();
        assert!(status.success());
    }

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
        assert_eq!(store.gc_unpinned_orphan(&b1.sha256).unwrap(), GcOutcome::Pinned);

        store.release(&b1.sha256);
        assert!(store.is_pinned(&b1.sha256)); // pinned twice
        store.release(&b1.sha256);
        assert!(!store.is_pinned(&b1.sha256));
        assert_eq!(store.gc_unpinned_orphan(&b1.sha256).unwrap(), GcOutcome::Removed);
    }

    #[test]
    fn gc_unpinned_orphan_rejects_path_traversal() {
        let dir = tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let err = store.gc_unpinned_orphan("../../etc/passwd").unwrap_err();
        assert_eq!(err.code, "INVALID_INPUT");
        let err2 = store.gc_unpinned_orphan("not-a-valid-sha").unwrap_err();
        assert_eq!(err2.code, "INVALID_INPUT");
    }
}
