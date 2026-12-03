use crate::domain::types::DomainError;
use crate::infra::ai::manifest::{is_allowed_download_url, ModelManifestEntry};
use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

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

pub fn verify_installed_model(data_dir: &Path, entry: &ModelManifestEntry) -> Result<PathBuf, DomainError> {
    let model = VerifiedModel::open(data_dir, entry)?.ok_or_else(|| DomainError::new("MODEL_INCOMPATIBLE","Model file is missing",false))?;
    model.check_current()?;
    Ok(model.path())
}

pub(crate) struct VerifiedModel {
    data_dir: PathBuf,
    relative: PathBuf,
    identity: fs::Metadata,
}

impl VerifiedModel {
    pub(crate) fn open(data_dir: &Path, entry: &ModelManifestEntry) -> Result<Option<Self>, DomainError> {
        use crate::infra::safe_file::open_regular_beneath;
        let relative = Path::new("models").join(entry.id).join(entry.filename);
        let mut file = match open_regular_beneath(data_dir, &relative) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(DomainError::new("MODEL_INCOMPATIBLE", error.to_string(), false)),
        };
        let identity = file.metadata().map_err(|e| DomainError::new("MODEL_INCOMPATIBLE", e.to_string(), false))?;
        if identity.len() != entry.expected_bytes { return Err(DomainError::new("MODEL_HASH_MISMATCH", "Model size differs from catalog",false)); }
        use std::io::Seek;
        verify_gguf_reader(&mut file)?;
        file.rewind().map_err(|e| DomainError::new("MODEL_INCOMPATIBLE",e.to_string(),false))?;
        verify_sha_reader(&mut file, entry.sha256, None)?;
        let verified = Self { data_dir:data_dir.into(), relative, identity };
        verified.check_current()?;
        Ok(Some(verified))
    }

    pub(crate) fn path(&self) -> PathBuf { self.data_dir.join(&self.relative) }

    pub(crate) fn check_current(&self) -> Result<(), DomainError> {
        use std::os::unix::fs::MetadataExt;
        let current = crate::infra::safe_file::open_regular_beneath(&self.data_dir,&self.relative)
            .and_then(|f| f.metadata()).map_err(|e| DomainError::new("MODEL_INCOMPATIBLE",e.to_string(),true))?;
        if (current.dev(),current.ino(),current.len(),current.ctime(),current.ctime_nsec()) !=
           (self.identity.dev(),self.identity.ino(),self.identity.len(),self.identity.ctime(),self.identity.ctime_nsec()) {
            return Err(DomainError::new("MODEL_INCOMPATIBLE","Model file changed after verification",true));
        }
        Ok(())
    }
}

/// Verify GGUF magic header (`GGUF` + little-endian version 2 or 3) before loading (Spec F §8.6).
pub fn verify_gguf_header(path: &Path) -> Result<(), DomainError> {
    let mut f = File::open(path)
        .map_err(|e| DomainError::new("MODEL_INCOMPATIBLE", e.to_string(), false))?;
    verify_gguf_reader(&mut f)
}

fn verify_gguf_reader(f: &mut File) -> Result<(), DomainError> {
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
    verify_file_sha256_cancellable(path, expected_hex, expected_bytes, None)
}

pub fn verify_file_sha256_cancellable(
    path: &Path,
    expected_hex: &str,
    expected_bytes: u64,
    cancel_flag: Option<&AtomicBool>,
) -> Result<(), DomainError> {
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
    verify_sha_reader(&mut f, expected_hex, cancel_flag)
}

fn verify_sha_reader(f: &mut File, expected_hex: &str, cancel_flag: Option<&AtomicBool>) -> Result<(), DomainError> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        if cancel_flag.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(DomainError::new("CANCELLED", "model download cancelled", false));
        }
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

pub fn read_checkpoint_durable_bytes(downloads_dir: &Path, entry: &ModelManifestEntry) -> u64 {
    let ckpt_path = downloads_dir.join(format!("{}.ckpt.json", entry.filename));
    fs::read_to_string(&ckpt_path)
        .ok()
        .and_then(|s| serde_json::from_str::<DownloadCheckpoint>(&s).ok())
        .filter(|c| c.revision == entry.revision && c.expected_sha256 == entry.sha256)
        .map(|c| c.durable_bytes)
        .unwrap_or(0)
}

