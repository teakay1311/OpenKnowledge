use crate::app_services::bootstrap::AppBootstrap;
use crate::app_services::import_service::{
    ImportService, StagedFileHandle, StartImportPayload, StartImportResult, TaskJobView,
};
use crate::app_services::learning_service::{DashboardSnapshot, LearningService, SeenSlideRevision, SessionSnapshot};
use crate::app_services::library_service::{
    EntityNodeProjection, FolderProjection, ImpactProjection, LibraryService, SearchHitProjection,
    SourcePageRender, TopicProjection,
};
use crate::app_services::settings_service::{
    CacheClearResult, DeleteAllImpact, ModelRowSnapshot, SettingsService, StorageSnapshot,
};
use crate::domain::types::{DomainError, EventEnvelope, Id, IpcResult, TemplatePayload};
use crate::infra::ai::downloader::{download_and_verify_model, read_checkpoint_durable_bytes};
use crate::infra::ai::manifest::find_model_manifest;
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime, ModelTestResult};
use crate::infra::backup::{BackupCreatedReceipt, RestorePreflightReport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

pub const DOMAIN_EVENT_CHANNEL: &str = "knowledge://domain-event";

#[derive(Clone)]
pub struct AppServices {
    pub boot: Arc<AppBootstrap>,
    pub import: Arc<ImportService>,
    pub library: Arc<LibraryService>,
    pub learning: Arc<LearningService>,
    pub settings: Arc<SettingsService>,
    pub ai_runtime: Arc<LocalAiRuntime>,
    pub dl_pause: Arc<AtomicBool>,
    pub dl_cancel: Arc<AtomicBool>,
    pub dl_busy: Arc<AtomicBool>,
    pub dl_cleanup_lock: Arc<Mutex<()>>,
}

impl AppServices {
    pub fn new(boot: Arc<AppBootstrap>) -> Self {
        let ai_runtime = Arc::new(LocalAiRuntime::new());
        let import = Arc::new(ImportService::new_with_ai(boot.clone(), Some(ai_runtime.clone())));
        let library = Arc::new(LibraryService::new(boot.clone()));
        let learning = Arc::new(LearningService::new(boot.clone()));
        let settings = Arc::new(SettingsService::new(boot.clone(), ai_runtime.clone()));
        let dl_busy = boot.dl_busy.clone();
        Self {
            boot,
            import,
            library,
            learning,
            settings,
            ai_runtime,
            dl_pause: Arc::new(AtomicBool::new(false)),
            dl_cancel: Arc::new(AtomicBool::new(false)),
            dl_busy,
            dl_cleanup_lock: Arc::new(Mutex::new(())),
        }
    }
}

fn emit_all(app: &AppHandle, events: Vec<EventEnvelope<Value>>) {
    for ev in events {
        let _ = app.emit(DOMAIN_EVENT_CHANNEL, ev);
    }
}

fn emit_settings_sync(app: &AppHandle, generation: &str, values: Value) {
    let _ = app.emit(
        "knowledge://settings-sync",
        json!({ "values": values, "generation": generation }),
    );
}

async fn run_blocking<T: Send + 'static>(
    request_id: String,
    work: impl FnOnce() -> IpcResult<T> + Send + 'static,
) -> Result<IpcResult<T>, String> {
    Ok(match tokio::task::spawn_blocking(work).await {
        Ok(res) => res,
        Err(e) => IpcResult::err(
            request_id,
            String::new(),
            DomainError::new("INTERNAL_ERROR", format!("blocking task failed: {e}"), true),
        ),
    })
}

fn spawn_import_worker(
    app: AppHandle,
    svc: &AppServices,
    job_ids: Vec<String>,
) {
    if job_ids.is_empty() {
        return;
    }
    let imp = svc.import.clone();
    let settings = svc.settings.clone();
    std::thread::spawn(move || {
        for jid in job_ids {
            match imp.process_job(&jid) {
                Ok((view, job_evs)) => {
                    emit_all(&app, job_evs);
                    let is_done = matches!(
                        view.state.as_str(),
                        "completed" | "partial" | "failed"
                    );
                    if is_done && settings.should_send_task_notification() {
                        if let Ok(tauri_plugin_notification::PermissionState::Granted) =
                            app.notification().permission_state()
                        {
                            let locale = settings.get_settings_snapshot(None).ok().and_then(|values| values.get("appearance.locale").and_then(Value::as_str).map(str::to_owned)).unwrap_or_else(||"vi".into());
                            let (title,body) = task_notification_text(&locale,view.state == "failed",&view.filename);
                            let _ = app
                                .notification()
                                .builder()
                                .title(title)
                                .body(&body)
                                .show();
                        }
                    }
                }
                Err(err) => {
                    eprintln!("[import-worker] job {jid} failed: {}: {}", err.code, err.message_key);
                }
            }
        }
    });
}

fn stale_generation() -> DomainError {
    DomainError::new("STALE_GENERATION", "database generation changed during request", true)
}

