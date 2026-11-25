use crate::domain::types::DomainError;
use crate::infra::ai::manifest::{is_allowed_download_host, ModelManifestEntry};
use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const DISK_MIN_RESERVE_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB (Spec F §8.6)

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadCheckpoint {
    pub model_id: String,
    pub revision: String,
    pub expected_bytes: u64,
    pub expected_sha256: String,
    pub durable_bytes: u64,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub expected_bytes: u64,
    pub phase: String, // "downloading" | "verifying" | "installing"
}

/// Verify GGUF magic header (`GGUF` + little-endian version 2 or 3) before loading (Spec F §8.6).
pub fn verify_gguf_header(path: &Path) -> Result<(), DomainError> {
    let mut f = File::open(path)
        .map_err(|e| DomainError::new("MODEL_INCOMPATIBLE", e.to_string(), false))?;
    let mut hdr = [0u8; 8];
    f.read_exact(&mut hdr)
        .map_err(|_| DomainError::new("MODEL_INCOMPATIBLE", "truncated GGUF header", false))?;
    if &hdr[0..4] != b"GGUF" {
        return Err(DomainError::new(
            "MODEL_INCOMPATIBLE",
            "file missing GGUF magic bytes",
            false,
        ));
    }
    let ver = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    if ver < 2 || ver > 3 {
        return Err(DomainError::new(
            "MODEL_INCOMPATIBLE",
            format!("unsupported GGUF version {ver}"),
            false,
        ));
    }
    Ok(())
}

/// Stream-hash entire file SHA-256 and compare against pinned manifest hash.
pub fn verify_file_sha256(path: &Path, expected_hex: &str, expected_bytes: u64) -> Result<(), DomainError> {
    let meta = fs::metadata(path)
        .map_err(|e| DomainError::new("MODEL_HASH_MISMATCH", e.to_string(), false))?;
    if meta.len() != expected_bytes {
        return Err(DomainError::new(
            "MODEL_HASH_MISMATCH",
            format!("byte size mismatch: got {}, expected {}", meta.len(), expected_bytes),
            false,
        ));
    }
    let mut f = File::open(path)
        .map_err(|e| DomainError::new("MODEL_HASH_MISMATCH", e.to_string(), false))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| DomainError::new("MODEL_HASH_MISMATCH", e.to_string(), false))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_hex) {
        return Err(DomainError::new(
            "MODEL_HASH_MISMATCH",
            format!("SHA-256 mismatch: expected {}, got {}", expected_hex, actual),
            false,
        ));
    }
    Ok(())
}

pub fn check_volume_space(target_dir: &Path, remaining_bytes: u64, expected_bytes: u64) -> Result<u64, DomainError> {
    fs::create_dir_all(target_dir)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    let free = fs2::available_space(target_dir)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
    let reserve = DISK_MIN_RESERVE_BYTES.max(expected_bytes / 20);
    let required = remaining_bytes.saturating_add(reserve);
    if free < required {
        return Err(DomainError::new(
            "STORAGE_INSUFFICIENT",
            format!("Cần tối thiểu {} MB trống nhưng ổ đĩa còn {} MB.", required / 1_000_000, free / 1_000_000),
            false,
        ));
    }
    Ok(free)
}