pub fn check_volume_space(target_dir: &Path, remaining_bytes: u64, expected_bytes: u64) -> Result<u64, DomainError> {
    #[cfg(test)] wave6_disk_tests::checkpoint(target_dir);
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

    tokio::fs::create_dir_all(downloads_dir).await
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;
    let install_dir = models_dir.join(entry.id);
    tokio::fs::create_dir_all(&install_dir).await
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), false))?;

    let part_path = downloads_dir.join(format!("{}.part", entry.filename));
    let ckpt_path = downloads_dir.join(format!("{}.ckpt.json", entry.filename));
    let final_path = install_dir.join(entry.filename);

    // Load and reconcile durable checkpoint
    let mut ckpt: Option<DownloadCheckpoint> = tokio::fs::read_to_string(&ckpt_path).await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let mut offset: u64 = 0;

    let part_meta = tokio::fs::metadata(&part_path).await.ok();
    if let Some(ref c) = ckpt {
        if c.revision == entry.revision && c.expected_sha256 == entry.sha256 && part_meta.as_ref().is_some_and(|m|m.is_file()) {
            let actual_len = part_meta.as_ref().map(|m|m.len()).unwrap_or(0);
            if actual_len >= c.durable_bytes {
                // Truncate any unflushed tail beyond durable_bytes (Spec F §8.6)
                if actual_len > c.durable_bytes {
                    let f = tokio::fs::OpenOptions::new()
                        .write(true)
                        .open(&part_path).await
                        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
                    f.set_len(c.durable_bytes).await
                        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
                }
                offset = c.durable_bytes;
            } else {
                // Local file shorter than checkpoint -> remove corrupt checkpoint so next attempt starts cleanly (H-19)
                let _ = tokio::fs::remove_file(&part_path).await;
                let _ = tokio::fs::remove_file(&ckpt_path).await;
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    "Tệp tải dở không khớp điểm lưu và đã được đặt lại, vui lòng bấm tải lại từ đầu.",
                    true,
                ));
            }
        } else {
            ckpt = None;
        }
    }

    let remaining = entry.expected_bytes.saturating_sub(offset);
    let space_dir = downloads_dir.to_path_buf();
    let expected_bytes = entry.expected_bytes;
    tokio::task::spawn_blocking(move || check_volume_space(&space_dir,remaining,expected_bytes)).await
        .map_err(|_|DomainError::new("MODEL_DOWNLOAD_FAILED","Disk space check could not complete.",true))??;

    let url = override_url
        .map(|s| s.to_string())
        .unwrap_or_else(|| entry.download_url());

    // Enforce HTTPS allowlist (except localhost in unit test builds)
    let parsed_url = reqwest::Url::parse(&url)
        .map_err(|_| DomainError::new("MODEL_DOWNLOAD_FAILED", "invalid download URL", false))?;
    if !is_allowed_download_url(&parsed_url) {
        return Err(DomainError::new(
            "MODEL_DOWNLOAD_FAILED",
            "URL tải model không nằm trong danh sách HTTPS được phép.",
            false,
        ));
    }

    if cancel_flag.load(Ordering::Relaxed) {
        let _ = tokio::fs::remove_file(&part_path).await;
        let _ = tokio::fs::remove_file(&ckpt_path).await;
        return Err(DomainError::new("CANCELLED", "model download cancelled", false));
    }

    if offset < entry.expected_bytes {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 5 {
                    return attempt.error("too many redirects");
                }
                if !is_allowed_download_url(attempt.url()) {
                    return attempt.error("redirect to non-allowlisted or non-HTTPS URL blocked");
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

        let resp = tokio::time::timeout(Duration::from_secs(30), req.send())
            .await
            .map_err(|_| DomainError::new("MODEL_DOWNLOAD_FAILED", "Hết thời gian chờ kết nối máy chủ model.", true))?
            .map_err(|e| DomainError::new("MODEL_DOWNLOAD_FAILED", e.to_string(), true))?;

        let status = resp.status();
        let response_etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        if offset > 0 {
            if status != StatusCode::PARTIAL_CONTENT {
                // 200 full-body or 416 -> clear incompatible checkpoint so retry restarts cleanly (H-19)
                let _ = tokio::fs::remove_file(&part_path).await;
                let _ = tokio::fs::remove_file(&ckpt_path).await;
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    format!("Máy chủ không hỗ trợ tiếp tục tải (HTTP {status}). Tiến độ cũ đã được đặt lại, vui lòng bấm tải lại."),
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
                let _ = tokio::fs::remove_file(&part_path).await;
                let _ = tokio::fs::remove_file(&ckpt_path).await;
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    "Content-Range trả về không khớp tệp tải dở. Tiến độ cũ đã được đặt lại, vui lòng bấm tải lại.",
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

        let etag = resume_etag(response_etag, ckpt.as_ref().and_then(|c| c.etag.as_deref()), offset > 0 && status == StatusCode::PARTIAL_CONTENT);

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(offset > 0)
            .write(true)
            .truncate(offset == 0)
            .open(&part_path)
            .await
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;

        let mut stream = resp.bytes_stream();
        let mut since_sync: u64 = 0;
        let mut idle_elapsed = Duration::ZERO;
        let mut last_progress_emit = Instant::now() - Duration::from_secs(1);
        const POLL_STEP: Duration = Duration::from_secs(2);
        const MAX_IDLE: Duration = Duration::from_secs(30);
        const PROGRESS_THROTTLE: Duration = Duration::from_millis(150);

        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                let _ = tokio::fs::remove_file(&ckpt_path).await;
                return Err(DomainError::new("CANCELLED", "model download cancelled", false));
            }
            if pause_flag.load(Ordering::Relaxed) {
                let _ = file.sync_all().await;
                save_checkpoint_async(&ckpt_path, entry, offset, etag.clone()).await;
                return Err(DomainError::new("PAUSED", "model download paused", true));
            }

            let next_item = match tokio::time::timeout(POLL_STEP, stream.next()).await {
                Ok(item) => {
                    idle_elapsed = Duration::ZERO;
                    item
                }
                Err(_) => {
                    idle_elapsed += POLL_STEP;
                    if idle_elapsed >= MAX_IDLE {
                        let _ = file.sync_all().await;
                        save_checkpoint_async(&ckpt_path, entry, offset, etag.clone()).await;
                        return Err(DomainError::new(
                            "MODEL_DOWNLOAD_FAILED",
                            "Kết nối tải model bị gián đoạn quá lâu; tiến độ đã được lưu để tiếp tục.",
                            true,
                        ));
                    }
                    continue;
                }
            };
            let Some(chunk_res) = next_item else {
                break;
            };

            let chunk = chunk_res
                .map_err(|e| DomainError::new("MODEL_DOWNLOAD_FAILED", e.to_string(), true))?;
            if offset.saturating_add(chunk.len() as u64) > entry.expected_bytes {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                let _ = tokio::fs::remove_file(&ckpt_path).await;
                return Err(DomainError::new(
                    "MODEL_DOWNLOAD_FAILED",
                    "Dung lượng dữ liệu tải về vượt quá kích thước tệp đã ghim.",
                    true,
                ));
            }
            file.write_all(&chunk)
                .await
                .map_err(|e| DomainError::new("STORAGE_INSUFFICIENT", e.to_string(), true))?;
            offset += chunk.len() as u64;
            since_sync += chunk.len() as u64;

            if since_sync >= 4 * 1024 * 1024 {
                let _ = file.sync_all().await;
                save_checkpoint_async(&ckpt_path, entry, offset, etag.clone()).await;
                since_sync = 0;
            }
            if last_progress_emit.elapsed() >= PROGRESS_THROTTLE || offset >= entry.expected_bytes {
                last_progress_emit = Instant::now();
                on_progress(DownloadProgress {
                    model_id: entry.id.to_string(),
                    downloaded_bytes: offset,
                    expected_bytes: entry.expected_bytes,
                    phase: "downloading".into(),
                });
            }
        }
        file.sync_all()
            .await
            .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        save_checkpoint_async(&ckpt_path, entry, offset, etag).await;
        // Premature EOF must preserve resumable checkpoint instead of quarantining valid partial data (H-20)
        if offset < entry.expected_bytes {
            return Err(DomainError::new(
                "MODEL_DOWNLOAD_FAILED",
                "Kết nối bị ngắt trước khi tải xong; tiến độ đã được lưu để tiếp tục.",
                true,
            ));
        }
    }

    if cancel_flag.load(Ordering::Relaxed) {
        let _ = tokio::fs::remove_file(&part_path).await;
        let _ = tokio::fs::remove_file(&ckpt_path).await;
        return Err(DomainError::new("CANCELLED", "model download cancelled", false));
    }

    // Full SHA-256 + GGUF header verification (Spec F §8.4), cooperatively cancellable
    on_progress(DownloadProgress {
        model_id: entry.id.to_string(),
        downloaded_bytes: entry.expected_bytes,
        expected_bytes: entry.expected_bytes,
        phase: "verifying".into(),
    });

    let verify_part = part_path.clone();
    let expected_sha = entry.sha256.to_string();
    let expected_bytes = entry.expected_bytes;
    let verify_cancel = cancel_flag.clone();
    let verify_res = tokio::task::spawn_blocking(move || {
        verify_file_sha256_cancellable(&verify_part, &expected_sha, expected_bytes, Some(&verify_cancel))
            .and_then(|_| verify_gguf_header(&verify_part))
    })
    .await
    .map_err(|e| DomainError::new("MODEL_DOWNLOAD_FAILED", e.to_string(), true))?;

    if let Err(err) = verify_res {
        if err.code == "CANCELLED" {
            let _ = tokio::fs::remove_file(&part_path).await;
            let _ = tokio::fs::remove_file(&ckpt_path).await;
            return Err(err);
        }
        // Quarantine invalid file inside downloads/quarantine instead of silently loading or losing trace
        let q_dir = downloads_dir.join("quarantine");
        let _ = tokio::fs::create_dir_all(&q_dir).await;
        let _ = tokio::fs::rename(&part_path, q_dir.join(format!("{}.quarantined", entry.filename))).await;
        let _ = tokio::fs::remove_file(&ckpt_path).await;
        return Err(err);
    }

    if cancel_flag.load(Ordering::Relaxed) {
        let _ = tokio::fs::remove_file(&part_path).await;
        let _ = tokio::fs::remove_file(&ckpt_path).await;
        return Err(DomainError::new("CANCELLED", "model download cancelled", false));
    }

    on_progress(DownloadProgress {
        model_id: entry.id.to_string(),
        downloaded_bytes: entry.expected_bytes,
        expected_bytes: entry.expected_bytes,
        phase: "installing".into(),
    });

    tokio::fs::rename(&part_path, &final_path)
        .await
        .map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
    let _ = tokio::fs::remove_file(&ckpt_path).await;
    Ok(final_path)
}