fn bind_generation<T>(
    svc: &AppServices, req_id: &str, expected: Option<&str>,
) -> Result<Id, IpcResult<T>> {
    match svc.boot.db.current_meta() {
        Ok(m) if expected.is_none_or(|id| id.is_empty() || id == m.generation_id) => Ok(m.generation_id),
        Ok(m) => Err(IpcResult::err(req_id.into(), m.generation_id, stale_generation())),
        Err(error) => Err(IpcResult::err(req_id.into(), String::new(), error)),
    }
}

fn ok_res<T>(svc: &AppServices, req_id: String, started_in: &str, data: T) -> IpcResult<T> {
    match svc.boot.db.current_meta() {
        Ok(m) if m.generation_id == started_in => {
            IpcResult::ok(req_id, m.generation_id, m.data_revision, m.event_sequence, data)
        }
        Ok(m) => IpcResult::err(req_id, m.generation_id, stale_generation()),
        Err(e) => IpcResult::err(req_id, String::new(), e),
    }
}

fn transition_res<T>(request_id: String, previous: Id, meta: crate::infra::db::DbMeta, data: T) -> IpcResult<T> {
    IpcResult::Ok {
        request_id, database_generation_id: meta.generation_id, data_revision: meta.data_revision,
        sequence: meta.event_sequence, previous_generation: Some(previous), data,
    }
}