/// Download a pinned model with Range/ETag checkpointing, cooperative pause/cancel,
/// SHA-256 + GGUF header verification, quarantine on corruption, and atomic rename install (Spec F §8.4, §8.6).
pub async fn download_and_verify_model<F>(
    models_dir: &Path,
    downloads_dir: &Path,
    entry: &ModelManifestEntry,
    override_url: Option<&str>,
    pause_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<PathBuf, DomainError>
where
    F: FnMut(DownloadProgress),
{
    if !entry.manifest_approved {
        return Err(DomainError::new(
            "MODEL_INCOMPATIBLE",
            "model manifest is not approved for download",
            false,
        ));
    }

    fs::create_dir_all(downloads_dir)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    let install_dir = models_dir.join(entry.id);
    fs::create_dir_all(&install_dir)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;

    let part_path = downloads_dir.join(format!("{}.part", entry.filename));
    let ckpt_path = downloads_dir.join(format!("{}.ckpt.json", entry.filename));
    let final_path = install_dir.join(entry.filename);

    // Load and reconcile durable checkpoint
    let mut ckpt: Option<DownloadCheckpoint> = fs::read_to_string(&ckpt_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let mut offset: u64 = 0;

    if let Some(ref c) = ckpt {
        if c.revision == entry.revision && c.expected_sha256 == entry.sha256 && part_path.is_file() {
            let actual_len = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
            if actual_len >= c.durable_bytes {
                // Truncate any unflushed tail beyond durable_bytes (Spec F §8.6)
                if actual_len > c.durable_bytes {
                    if let Ok(f) = OpenOptions::new().write(true).open(&part_path) {
                        let _ = f.set_len(c.durable_bytes);
                    }
                }
                offset = c.durable_bytes;
            } else {
                // Local file shorter than checkpoint -> do NOT silently append
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    "Tệp tải dở không khớp điểm lưu, vui lòng tải lại từ đầu.",
                    true,
                ));
            }
        } else {
            ckpt = None;
        }
    }

    let remaining = entry.expected_bytes.saturating_sub(offset);
    check_volume_space(downloads_dir, remaining, entry.expected_bytes)?;

    let url = override_url
        .map(|s| s.to_string())
        .unwrap_or_else(|| entry.download_url());

    // Enforce HTTPS allowlist (except localhost for local unit test server)
    let parsed_url = reqwest::Url::parse(&url)
        .map_err(|_| DomainError::new("MODEL_DOWNLOAD_FAILED", "invalid download URL", false))?;
    let host = parsed_url.host_str().unwrap_or("");
    if !is_allowed_download_host(host) {
        return Err(DomainError::new(
            "MODEL_DOWNLOAD_FAILED",
            format!("host '{host}' is not in the approved model allowlist"),
            false,
        ));
    }

    if offset < entry.expected_bytes {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 5 {
                    return attempt.error("too many redirects");
                }
                let h = attempt.url().host_str().unwrap_or("");
                if !is_allowed_download_host(h) {
                    return attempt.error("redirect to non-allowlisted host blocked");
                }
                attempt.follow()
            }))
            .build()
            .map_err(|e| DomainError::new("MODEL_DOWNLOAD_FAILED", e.to_string(), true))?;

        let mut req = client.get(&url);
        if offset > 0 {
            req = req.header(RANGE, format!("bytes={offset}-"));
            if let Some(ref etag) = ckpt.as_ref().and_then(|c| c.etag.clone()) {
                req = req.header(IF_RANGE, etag);
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|e| DomainError::new("MODEL_DOWNLOAD_FAILED", e.to_string(), true))?;

        let status = resp.status();
        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        if offset > 0 {
            if status != StatusCode::PARTIAL_CONTENT {
                // 200 full-body or 416 -> do NOT append blindly (Spec F §8.6)
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    format!("Máy chủ không hỗ trợ tiếp tục tải (HTTP {status}). Vui lòng xác nhận tải lại từ đầu."),
                    true,
                ));
            }
            let valid_range = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .map(|cr| cr.starts_with(&format!("bytes {offset}-")) && cr.ends_with(&format!("/{}", entry.expected_bytes)))
                .unwrap_or(false);
            if !valid_range {
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    "Content-Range trả về không khớp tệp tải dở.",
                    true,
                ));
            }
        } else if !status.is_success() {
            return Err(DomainError::new(
                "MODEL_DOWNLOAD_FAILED",
                format!("Tải model thất bại (HTTP {status})."),
                status.is_server_error(),
            ));
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(offset > 0)
            .write(true)
            .truncate(offset == 0)
            .open(&part_path)
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

        let mut stream = resp.bytes_stream();
        let mut since_sync: u64 = 0;

        while let Some(chunk_res) = stream.next().await {
            if cancel_flag.load(Ordering::Relaxed) {
                drop(file);
                let _ = fs::remove_file(&part_path);
                let _ = fs::remove_file(&ckpt_path);
                return Err(DomainError::new("CANCELLED", "model download cancelled", false));
            }
            if pause_flag.load(Ordering::Relaxed) {
                let _ = file.sync_all();
                save_checkpoint(&ckpt_path, entry, offset, etag.clone());
                return Err(DomainError::new("PAUSED", "model download paused", true));
            }

            let chunk = chunk_res
                .map_err(|e| DomainError::new("MODEL_DOWNLOAD_FAILED", e.to_string(), true))?;
            file.write_all(&chunk)
                .map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
            offset += chunk.len() as u64;
            since_sync += chunk.len() as u64;

            if since_sync >= 4 * 1024 * 1024 {
                let _ = file.sync_all();
                save_checkpoint(&ckpt_path, entry, offset, etag.clone());
                since_sync = 0;
            }
            on_progress(DownloadProgress {
                model_id: entry.id.to_string(),
                downloaded_bytes: offset,
                expected_bytes: entry.expected_bytes,
                phase: "downloading".into(),
            });
        }
        file.sync_all()
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        save_checkpoint(&ckpt_path, entry, offset, etag);
    }

    // Full SHA-256 + GGUF header verification (Spec F §8.4)
    on_progress(DownloadProgress {
        model_id: entry.id.to_string(),
        downloaded_bytes: entry.expected_bytes,
        expected_bytes: entry.expected_bytes,
        phase: "verifying".into(),
    });

    if let Err(err) = verify_file_sha256(&part_path, entry.sha256, entry.expected_bytes)
        .and_then(|_| verify_gguf_header(&part_path))
    {
        // Quarantine invalid file inside downloads/quarantine instead of silently loading or losing trace
        let q_dir = downloads_dir.join("quarantine");
        let _ = fs::create_dir_all(&q_dir);
        let _ = fs::rename(&part_path, q_dir.join(format!("{}.quarantined", entry.filename)));
        let _ = fs::remove_file(&ckpt_path);
        return Err(err);
    }

    on_progress(DownloadProgress {
        model_id: entry.id.to_string(),
        downloaded_bytes: entry.expected_bytes,
        expected_bytes: entry.expected_bytes,
        phase: "installing".into(),
    });

    fs::rename(&part_path, &final_path)
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
    let _ = fs::remove_file(&ckpt_path);
    Ok(final_path)
}

fn save_checkpoint(path: &Path, entry: &ModelManifestEntry, durable_bytes: u64, etag: Option<String>) {
    let ckpt = DownloadCheckpoint {
        model_id: entry.id.to_string(),
        revision: entry.revision.to_string(),
        expected_bytes: entry.expected_bytes,
        expected_sha256: entry.sha256.to_string(),
        durable_bytes,
        etag,
    };
    if let Ok(bytes) = serde_json::to_vec(&ckpt) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}