async fn save_checkpoint_async(path: &Path, entry: &ModelManifestEntry, durable_bytes: u64, etag: Option<String>) {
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
        if tokio::fs::write(&tmp, &bytes).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, path).await;
        }
    }
}

fn resume_etag(response: Option<String>, previous: Option<&str>, valid_resume: bool) -> Option<String> {
    response.or_else(|| valid_resume.then(|| previous.map(str::to_owned)).flatten())
}

#[cfg(test)]
mod checkpoint_etag_tests {
    use super::*;
    #[tokio::test]
    async fn valid_partial_without_etag_preserves_it_in_the_durable_checkpoint() {
        let d=tempfile::tempdir().unwrap();
        let entry=&crate::infra::ai::manifest::MODEL_CATALOG[0];
        let path=d.path().join("checkpoint.json");
        save_checkpoint_async(&path,entry,128,resume_etag(None,Some("stable-etag"),true)).await;
        let saved:DownloadCheckpoint=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.etag.as_deref(),Some("stable-etag"));assert_eq!(saved.durable_bytes,128);
        assert_eq!(resume_etag(None,Some("stale"),false),None);
        assert_eq!(resume_etag(Some("new".into()),Some("old"),true).as_deref(),Some("new"));
    }
}

#[cfg(test)]
mod wave6_disk_tests {
    use super::*;
    struct DiskHook { path:PathBuf, entered:std::sync::mpsc::Sender<()>, wake:tokio::sync::oneshot::Sender<()>, release:std::sync::mpsc::Receiver<()> }
    static HOOK:std::sync::Mutex<Option<DiskHook>>=std::sync::Mutex::new(None);
    pub(super) fn checkpoint(path:&Path) {
        let hook={let mut guard=HOOK.lock().unwrap();if guard.as_ref().is_some_and(|h|h.path==path){guard.take()}else{None}};
        if let Some(hook)=hook {hook.entered.send(()).unwrap();let _=hook.wake.send(());hook.release.recv().unwrap();}
    }
    #[tokio::test(flavor="current_thread")]
    async fn wave6_disk_preparation_does_not_block_the_async_worker() {
        let d=tempfile::tempdir().unwrap();let models=d.path().join("models");let downloads=d.path().join("downloads");
        let (entered_tx,entered_rx)=std::sync::mpsc::channel();let (wake_tx,wake_rx)=tokio::sync::oneshot::channel();let (release_tx,release_rx)=std::sync::mpsc::channel();let (beat_tx,beat_rx)=std::sync::mpsc::channel();
        *HOOK.lock().unwrap()=Some(DiskHook{path:downloads.clone(),entered:entered_tx,wake:wake_tx,release:release_rx});
        let watchdog=std::thread::spawn(move||{entered_rx.recv().unwrap();let responsive=beat_rx.recv_timeout(std::time::Duration::from_millis(500)).is_ok();release_tx.send(()).unwrap();responsive});
        let mut entry=crate::infra::ai::manifest::MODEL_CATALOG[0].clone();entry.expected_bytes=16;
        let download=download_and_verify_model(&models,&downloads,&entry,None,Arc::new(AtomicBool::new(false)),Arc::new(AtomicBool::new(true)),|_|{});
        let heartbeat=async move{wake_rx.await.unwrap();let _=beat_tx.send(());};
        let(result,_)=tokio::join!(download,heartbeat);assert_eq!(result.unwrap_err().code,"CANCELLED");assert!(watchdog.join().unwrap(),"disk preparation blocked the current-thread Tokio worker");
    }
}