fn err_res<T>(svc: &AppServices, req_id: String, err: DomainError) -> IpcResult<T> {
    let gen = svc
        .boot
        .db
        .current_meta()
        .map(|m| m.generation_id)
        .unwrap_or_default();
    IpcResult::err(req_id, gen, err)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapInfo {
    pub database_generation_id: Id,
    pub schema_version: i64,
    pub data_revision: i64,
    pub sequence: i64,
    pub lifecycle: String,
    pub data_dir: String,
}

#[tauri::command]
pub fn bootstrap_app(svc: State<'_, AppServices>) -> IpcResult<BootstrapInfo> {
    let req_id = Uuid::new_v4().to_string();
    match svc.boot.db.current_meta() {
        Ok(m) => IpcResult::ok(
            req_id,
            m.generation_id.clone(),
            m.data_revision,
            m.event_sequence,
            BootstrapInfo {
                database_generation_id: m.generation_id,
                schema_version: m.schema_version,
                data_revision: m.data_revision,
                sequence: m.event_sequence,
                lifecycle: format!("{:?}", svc.boot.state()).to_lowercase(),
                data_dir: svc.boot.data_dir.to_string_lossy().to_string(),
            },
        ),
        Err(e) => IpcResult::err(req_id, String::new(), e),
    }
}

// =========================================================================
// Dashboard & Search
// =========================================================================

#[tauri::command]
pub async fn get_dashboard_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<DashboardSnapshot>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.learning.get_dashboard_snapshot(generation.as_deref()) {
            Ok(snap) => ok_res(&svc, request_id, &started_in, snap),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn get_search_results(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    query: String,
    limit: Option<usize>,
) -> Result<IpcResult<Vec<SearchHitProjection>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.library.search(generation.as_deref(), &query, limit.unwrap_or(20)) {
            Ok(hits) => ok_res(&svc, request_id, &started_in, hits),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn record_topic_access(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    context: String,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.record_topic_access(&request_id, generation.as_deref(), &topic_id, &context) {
        Ok((done, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, done)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

// =========================================================================
// Smart Import & Tasks
// =========================================================================

#[tauri::command]
pub async fn register_import_paths(
    svc: State<'_, AppServices>,
    request_id: String,
    paths: Vec<String>,
) -> Result<IpcResult<Vec<StagedFileHandle>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let pbufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let handles = svc.import.register_native_paths(&pbufs);
        ok_res(&svc, request_id, &started_in, handles)
    })
    .await
}

#[tauri::command]
pub fn release_import_handles(
    svc: State<'_, AppServices>,
    request_id: String,
    handle_ids: Vec<Id>,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    svc.import.release_handles(&handle_ids);
    ok_res(&svc, request_id, &started_in, true)
}

#[tauri::command]
pub async fn start_import(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    payload: StartImportPayload,
) -> Result<IpcResult<StartImportResult>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.import.start_import(&request_id, generation.as_deref(), &payload) {
            Ok((res, evs)) => {
                let should_spawn = !evs.is_empty();
                emit_all(&app, evs);
                if should_spawn {
                    spawn_import_worker(app, &svc, res.job_ids.clone());
                }
                ok_res(&svc, request_id, &started_in, res)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn get_task_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<Vec<TaskJobView>> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.import.get_task_snapshot(generation.as_deref()) {
        Ok(jobs) => ok_res(&svc, request_id, &started_in, jobs),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn resolve_duplicate(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    job_id: String,
    decision: String,
    apply_remaining: bool,
) -> IpcResult<TaskJobView> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.import.resolve_duplicate_prepare(
        &request_id,
        generation.as_deref(),
        &job_id,
        &decision,
        apply_remaining,
    ) {
        Ok((view, evs, jobs_to_run)) => {
            emit_all(&app, evs);
            spawn_import_worker(app, &svc, jobs_to_run);
            ok_res(&svc, request_id, &started_in, view)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn submit_pdf_password(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    job_id: String,
    password: Option<String>,
    skip: bool,
) -> IpcResult<TaskJobView> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    match svc
        .import
        .submit_pdf_password_prepare(&job_id, password.as_deref(), skip)
    {
        Ok((view, evs, should_run)) => {
            emit_all(&app, evs);
            if should_run {
                spawn_import_worker(app, &svc, vec![job_id]);
            }
            ok_res(&svc, request_id, &started_in, view)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn retry_import_job(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    job_id: String,
    expected_job_version: i64,
) -> IpcResult<TaskJobView> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .import
        .retry_import_job_prepare(&request_id, generation.as_deref(), &job_id, expected_job_version)
    {
        Ok((view, evs, should_run)) => {
            emit_all(&app, evs);
            if should_run {
                spawn_import_worker(app, &svc, vec![job_id]);
            }
            ok_res(&svc, request_id, &started_in, view)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn cancel_job(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    job_id: String,
) -> IpcResult<TaskJobView> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    match svc.import.cancel_job(&job_id) {
        Ok((view, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, view)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn hide_task_receipt(
    svc: State<'_, AppServices>,
    request_id: String,
    job_id: String,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    match svc.import.hide_terminal_receipt(&job_id) {
        Ok(()) => ok_res(&svc, request_id, &started_in, true),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn reprocess_document(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    source_version_id: Option<String>,
    password: Option<String>,
) -> Result<IpcResult<Vec<Id>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .import
            .reprocess_document_with_password(&request_id, generation.as_deref(), &topic_id, source_version_id.as_deref(), password.as_deref())
        {
            Ok((pids, evs)) => {
                emit_all(&app, evs);
                ok_res(&svc, request_id, &started_in, pids)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

// =========================================================================
// Library, Editor, Review Issues & Source Viewer
// =========================================================================

#[tauri::command]
pub fn list_folders(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<Vec<FolderProjection>> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.list_folders(generation.as_deref()) {
        Ok(list) => ok_res(&svc, request_id, &started_in, list),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn create_folder(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    name: String,
) -> IpcResult<FolderProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.create_folder(&request_id, generation.as_deref(), &name) {
        Ok((f, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, f)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn rename_folder(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: String,
    name: String,
    expected_metadata_rev: Option<i64>,
) -> IpcResult<FolderProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.rename_folder(&request_id, generation.as_deref(), &folder_id, &name, expected_metadata_rev) {
        Ok((f, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, f)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn delete_folder(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: String,
) -> IpcResult<Vec<Id>> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.delete_folder(&request_id, generation.as_deref(), &folder_id) {
        Ok((moved, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, moved)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn get_library_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: Option<String>,
    query: Option<String>,
) -> Result<IpcResult<Vec<TopicProjection>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .library
            .get_library_snapshot(generation.as_deref(), folder_id.as_deref(), query.as_deref())
        {
            Ok(list) => ok_res(&svc, request_id, &started_in, list),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn get_topic_detail(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    for_editor: Option<bool>,
) -> Result<IpcResult<TopicProjection>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.library.get_topic_detail_with_mode(
            generation.as_deref(),
            &topic_id,
            for_editor.unwrap_or(false),
        ) {
            Ok(p) => ok_res(&svc, request_id, &started_in, p),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn create_topic(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    title: String,
    description: String,
    folder_id: Option<String>,
) -> IpcResult<TopicProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .create_topic(&request_id, generation.as_deref(), &title, &description, folder_id.as_deref())
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn update_topic_metadata(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    title: String,
    description: String,
    expected_metadata_rev: Option<i64>,
) -> IpcResult<TopicProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .update_topic_metadata(&request_id, generation.as_deref(), &topic_id, &title, &description, expected_metadata_rev)
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn move_topics(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
    destination_folder_id: String,
) -> IpcResult<Vec<Id>> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .move_topics(&request_id, generation.as_deref(), &topic_ids, &destination_folder_id)
    {
        Ok((moved, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, moved)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn duplicate_topic(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    new_title: Option<String>,
    target_folder_id: Option<String>,
) -> Result<IpcResult<TopicProjection>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.library.duplicate_topic(
            &request_id,
            generation.as_deref(),
            &topic_id,
            new_title.as_deref(),
            target_folder_id.as_deref(),
        ) {
            Ok((p, evs)) => {
                emit_all(&app, evs);
                ok_res(&svc, request_id, &started_in, p)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn get_delete_topics_impact(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
) -> IpcResult<ImpactProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.get_delete_topics_impact(generation.as_deref(), &topic_ids) {
        Ok(imp) => ok_res(&svc, request_id, &started_in, imp),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn delete_topics(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
    impact_token: Option<String>,
) -> Result<IpcResult<Vec<Id>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .library
            .delete_topics(&request_id, generation.as_deref(), &topic_ids, impact_token.as_deref())
        {
            Ok((removed, evs)) => {
                emit_all(&app, evs);
                ok_res(&svc, request_id, &started_in, removed)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn load_content_draft(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
) -> IpcResult<Option<TemplatePayload>> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .load_content_draft(generation.as_deref(), &entity_id)
    {
        Ok(payload) => ok_res(&svc, request_id, &started_in, payload),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn save_content_draft(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
    payload: TemplatePayload,
) -> IpcResult<Id> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .save_content_draft(&request_id, generation.as_deref(), &entity_id, &payload)
    {
        Ok((did, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, did)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn publish_content_revision(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
    title: String,
    payload: TemplatePayload,
) -> IpcResult<EntityNodeProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .publish_content_revision(&request_id, generation.as_deref(), &entity_id, &title, &payload)
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn detach_source(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    source_version_id: String,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .detach_source(&request_id, generation.as_deref(), &topic_id, &source_version_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn resolve_review_issue(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    issue_id: String,
    action: String,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .resolve_or_dismiss_issue(&request_id, generation.as_deref(), &issue_id, &action)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn render_source_page(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    source_version_id: String,
    page: u32,
    scale_percent: f64,
    password: Option<String>,
) -> Result<IpcResult<SourcePageRender>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .library
            .render_source_page(generation.as_deref(), &source_version_id, page, scale_percent, password.as_deref())
        {
            Ok(r) => ok_res(&svc, request_id, &started_in, r),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn export_knowledge(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
    dest_path: String,
) -> Result<IpcResult<usize>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .library
            .export_knowledge_json(generation.as_deref(), &topic_ids, &PathBuf::from(dest_path))
        {
            Ok(cnt) => ok_res(&svc, request_id, &started_in, cnt),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn create_practice_entity(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    parent_id: Option<String>,
    title: String,
    payload: TemplatePayload,
) -> IpcResult<EntityNodeProjection> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.create_practice_entity(
        &request_id,
        generation.as_deref(),
        &topic_id,
        parent_id.as_deref(),
        &title,
        &payload,
    ) {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn open_source_external(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    source_version_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .library
            .prepare_external_source_file(generation.as_deref(), &source_version_id)
        {
            Ok(path) => match app.opener().open_path(path, None::<&str>) {
                Ok(()) => ok_res(&svc, request_id, &started_in, true),
                Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
            },
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn export_source_original(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    source_version_id: String,
    dest_path: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.library.export_original_source(
            generation.as_deref(),
            &source_version_id,
            &PathBuf::from(dest_path),
        ) {
            Ok(ok) => ok_res(&svc, request_id, &started_in, ok),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

// =========================================================================
// Learning & Sessions
// =========================================================================

#[tauri::command]
pub fn complete_lesson(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    lesson_id: String,
    expected_lesson_revision_id: Id,
    seen_slide_revisions: Vec<SeenSlideRevision>,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .learning
        .complete_lesson_checked(
            &request_id,
            generation.as_deref(),
            &lesson_id,
            &expected_lesson_revision_id,
            &seen_slide_revisions,
        )
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn complete_chapter_summary(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    chapter_id: String,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .learning
        .complete_chapter_summary(&request_id, generation.as_deref(), &chapter_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn start_or_resume_session(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    scope_kind: String,
    topic_id: Option<String>,
    chapter_id: Option<String>,
    mode: String,
    submode: String,
    game_type: Option<String>,
    max_count: Option<usize>,
    resume_session_id: Option<String>,
    resume_only: Option<bool>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.start_or_resume_session_with_policy(
        &request_id,
        generation.as_deref(),
        &scope_kind,
        topic_id.as_deref(),
        chapter_id.as_deref(),
        &mode,
        &submode,
        game_type.as_deref(),
        max_count,
        resume_session_id.as_deref(),
        resume_only.unwrap_or(false),
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn reveal_flashcard(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.reveal_flashcard_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn mark_item_assisted(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.mark_item_assisted_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn grade_flashcard(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    rating: u8,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.grade_flashcard_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        rating,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn undo_flashcard_grade(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.undo_flashcard_grade_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn submit_qa_answer(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    answer: Value,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.submit_qa_answer_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        &answer,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn submit_self_assessment(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    level: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.submit_self_assessment_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        &level,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn submit_game_action(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    action: Value,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.submit_game_action_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        &action,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn skip_session_item(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.skip_session_item_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        &item_id,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn finish_or_pause_session(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    finish: bool,
    active_segment_ms: i64,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> IpcResult<SessionSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.finish_or_pause_session_checked(
        &request_id,
        generation.as_deref(),
        &session_id,
        finish,
        active_segment_ms,
        lease_id.as_deref(),
        expected_session_version,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn report_content_issue(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
    reason_code: String,
    note: String,
    session_id: Option<String>,
    item_id: Option<String>,
    skip_current: bool,
    time_context: Option<crate::app_services::learning_service::ReportTimeContext>,
) -> IpcResult<Id> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.report_content_issue_with_time(
        &request_id,
        generation.as_deref(),
        &entity_id,
        &reason_code,
        &note,
        session_id.as_deref(),
        item_id.as_deref(),
        skip_current,
        time_context.as_ref(),
    ) {
        Ok((iid, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, iid)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

// =========================================================================
// Settings, AI Offline, Storage & Backup/Restore/Delete-All
// =========================================================================

#[tauri::command]
pub fn get_settings_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<crate::app_services::settings_service::SettingsSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.settings.get_versioned_settings(generation.as_deref()) {
        Ok(m) => ok_res(&svc, request_id, &started_in, m),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    patch: BTreeMap<String, Value>,
) -> IpcResult<crate::app_services::settings_service::SettingsSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.settings.update_settings(&request_id, generation.as_deref(), &patch) {
        Ok((full, evs)) => {
            emit_all(&app, evs);
            emit_settings_sync(&app, &started_in, json!(&full.values));
            ok_res(&svc, request_id, &started_in, full)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn save_shortcut(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    action_id: String,
    keys: String,
) -> IpcResult<crate::app_services::settings_service::SettingsSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .settings
        .save_shortcut(&request_id, generation.as_deref(), &action_id, &keys)
    {
        Ok((full, evs)) => {
            emit_all(&app, evs);
            emit_settings_sync(&app, &started_in, json!(&full.values));
            ok_res(&svc, request_id, &started_in, full)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn reset_settings(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<crate::app_services::settings_service::SettingsSnapshot> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.settings.reset_settings(&request_id, generation.as_deref()) {
        Ok((full, evs)) => {
            emit_all(&app, evs);
            emit_settings_sync(&app, &started_in, json!(&full.values));
            ok_res(&svc, request_id, &started_in, full)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn get_storage_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
) -> Result<IpcResult<StorageSnapshot>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.settings.get_storage_snapshot() {
            Ok(s) => ok_res(&svc, request_id, &started_in, s),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn clear_cache(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
) -> Result<IpcResult<CacheClearResult>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.settings.clear_cache() {
            Ok(r) => {
                let meta = svc.boot.db.current_meta().ok();
                let _ = app.emit(
                    DOMAIN_EVENT_CHANNEL,
                    EventEnvelope {
                        event_id: Uuid::new_v4().to_string(),
                        event_type: "data.storage_changed".into(),
                        database_generation_id: meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default(),
                        data_revision: meta.as_ref().map(|m| m.data_revision).unwrap_or(0),
                        sequence: 0,
                        payload: json!({ "category": "cache" }),
                    },
                );
                ok_res(&svc, request_id, &started_in, r)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn open_data_folder(app: AppHandle, svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let p = svc.boot.data_dir.to_string_lossy().to_string();
    match app.opener().open_path(p, None::<&str>) {
        Ok(()) => ok_res(&svc, request_id, &started_in, true),
        Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
    }
}

#[tauri::command]
pub fn open_model_folder(app: AppHandle, svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let dir = svc.boot.data_dir.join("models");
    let _ = std::fs::create_dir_all(&dir);
    match app.opener().open_path(dir.to_string_lossy().to_string(), None::<&str>) {
        Ok(()) => ok_res(&svc, request_id, &started_in, true),
        Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
    }
}

#[tauri::command]
pub async fn validate_backup_folder(
    svc: State<'_, AppServices>,
    request_id: String,
    folder_path: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.settings.validate_backup_folder(&PathBuf::from(folder_path)) {
            Ok(ok) => ok_res(&svc, request_id, &started_in, ok),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn start_backup(
    svc: State<'_, AppServices>,
    request_id: String,
    dest_path: String,
    kind: String,
    includes_models: bool,
) -> Result<IpcResult<BackupCreatedReceipt>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        if kind != "manual" {
            return err_res(
                &svc,
                request_id,
                DomainError::invalid_input("kind", "Chỉ hỗ trợ sao lưu thủ công ('manual') qua lệnh người dùng."),
            );
        }
        match svc
            .settings
            .start_backup(&PathBuf::from(dest_path), &kind, includes_models)
        {
            Ok(r) => ok_res(&svc, request_id, &started_in, r),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn validate_restore_package(
    svc: State<'_, AppServices>,
    request_id: String,
    archive_path: String,
) -> Result<IpcResult<RestorePreflightReport>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.settings.validate_restore_package(&PathBuf::from(archive_path)) {
            Ok(r) => ok_res(&svc, request_id, &started_in, r),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    archive_path: String,
) -> Result<IpcResult<Value>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        match svc.settings.restore_backup_transition(&PathBuf::from(archive_path)) {
            Ok((prev_gen, next, safety_path)) => {
                let new_gen = next.generation_id.clone();
                let _ = app.emit(
                    DOMAIN_EVENT_CHANNEL,
                    EventEnvelope {
                        event_id: Uuid::new_v4().to_string(),
                        event_type: "data.restored".into(),
                        database_generation_id: new_gen.clone(),
                        data_revision: next.data_revision,
                        sequence: next.event_sequence,
                        payload: json!({ "new_generation": new_gen, "previous_generation": prev_gen }),
                    },
                );
                transition_res(request_id, prev_gen, next, json!({ "database_generation_id": new_gen, "safety_backup_path": safety_path }))
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub fn get_delete_knowledge_impact(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<DeleteAllImpact> {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.settings.get_delete_knowledge_impact(generation.as_deref()) {
        Ok(imp) => ok_res(&svc, request_id, &started_in, imp),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub async fn delete_all_knowledge(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    typed_confirmation: String,
    generation: Option<String>,
) -> Result<IpcResult<Id>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let Some(expected) = generation.as_deref().filter(|g|!g.is_empty()) else {
            return err_res(&svc,request_id,DomainError::invalid_input("generation","Thiếu thế hệ của xác nhận xóa."));
        };
        match svc.settings.delete_all_knowledge_transition_checked(&typed_confirmation,expected) {
            Ok((prev_gen, next)) => {
                let new_gen = next.generation_id.clone();
                let _ = app.emit(
                    DOMAIN_EVENT_CHANNEL,
                    EventEnvelope {
                        event_id: Uuid::new_v4().to_string(),
                        event_type: "knowledge.changed".into(),
                        database_generation_id: new_gen.clone(),
                        data_revision: next.data_revision,
                        sequence: next.event_sequence,
                        payload: json!({ "subtype": "delete_all", "previous_generation": prev_gen }),
                    },
                );
                transition_res(request_id, prev_gen, next, new_gen)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn get_model_catalog(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<Vec<ModelRowSnapshot>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.settings.get_model_catalog(generation.as_deref()) {
            Ok(rows) => ok_res(&svc, request_id, &started_in, rows),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

struct AtomicFlagGuard(Arc<AtomicBool>);

impl Drop for AtomicFlagGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub fn start_model_download(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    model_id: String,
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let Some(entry) = find_model_manifest(&model_id) else {
        return err_res(&svc, request_id, DomainError::invalid_input("model_id", "unknown model"));
    };
    let _cleanup_guard = svc
        .dl_cleanup_lock
        .lock()
        .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "download lock poisoned", true));
    let Ok(_cleanup_guard) = _cleanup_guard else {
        return err_res(&svc, request_id, DomainError::new("INTERNAL_LOCK_ERROR", "download lock poisoned", true));
    };
    if svc.dl_busy.swap(true, Ordering::SeqCst) {
        return err_res(&svc, request_id, DomainError::new("ACTIVE_JOB_CONFLICT", "Đang tải một model khác.", true));
    }
    let busy_guard = AtomicFlagGuard(svc.dl_busy.clone());
    let model_guard = match svc.boot.try_acquire_model_guard() {
        Ok(guard)=>guard,
        Err(err)=>return err_res(&svc,request_id,err),
    };
    if let Err(e) = svc.boot.require_ready_for_mutation() {
        return err_res(&svc, request_id, e);
    }
    svc.dl_pause.store(false, Ordering::SeqCst);
    svc.dl_cancel.store(false, Ordering::SeqCst);
    drop(_cleanup_guard);

    let start_now = chrono::Utc::now().timestamp_millis();
    if let Err(e) = svc.boot.db.with_write(
        "",
        Some(&started_in),
        "model_download_start",
        &json!({ "model_id": entry.id }),
        |ctx| {
            ctx.tx
                .execute(
                    "INSERT INTO model_installations
                     (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, last_error, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'downloading', 'unchecked', 'absent', 'unknown', 0, NULL, ?5)
                     ON CONFLICT(model_id) DO UPDATE SET transfer_state = 'downloading', last_error = NULL, updated_at = excluded.updated_at",
                    rusqlite::params![entry.id, entry.revision, entry.sha256, entry.expected_bytes as i64, start_now],
                )
                .map_err(|err| DomainError::new("COMMIT_FAILED", err.to_string(), true))?;
            Ok(())
        },
    ) {
        return err_res(&svc, request_id, e);
    }

    let models_dir = svc.boot.data_dir.join("models");
    let downloads_dir = svc.boot.data_dir.join("downloads");
    let boot = svc.boot.clone();
    let pause = svc.dl_pause.clone();
    let cancel = svc.dl_cancel.clone();
    let app_clone = app.clone();

    tauri::async_runtime::spawn(async move {
        let _busy_guard = busy_guard;
        let _model_guard = model_guard;
        let meta_boot = boot.clone();
        let cached_meta = tokio::task::spawn_blocking(move || meta_boot.db.current_meta().ok())
            .await
            .ok()
            .flatten();
        let gen_id = cached_meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default();
        let data_rev = cached_meta.as_ref().map(|m| m.data_revision).unwrap_or(0);
        let res = download_and_verify_model(
            &models_dir,
            &downloads_dir,
            entry,
            None,
            pause,
            cancel,
            |prog| {
                let _ = app_clone.emit(
                    DOMAIN_EVENT_CHANNEL,
                    EventEnvelope {
                        event_id: Uuid::new_v4().to_string(),
                        event_type: "task.updated".into(),
                        database_generation_id: gen_id.clone(),
                        data_revision: data_rev,
                        sequence: 0,
                        payload: json!({
                            "kind": "model_download",
                            "model_id": prog.model_id,
                            "downloaded_bytes": prog.downloaded_bytes,
                            "expected_bytes": prog.expected_bytes,
                            "phase": prog.phase
                        }),
                    },
                );
            },
        )
        .await;

        let ok = res.is_ok();
        let err_info = res.err().map(|e| (e.code, e.message_key));
        let err_code_out = err_info.as_ref().map(|(c, _)| c.clone());
        let db_boot = boot.clone();
        let (db_events, end_meta) = tokio::task::spawn_blocking(move || -> (Vec<EventEnvelope<Value>>, Option<crate::infra::db::DbMeta>) {
            let now = chrono::Utc::now().timestamp_millis();
            let evs = match err_info {
                None => {
                    let write_res = db_boot.db.with_write(
                        "",
                        None,
                        "model_download_complete",
                        &json!({ "model_id": entry.id }),
                        |ctx| {
                            ctx.tx
                                .execute(
                                    "INSERT INTO model_installations
                                     (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, updated_at)
                                     VALUES (?1, ?2, ?3, ?4, 'complete', 'valid', 'present', 'compatible', ?4, ?5)
                                     ON CONFLICT(model_id) DO UPDATE SET transfer_state = 'complete', integrity_state = 'valid', installation_state = 'present', compatibility_state = 'compatible', durable_bytes = excluded.durable_bytes, last_error = NULL, updated_at = excluded.updated_at",
                                    rusqlite::params![entry.id, entry.revision, entry.sha256, entry.expected_bytes as i64, now],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            // First verified model selected automatically, keeping ai.enabled = false (Spec F §8.2)
                            let cur_sel: Option<String> = ctx
                                .tx
                                .query_row("SELECT value_json FROM settings WHERE key = 'ai.selected_model_id'", [], |r| r.get(0))
                                .ok();
                            if cur_sel.as_deref() == Some("null") || cur_sel.is_none() {
                                let encoded = serde_json::to_string(entry.id)
                                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
                                ctx.tx
                                    .execute(
                                        "UPDATE settings SET value_json = ?1, field_rev = field_rev + 1, updated_at = ?2 WHERE key = 'ai.selected_model_id'",
                                        rusqlite::params![encoded, now],
                                    )
                                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                                ctx.emit_event("settings.changed", json!({ "keys": ["ai.selected_model_id"] }));
                            }
                            ctx.emit_event("data.storage_changed", json!({ "model_id": entry.id }));
                            Ok(())
                        },
                    );
                    write_res.map(|(_, _, evs)| evs).unwrap_or_default()
                }
                Some((code, msg)) => {
                    let (st, integ, compat) = match code.as_str() {
                        "PAUSED" => ("paused", None, None),
                        "CANCELLED" => ("cancelled", None, None),
                        "MODEL_HASH_MISMATCH" => ("failed", Some("invalid"), None),
                        "MODEL_INCOMPATIBLE" => ("failed", None, Some("incompatible")),
                        _ => ("network_error", None, None),
                    };
                    let durable_bytes = if st == "cancelled" {
                        0u64
                    } else {
                        read_checkpoint_durable_bytes(&db_boot.data_dir.join("downloads"), entry)
                    };
                    let _ = db_boot.db.with_write(
                        "",
                        Some(&gen_id),
                        "model_download_error",
                        &json!({ "model_id": entry.id, "state": st }),
                        |ctx| {
                            let integ_val = integ.unwrap_or("unchecked");
                            let compat_val = compat.unwrap_or("unknown");
                            ctx.tx
                                .execute(
                                    "INSERT INTO model_installations
                                     (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, last_error, updated_at)
                                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'absent', ?7, ?8, ?9, ?10)
                                     ON CONFLICT(model_id) DO UPDATE SET
                                       transfer_state = excluded.transfer_state,
                                       integrity_state = COALESCE(?11, model_installations.integrity_state),
                                       compatibility_state = COALESCE(?12, model_installations.compatibility_state),
                                       durable_bytes = excluded.durable_bytes,
                                       last_error = excluded.last_error,
                                       updated_at = excluded.updated_at",
                                    rusqlite::params![
                                        entry.id,
                                        entry.revision,
                                        entry.sha256,
                                        entry.expected_bytes as i64,
                                        st,
                                        integ_val,
                                        compat_val,
                                        durable_bytes as i64,
                                        &msg,
                                        now,
                                        integ,
                                        compat,
                                    ],
                                )
                                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                            Ok(())
                        },
                    );
                    Vec::new()
                }
            };
            let meta = db_boot.db.current_meta().ok();
            (evs, meta)
        })
        .await
        .unwrap_or_default();

        drop(_busy_guard);
        let settings_updated = db_events.iter().any(|e| e.event_type == "settings.changed");
        let end_gen = end_meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default();
        emit_all(&app_clone, db_events);
        if settings_updated {
            emit_settings_sync(&app_clone, &end_gen, json!({ "ai.selected_model_id": entry.id }));
        }
        let _ = app_clone.emit(
            DOMAIN_EVENT_CHANNEL,
            EventEnvelope {
                event_id: Uuid::new_v4().to_string(),
                event_type: "task.finished".into(),
                database_generation_id: end_gen,
                data_revision: end_meta.as_ref().map(|m| m.data_revision).unwrap_or(0),
                sequence: 0,
                payload: json!({ "kind": "model_download", "model_id": entry.id, "ok": ok, "error_code": err_code_out }),
            },
        );
    });

    ok_res(&svc, request_id, &started_in, true)
}

#[tauri::command]
pub fn pause_model_download(svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    svc.dl_pause.store(true, Ordering::SeqCst);
    ok_res(&svc, request_id, &started_in, true)
}

#[tauri::command]
pub async fn cancel_model_download(
    svc: State<'_, AppServices>,
    request_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let _cleanup_guard = svc.dl_cleanup_lock.lock();
        svc.dl_cancel.store(true, Ordering::SeqCst);
        // When cancelling a paused/errored/idle download, immediately clean up leftover .part/.ckpt.json files (H-19)
        if !svc.dl_busy.load(Ordering::SeqCst) {
            let downloads_dir = svc.boot.data_dir.join("downloads");
            if let Ok(entries) = std::fs::read_dir(&downloads_dir) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        if name.ends_with(".part") || name.ends_with(".ckpt.json") {
                            let _ = std::fs::remove_file(&p);
                        }
                    }
                }
            }
            let _ = svc.boot.db.with_write(
                "",
                Some(&started_in),
                "model_download_cancel",
                &json!({}),
                |ctx| {
                    let now = chrono::Utc::now().timestamp_millis();
                    ctx.tx
                        .execute(
                            "UPDATE model_installations
                             SET transfer_state = 'absent', durable_bytes = 0, last_error = NULL, updated_at = ?1
                             WHERE transfer_state IN ('paused', 'downloading', 'failed', 'network_error', 'cancelled') AND installation_state != 'present'",
                            rusqlite::params![now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    Ok(())
                },
            );
        }
        ok_res(&svc, request_id, &started_in, true)
    })
    .await
}

#[tauri::command]
pub fn request_ai_shutdown(
    svc: State<'_, AppServices>,
    request_id: String,
    mode: String, // "finish_then_off" | "safe_cancel"
) -> IpcResult<bool> {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let next = match mode.as_str() {
        "safe_cancel" => AiIntent::PendingOffCancel,
        "finish_then_off" => AiIntent::PendingOffFinish,
        _ => {
            return err_res(
                &svc,
                request_id,
                DomainError::invalid_input("mode", "mode phải là 'finish_then_off' hoặc 'safe_cancel'."),
            );
        }
    };
    svc.ai_runtime.set_intent(next);
    ok_res(&svc, request_id, &started_in, true)
}

#[tauri::command]
pub async fn test_installed_model(
    svc: State<'_, AppServices>,
    request_id: String,
    model_id: String,
) -> Result<IpcResult<ModelTestResult>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.settings.test_installed_model(&model_id) {
            Ok(res) => ok_res(&svc, request_id, &started_in, res),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn delete_installed_model(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    model_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc
            .settings
            .delete_installed_model(&request_id, generation.as_deref(), &model_id)
        {
            Ok((ok, evs)) => {
                if evs.iter().any(|ev|ev.event_type=="settings.changed") {
                    emit_settings_sync(&app,&started_in,json!({"ai.selected_model_id":Value::Null,"ai.enabled":false}));
                }
                emit_all(&app, evs);
                ok_res(&svc, request_id, &started_in, ok)
            }
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

fn task_notification_text(locale: &str, failed: bool, filename: &str) -> (&'static str,String) {
    if locale == "en" {
        ("Knowledge · Import",if failed {format!("Could not import {filename}")} else {format!("Finished processing {filename}")})
    } else {
        ("Knowledge · Nhập tài liệu",if failed {format!("Không thể nhập {filename}")} else {format!("Đã xử lý xong {filename}")})
    }
}
#[cfg(test)]
mod wave6_notification_tests {
 use super::*;
 #[test]
 fn wave6_notification_uses_selected_language_and_preserves_filename() {
  assert_eq!(task_notification_text("en",false,"Tên riêng.md"),("Knowledge · Import",String::from("Finished processing Tên riêng.md")));
  assert_eq!(task_notification_text("en",true,"Tên riêng.md").1,"Could not import Tên riêng.md");
  assert_eq!(task_notification_text("vi",true,"Tên riêng.md").1,"Không thể nhập Tên riêng.md");
 }
}