#[cfg(test)]
mod wave6_resume_tests {
 use super::*;
 fn fixture_entry()->(ModelManifestEntry,Vec<u8>) {
  let bytes=b"GGUF\x03\0\0\0fixture!".to_vec();let mut e=crate::infra::ai::manifest::MODEL_CATALOG[0].clone();e.expected_bytes=bytes.len() as u64;e.sha256=Box::leak(hex::encode(Sha256::digest(&bytes)).into_boxed_str());(e,bytes)
 }
 #[test]
 fn wave6_a_verified_file_is_reused_and_a_changed_file_is_rejected() {
  let d=tempfile::tempdir().unwrap();let(entry,bytes)=fixture_entry();
  let target=d.path().join("models").join(entry.id).join(entry.filename);
  std::fs::create_dir_all(target.parent().unwrap()).unwrap();
  std::fs::write(&target,&bytes).unwrap();
  // Retry reuses the verified file, so start_model_download issues no new transfer.
  assert_eq!(verify_installed_model(d.path(),&entry).unwrap(),target);
  let mut tampered=bytes.clone();tampered[8]^=0xFF;
  std::fs::write(&target,tampered).unwrap();
  assert_eq!(verify_installed_model(d.path(),&entry).unwrap_err().code,"MODEL_HASH_MISMATCH");
 }

 #[tokio::test]
 async fn wave6_resume_preparation_preserves_tail_cleanup_cancel_and_hash_checks() {
  for case in 0..4 {
   let d=tempfile::tempdir().unwrap();let models=d.path().join("models");let downloads=d.path().join("downloads");std::fs::create_dir_all(&downloads).unwrap();let(mut entry,bytes)=fixture_entry();
   if case==1 {entry.sha256="0000000000000000000000000000000000000000000000000000000000000000";}
   let part=downloads.join(format!("{}.part",entry.filename));let checkpoint=downloads.join(format!("{}.ckpt.json",entry.filename));let mut stored=bytes.clone();if case==0 {stored.extend_from_slice(b"unflushed");}if case==2{stored.truncate(8);}std::fs::write(&part,stored).unwrap();save_checkpoint_async(&checkpoint,&entry,entry.expected_bytes,Some("fixture-etag".into())).await;
   let result=download_and_verify_model(&models,&downloads,&entry,None,Arc::new(AtomicBool::new(false)),Arc::new(AtomicBool::new(case==3)),|_|{}).await;
   match case {0=>assert_eq!(std::fs::read(result.unwrap()).unwrap(),bytes),1=>assert_eq!(result.unwrap_err().code,"MODEL_HASH_MISMATCH"),2=>{assert_eq!(result.unwrap_err().code,"MODEL_DOWNLOAD_FAILED");assert!(!part.exists()&&!checkpoint.exists());},_=>{assert_eq!(result.unwrap_err().code,"CANCELLED");assert!(!part.exists()&&!checkpoint.exists());}}
  }
 }
 #[tokio::test]
 #[ignore="requires localhost HTTP fixture; run explicitly in QA"]
 async fn wave6_local_download_pause_resume_uses_durable_range_and_etag() {
  use std::io::{Read,Write};
  let d=tempfile::tempdir().unwrap();let models=d.path().join("models");let downloads=d.path().join("downloads");std::fs::create_dir_all(&downloads).unwrap();let(entry,bytes)=fixture_entry();
  let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();let address=listener.local_addr().unwrap();let body=bytes[8..].to_vec();let server=std::thread::spawn(move||{for _ in 0..2 {let(mut socket,_)=listener.accept().unwrap();socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();let mut request=Vec::new();let mut byte=[0];while !request.ends_with(b"\r\n\r\n"){socket.read_exact(&mut byte).unwrap();request.push(byte[0]);}let request=String::from_utf8(request).unwrap().to_ascii_lowercase();assert!(request.contains("range: bytes=8-"));assert!(request.contains("if-range: fixture-etag"));write!(socket,"HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 8-{}/{}\r\nETag: fixture-etag\r\nConnection: close\r\n\r\n",body.len(),8+body.len()-1,8+body.len()).unwrap();socket.write_all(&body).unwrap();}});
  let part=downloads.join(format!("{}.part",entry.filename));let checkpoint=downloads.join(format!("{}.ckpt.json",entry.filename));std::fs::write(&part,[&bytes[..8],b"unflushed"].concat()).unwrap();save_checkpoint_async(&checkpoint,&entry,8,Some("fixture-etag".into())).await;let url=format!("http://{address}/fixture.gguf");
  let error=download_and_verify_model(&models,&downloads,&entry,Some(&url),Arc::new(AtomicBool::new(true)),Arc::new(AtomicBool::new(false)),|_|{}).await.unwrap_err();assert_eq!(error.code,"PAUSED");assert_eq!(std::fs::metadata(&part).unwrap().len(),8);assert_eq!(read_checkpoint_durable_bytes(&downloads,&entry),8);
  let result=download_and_verify_model(&models,&downloads,&entry,Some(&url),Arc::new(AtomicBool::new(false)),Arc::new(AtomicBool::new(false)),|_|{}).await.unwrap();assert_eq!(std::fs::read(result).unwrap(),bytes);server.join().unwrap();
 }
}

/// Resolve a worker result under the IPC download cleanup lock. Installation
/// has already committed on success, so a late cancel can only discard a partial.
pub(crate) fn settle_download(result:Result<PathBuf,DomainError>,cancelled:bool,downloads:&Path,entry:&ModelManifestEntry)
    -> Result<PathBuf,DomainError> {
    if result.is_err() && cancelled {
        for ext in ["part","ckpt.json"] {
            let path=downloads.join(format!("{}.{}",entry.filename,ext));
            match fs::remove_file(path) {
                Ok(()) => (),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(DomainError::new("STORAGE_UNAVAILABLE",e.to_string(),true)),
            }
        }
        return Err(DomainError::new("CANCELLED","model download cancelled",false));
    }
    result
}
