use crate::app_services::bootstrap::AppBootstrap;
use crate::app_services::import_service::{
    ImportService, StagedFileHandle, StartImportPayload, StartImportResult, TaskJobView,
};
use crate::app_services::learning_service::{DashboardSnapshot, LearningService, SeenSlideRevision, SessionSnapshot};
use crate::app_services::library_service::{
    EntityNodeProjection, FolderProjection, ImpactProjection, LibraryService, SearchHitProjection, SearchCursor, SearchPageProjection,
    ContentEditorDraft, EditorSourceBlock, EditorSourceSelection, SourcePageRender, TopicProjection,
};
use crate::app_services::settings_service::{
    CacheClearResult, DeleteAllImpact, ModelRowSnapshot, SettingsService, StorageSnapshot,
};
use crate::domain::types::{DomainError, EventEnvelope, Id, IpcResult, TemplatePayload};
use crate::infra::ai::downloader::{download_and_verify_model, read_checkpoint_durable_bytes};
use crate::infra::ai::manifest::{find_model_manifest, record_download, DownloadState};
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime, ModelTestResult};
use crate::infra::backup::{BackupCreatedReceipt, RestorePreflightReport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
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

pub(crate) async fn run_blocking<T: Send + 'static>(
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
    use rusqlite::OptionalExtension;
    let snapshot=svc.boot.db.with_read(Some(started_in),|conn,meta|{
        let receipt:Option<(i64,i64)>=conn.query_row("SELECT data_revision,sequence FROM operation_log WHERE generation_id=?1 AND request_id=?2",rusqlite::params![started_in,&req_id],|row|Ok((row.get(0)?,row.get(1)?)))
            .optional().map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
        Ok(receipt.unwrap_or((meta.data_revision,meta.event_sequence)))
    });
    match snapshot {
        Ok((meta,(revision,sequence)))=>IpcResult::ok(req_id,meta.generation_id,revision,sequence,data),
        Err(error)=>err_res(svc,req_id,error),
    }
}

fn ok_res_at<T>(svc:&AppServices,req_id:String,meta:crate::infra::db::DbMeta,data:T)->IpcResult<T>{
    match svc.boot.db.current_meta(){
        Ok(current) if current.generation_id==meta.generation_id=>IpcResult::ok(req_id,meta.generation_id,meta.data_revision,meta.event_sequence,data),
        Ok(current)=>IpcResult::err(req_id,current.generation_id,stale_generation()),
        Err(error)=>IpcResult::err(req_id,String::new(),error),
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
pub async fn bootstrap_app(svc: State<'_, AppServices>) -> Result<IpcResult<BootstrapInfo>, String> {
    let svc = svc.inner().clone();
    let req_id = Uuid::new_v4().to_string();
    run_blocking(req_id.clone(), move || {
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
    }).await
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
        match svc.learning.get_dashboard_snapshot_versioned(generation.as_deref()) {
            Ok((meta,snap)) => ok_res_at(&svc, request_id, meta, snap),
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
        match svc.library.search_versioned(generation.as_deref(), &query, limit.unwrap_or(20)) {
            Ok((meta,hits)) => ok_res_at(&svc, request_id, meta, hits),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn get_search_page(svc: State<'_, AppServices>, request_id: String, generation: Option<String>,
    query: String, limit: Option<usize>, cursor: Option<SearchCursor>) -> Result<IpcResult<SearchPageProjection>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {
        let started=match bind_generation(&svc,&request_id,generation.as_deref()){Ok(id)=>id,Err(result)=>return result};
        match svc.library.search_page(Some(&started),&query,limit.unwrap_or(20),cursor.as_ref()) {
            Ok((meta,page)) => {
                if svc.boot.db.current_meta().is_ok_and(|current| current.generation_id==meta.generation_id) {
                    IpcResult::ok(request_id,meta.generation_id,meta.data_revision,meta.event_sequence,page)
                } else { err_res(&svc,request_id,stale_generation()) }
            }
            Err(error)=>err_res(&svc,request_id,error),
        }
    }).await
}

#[tauri::command]
pub async fn record_topic_access(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    context: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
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
        if !svc.boot.db.current_meta().is_ok_and(|meta| meta.generation_id == started_in) {
            svc.import.release_handles(&handles.iter().map(|handle| handle.handle_id.clone()).collect::<Vec<_>>());
            return err_res(&svc, request_id, stale_generation());
        }
        ok_res(&svc, request_id, &started_in, handles)
    })
    .await
}

#[tauri::command]
pub async fn release_import_handles(
    svc: State<'_, AppServices>,
    request_id: String,
    handle_ids: Vec<Id>,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        svc.import.release_handles(&handle_ids);
        ok_res(&svc, request_id, &started_in, true)
    }).await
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
pub async fn get_task_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<Vec<TaskJobView>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.import.get_task_snapshot_versioned(generation.as_deref()) {
        Ok((meta,jobs)) => ok_res_at(&svc, request_id, meta, jobs),
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
}

#[tauri::command]
pub async fn resolve_duplicate(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    job_id: String,
    decision: String,
    apply_remaining: bool,
) -> Result<IpcResult<TaskJobView>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn submit_pdf_password(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    job_id: String,
    password: Option<String>,
    skip: bool,
) -> Result<IpcResult<TaskJobView>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn retry_import_job(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    job_id: String,
    expected_job_version: i64,
) -> Result<IpcResult<TaskJobView>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn cancel_job(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    job_id: String,
) -> Result<IpcResult<TaskJobView>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn hide_task_receipt(
    svc: State<'_, AppServices>,
    request_id: String,
    job_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.import.hide_terminal_receipt(&job_id) {
            Ok(()) => ok_res(&svc, request_id, &started_in, true),
            Err(e) => err_res(&svc, request_id, e),
        }
    }).await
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
    include_slides: Option<bool>,
    include_practice: Option<bool>,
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
            .reprocess_document_with_options(
                &request_id,
                generation.as_deref(),
                &topic_id,
                source_version_id.as_deref(),
                password.as_deref(),
                include_slides.unwrap_or(true),
                include_practice.unwrap_or(true),
            )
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
pub async fn list_folders(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<Vec<FolderProjection>>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.list_folders_versioned(generation.as_deref()) {
        Ok((meta,list)) => ok_res_at(&svc, request_id, meta, list),
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
}

#[tauri::command]
pub async fn create_folder(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    name: String,
) -> Result<IpcResult<FolderProjection>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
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
    })
    .await
}

#[tauri::command]
pub async fn rename_folder(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: String,
    name: String,
    expected_metadata_rev: Option<i64>,
) -> Result<IpcResult<FolderProjection>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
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
    })
    .await
}

#[tauri::command]
pub async fn delete_folder(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: String,
) -> Result<IpcResult<Vec<Id>>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {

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

    }).await
}

#[tauri::command]
pub async fn get_library_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: Option<String>,
    query: Option<String>,
    detail_ids: Option<Vec<Id>>,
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
            .get_library_catalogue_versioned(generation.as_deref(), folder_id.as_deref(), query.as_deref(), detail_ids.as_deref())
        {
            Ok((meta,list)) => ok_res_at(&svc, request_id, meta, list),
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
        match svc.library.get_topic_detail_with_mode_versioned(
            generation.as_deref(),
            &topic_id,
            for_editor.unwrap_or(false),
        ) {
            Ok((meta,p)) => ok_res_at(&svc, request_id, meta, p),
            Err(e) => err_res(&svc, request_id, e),
        }
    })
    .await
}

#[tauri::command]
pub async fn create_topic(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    title: String,
    description: String,
    folder_id: Option<String>,
) -> Result<IpcResult<TopicProjection>, String> {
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
        .create_topic(&request_id, generation.as_deref(), &title, &description, folder_id.as_deref())
    {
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
pub async fn update_topic_metadata(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    title: String,
    description: String,
    expected_metadata_rev: Option<i64>,
) -> Result<IpcResult<TopicProjection>, String> {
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
        .update_topic_metadata(&request_id, generation.as_deref(), &topic_id, &title, &description, expected_metadata_rev)
    {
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
pub async fn move_topics(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
    destination_folder_id: String,
) -> Result<IpcResult<Vec<Id>>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {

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

    }).await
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
pub async fn get_delete_topics_impact(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
) -> Result<IpcResult<ImpactProjection>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.library.get_delete_topics_impact(generation.as_deref(), &topic_ids) {
        Ok(imp) => ok_res(&svc, request_id, &started_in, imp),
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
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
pub async fn load_content_draft(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
    expected_revision_id: Option<String>,
) -> Result<IpcResult<Option<TemplatePayload>>, String> {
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
        .load_content_draft_versioned(generation.as_deref(), &entity_id, expected_revision_id.as_deref())
    {
        Ok((meta,payload)) => ok_res_at(&svc, request_id, meta, payload),
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
}

#[tauri::command]
pub async fn load_content_editor_draft(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: Id,
    expected_revision_id: Id,
) -> Result<IpcResult<Option<ContentEditorDraft>>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.library.load_content_editor_draft(Some(&started), &entity_id, &expected_revision_id) {
            Ok((meta, data)) => ok_res_at(&svc, request_id, meta, data),
            Err(error) => err_res(&svc, request_id, error),
        }
    }).await
}

#[tauri::command]
pub async fn editor_source_blocks(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: Id,
    source_version_id: Id,
) -> Result<IpcResult<Vec<EditorSourceBlock>>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.library.editor_source_blocks(Some(&started), &topic_id, &source_version_id) {
            Ok((meta, data)) => ok_res_at(&svc, request_id, meta, data),
            Err(error) => err_res(&svc, request_id, error),
        }
    }).await
}

#[tauri::command]
pub async fn validate_editor_source_selection(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: Id,
    selection: EditorSourceSelection,
) -> Result<IpcResult<()>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match svc.library.validate_editor_source_selection(Some(&started), &topic_id, &selection) {
            Ok(meta) => ok_res_at(&svc, request_id, meta, ()),
            Err(error) => err_res(&svc, request_id, error),
        }
    }).await
}

#[tauri::command]
pub async fn save_content_draft(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
    payload: TemplatePayload,
    expected_revision_id: Option<String>,
    source_selections: Option<Vec<EditorSourceSelection>>,
) -> Result<IpcResult<Id>, String> {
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
        .save_content_draft_with_sources(
            &request_id, generation.as_deref(), &entity_id, &payload, expected_revision_id.as_deref(),
            source_selections.as_deref().unwrap_or_default(),
        )
    {
        Ok((did, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, did)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
}

#[tauri::command]
pub async fn publish_content_revision(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    entity_id: String,
    title: String,
    payload: TemplatePayload,
    expected_revision_id: Option<String>,
    source_selections: Option<Vec<EditorSourceSelection>>,
) -> Result<IpcResult<EntityNodeProjection>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {

    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc
        .library
        .publish_content_revision_with_sources(
            &request_id, generation.as_deref(), &entity_id, &title, &payload, expected_revision_id.as_deref(),
            source_selections.as_deref().unwrap_or_default(),
        )
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }

    }).await
}

#[tauri::command]
pub async fn detach_source(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    source_version_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn resolve_review_issue(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    issue_id: String,
    action: String,
) -> Result<IpcResult<bool>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {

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

    }).await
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
pub async fn create_practice_entity(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    parent_id: Option<String>,
    title: String,
    payload: TemplatePayload,
) -> Result<IpcResult<EntityNodeProjection>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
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
    })
    .await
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
pub async fn complete_lesson(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    lesson_id: String,
    expected_lesson_revision_id: Id,
    seen_slide_revisions: Vec<SeenSlideRevision>,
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
    })
    .await
}

#[tauri::command]
pub async fn complete_chapter_summary(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    chapter_id: String,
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
        .learning
        .complete_chapter_summary(&request_id, generation.as_deref(), &chapter_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
}

#[tauri::command]
pub async fn start_or_resume_session(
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
    force_new: Option<bool>,
    retry_source_session_id: Option<String>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {

    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.learning.start_or_resume_session_with_options(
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
        force_new.unwrap_or(false),
        retry_source_session_id.as_deref(),
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, &started_in, s)
        }
        Err(e) => err_res(&svc, request_id, e),
    }

    }).await
}

#[tauri::command]
pub async fn reveal_flashcard(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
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
    })
    .await
}

#[tauri::command]
pub async fn mark_item_assisted(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn grade_flashcard(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    rating: u8,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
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
    })
    .await
}

#[tauri::command]
pub async fn undo_flashcard_grade(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn submit_qa_answer(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    answer: Value,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn submit_self_assessment(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    level: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn submit_game_action(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    action: Value,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn skip_session_item(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    item_id: String,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn finish_or_pause_session(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    session_id: String,
    finish: bool,
    active_segment_ms: i64,
    lease_id: Option<String>,
    expected_session_version: Option<i64>,
) -> Result<IpcResult<SessionSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn report_content_issue(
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
) -> Result<IpcResult<Id>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

// =========================================================================
// Settings, AI Offline, Storage & Backup/Restore/Delete-All
// =========================================================================

#[tauri::command]
pub async fn get_settings_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<crate::app_services::settings_service::SettingsSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let generation = Some(started_in.clone());
        match svc.settings.settings_versioned_snapshot(generation.as_deref()) {
            Ok((meta,m)) => ok_res_at(&svc, request_id, meta, m),
            Err(e) => err_res(&svc, request_id, e),
        }
    }).await
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    patch: BTreeMap<String, Value>,
) -> Result<IpcResult<crate::app_services::settings_service::SettingsSnapshot>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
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
    })
    .await
}

#[tauri::command]
pub async fn save_shortcut(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    action_id: String,
    keys: String,
) -> Result<IpcResult<crate::app_services::settings_service::SettingsSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
}

#[tauri::command]
pub async fn reset_settings(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<crate::app_services::settings_service::SettingsSnapshot>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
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
pub async fn open_data_folder(app: AppHandle, svc: State<'_, AppServices>, request_id: String) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        let p = svc.boot.data_dir.to_string_lossy().to_string();
        match app.opener().open_path(p, None::<&str>) {
            Ok(()) => ok_res(&svc, request_id, &started_in, true),
            Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
        }
    }).await
}

#[tauri::command]
pub async fn open_model_folder(app: AppHandle, svc: State<'_, AppServices>, request_id: String) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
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
pub async fn get_delete_knowledge_impact(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> Result<IpcResult<DeleteAllImpact>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
    let started_in = match bind_generation(&svc, &request_id, generation.as_deref()) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let generation = Some(started_in.clone());
    match svc.settings.get_delete_knowledge_impact_versioned(generation.as_deref()) {
        Ok((meta,imp)) => ok_res_at(&svc, request_id, meta, imp),
        Err(e) => err_res(&svc, request_id, e),
    }
    })
    .await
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
        match svc.settings.get_model_catalog_versioned(generation.as_deref()) {
            Ok((meta,rows)) => ok_res_at(&svc, request_id, meta, rows),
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
pub async fn start_model_download(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    model_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc=svc.inner().clone();
    run_blocking(request_id.clone(),move|| {

    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    let Some(entry) = find_model_manifest(&model_id) else {
        return err_res(&svc, request_id, DomainError::invalid_input("model_id", "unknown model"));
    };
    let _cleanup_guard = svc.boot
        .download_model
        .lock()
        .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "download lock poisoned", true));
    let Ok(mut cleanup_guard) = _cleanup_guard else {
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

    let start_now = chrono::Utc::now().timestamp_millis();
    if let Err(e) = svc.boot.db.with_write(
        "",
        Some(&started_in),
        "model_download_start",
        &json!({ "model_id": entry.id }),
        |ctx| {
            record_download(&ctx.tx,entry,DownloadState::Downloading,start_now)?;
            Ok(())
        },
    ) {
        return err_res(&svc, request_id, e);
    }

    *cleanup_guard = Some(entry.id);
    drop(cleanup_guard);

    let models_dir = svc.boot.data_dir.join("models");
    let downloads_dir = svc.boot.data_dir.join("downloads");
    let boot = svc.boot.clone();
    let pause = svc.dl_pause.clone();
    let cancel = svc.dl_cancel.clone();
    let app_clone = app.clone();
    let cleanup_lock = svc.boot.download_model.clone();

    let download_generation = started_in.clone();
    tauri::async_runtime::spawn(async move {
        let _busy_guard = busy_guard;
        let _model_guard = model_guard;
        let meta_boot = boot.clone();
        let cached_meta = tokio::task::spawn_blocking(move || meta_boot.db.current_meta().ok())
            .await
            .ok()
            .flatten();
        let gen_id = download_generation;
        let data_rev = cached_meta.as_ref().map(|m| m.data_revision).unwrap_or(0);
        // A previous download may have moved the verified file before a DB write failed.
        let retry_dir = boot.data_dir.clone();
        let existing = tokio::task::spawn_blocking(move || {
            crate::infra::ai::downloader::verify_installed_model(&retry_dir, entry).ok()
        }).await.ok().flatten();
        let res = if cancel.load(Ordering::SeqCst) {
            Err(DomainError::new("CANCELLED", "model download cancelled", false))
        } else if let Some(path) = existing {
            Ok(path)
        } else {
        download_and_verify_model(
            &models_dir,
            &downloads_dir,
            entry,
            None,
            pause,
            cancel.clone(),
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
        .await
        };

        let db_boot = boot.clone();
        let (db_events, end_meta, err_code_out) = tokio::task::spawn_blocking(move || {
            let mut active_model = cleanup_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            // Keep cancellation, result persistence and releasing busy in one critical section.
            let res = crate::infra::ai::downloader::settle_download(res,cancel.load(Ordering::SeqCst),&downloads_dir,entry);
            let err_info = res.err();
            let mut err_code_out = err_info.as_ref().map(|error| error.code.clone());
            let now = chrono::Utc::now().timestamp_millis();
            let evs = match err_info {
                None => {
                    let write_res = commit_model_download(&db_boot, &gen_id, entry, now);
                    match write_res {
                        Ok((_, _, events)) => events,
                        Err(error) => {
                            err_code_out = Some(error.code.clone());
                            // Record the failure while SQLite is still writable so the catalog and the
                            // model row report it before the next reconcile derives it from the worker.
                            let code = error.code;
                            let recorded = db_boot.db.with_write(
                                "",
                                Some(&gen_id),
                                "model_download_error",
                                &json!({ "model_id": entry.id, "state": "failed" }),
                                |ctx| {
                                    record_download(&ctx.tx, entry, DownloadState::Failed {
                                        transfer: "failed", integrity: None, compatibility: None,
                                        durable: read_checkpoint_durable_bytes(&db_boot.data_dir.join("downloads"), entry),
                                        error: &code,
                                    }, now)?;
                                    Ok(())
                                },
                            );
                            recorded.map(|(_, _, events)| events).unwrap_or_default()
                        }
                    }
                }
                Some(error) => {
                    let _ = record_model_download_failure(&db_boot, &gen_id, entry, &error, now);
                    Vec::new()
                }
            };
            let meta = db_boot.db.current_meta().ok();
            *active_model = None;
            drop(_model_guard);
            drop(_busy_guard);
            (evs, meta, err_code_out)
        })
        .await
        .unwrap_or_else(|_|(Vec::new(),None,Some(String::from("INTERNAL_ERROR"))));

        let ok = err_code_out.is_none();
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

    }).await
}

fn record_model_download_failure(
    boot: &AppBootstrap,
    generation: &str,
    entry: &crate::infra::ai::manifest::ModelManifestEntry,
    error: &DomainError,
    now: i64,
) -> Result<(), DomainError> {
    let (transfer, integrity, compatibility) = match error.code.as_str() {
        "PAUSED" => ("paused", None, None),
        "CANCELLED" => ("cancelled", None, None),
        "MODEL_HASH_MISMATCH" => ("failed", Some("invalid"), None),
        "MODEL_INCOMPATIBLE" => ("failed", None, Some("incompatible")),
        _ => ("network_error", None, None),
    };
    let durable = if transfer == "cancelled" {
        0
    } else {
        read_checkpoint_durable_bytes(&boot.data_dir.join("downloads"), entry)
    };
    boot.db.with_write(
        "",
        Some(generation),
        "model_download_error",
        &json!({ "model_id": entry.id, "state": transfer }),
        |ctx| record_download(
            &ctx.tx, entry,
            DownloadState::Failed {
                transfer, integrity, compatibility, durable, error: &error.code,
            },
            now,
        ),
    )?;
    Ok(())
}

fn commit_model_download(
    boot: &AppBootstrap,
    generation: &str,
    entry: &crate::infra::ai::manifest::ModelManifestEntry,
    now: i64,
) -> Result<(crate::infra::db::DbMeta, (), Vec<EventEnvelope<Value>>), DomainError> {
    boot.db.with_write(
        "",
        Some(generation),
        "model_download_complete",
        &json!({ "model_id": entry.id }),
        |ctx| {
            record_download(&ctx.tx,entry,DownloadState::Complete,now)?;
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
    )
}

#[tauri::command]
pub async fn pause_model_download(svc: State<'_, AppServices>, request_id: String) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
    let started_in = match bind_generation(&svc, &request_id, None) {
        Ok(id) => id,
        Err(result) => return result,
    };
    svc.dl_pause.store(true, Ordering::SeqCst);
    ok_res(&svc, request_id, &started_in, true)
    })
    .await
}

#[tauri::command]
pub async fn cancel_model_download(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    model_id: String,
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    let req_err = request_id.clone();
    run_blocking(req_err, move || {
        let started_in = match bind_generation(&svc, &request_id, None) {
            Ok(id) => id,
            Err(result) => return result,
        };
        match cancel_model_download_for(&svc, &started_in, &model_id) {
            Ok(events) => {
                emit_all(&app, events);
                ok_res(&svc, request_id, &started_in, true)
            }
            Err(error) => err_res(&svc, request_id, error),
        }
    }).await
}

fn cancel_model_download_for(
    svc: &AppServices,
    generation: &str,
    model_id: &str,
) -> Result<Vec<EventEnvelope<Value>>, DomainError> {
    let entry = find_model_manifest(model_id)
        .ok_or_else(|| DomainError::invalid_input("model_id", "unknown model"))?;
    let active_model = svc.boot.download_model.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    svc.boot.require_ready_for_mutation()?;
    let downloading = svc.dl_busy.load(Ordering::SeqCst);
    if downloading && *active_model == Some(entry.id) {
        // The worker owns the final state and reports it through task.finished.
        svc.dl_cancel.store(true, Ordering::SeqCst);
        return Ok(Vec::new());
    }
    // A worker for another model may hold the model lease, so a stale partial or a verified file
    // left by a failed install can only be cleaned under that lease. Lock order: download ->
    // model access -> DB.
    let _model_lease = if downloading { None } else { Some(svc.boot.try_acquire_model_guard()?) };
    let holds_model_lease = _model_lease.is_some();
    let downloads = svc.boot.data_dir.join("downloads");
    let final_path = svc.boot.data_dir.join("models").join(entry.id).join(entry.filename);
    let (_, _, events) = svc.boot.db.with_write(
        "",
        Some(generation),
        "model_download_cancel",
        &json!({ "model_id": entry.id }),
        |ctx| {
            let installed: bool = match ctx.tx.query_row(
                "SELECT installation_state = 'present' FROM model_installations WHERE model_id = ?1",
                [entry.id],
                |r| r.get(0),
            ) {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => false,
                Err(error) => return Err(DomainError::new("READ_FAILED", error.to_string(), true)),
            };
            // Another model holds the lease, so this cancel can clean nothing yet. Rejecting before
            // any delete or update keeps the failed row, the files and the outbox untouched.
            if !installed && !holds_model_lease && final_path.is_file() {
                return Err(DomainError::new(
                    "ACTIVE_JOB_CONFLICT",
                    "Model khác đang được sử dụng. Vui lòng thử lại.",
                    true,
                ));
            }
            let mut removed_partials = false;
            for ext in ["part", "ckpt.json"] {
                match std::fs::remove_file(downloads.join(format!("{}.{}", entry.filename, ext))) {
                    Ok(()) => removed_partials = true,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                    Err(error) => return Err(DomainError::new("STORAGE_UNAVAILABLE", error.to_string(), true)),
                }
            }
            let mut removed_final = false;
            if holds_model_lease && !installed {
                // A verified file left behind by a failed install is not a valid installation.
                match std::fs::remove_file(&final_path) {
                    Ok(()) => removed_final = true,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                    Err(error) => return Err(DomainError::new("STORAGE_UNAVAILABLE", error.to_string(), true)),
                }
            }
            ctx.tx.execute(
                "UPDATE model_installations SET transfer_state='absent', integrity_state='unchecked',
                        compatibility_state='unknown', durable_bytes=0, last_error=NULL, updated_at=?1
                 WHERE model_id=?2 AND installation_state!='present'",
                rusqlite::params![chrono::Utc::now().timestamp_millis(), entry.id],
            ).map_err(|error| DomainError::new("COMMIT_FAILED", error.to_string(), true))?;
            if removed_partials || removed_final {
                ctx.emit_event("data.storage_changed", json!({ "category": "models" }));
            }
            Ok(())
        },
    )?;
    Ok(events)
}

#[tauri::command]
pub async fn request_ai_shutdown(
    svc: State<'_, AppServices>,
    request_id: String,
    mode: String, // "finish_then_off" | "safe_cancel"
) -> Result<IpcResult<bool>, String> {
    let svc = svc.inner().clone();
    run_blocking(request_id.clone(), move || {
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
    }).await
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

#[cfg(test)]
mod antigravity_envelope_tests {
    use super::*;
    #[test]
    fn reg_b27_mutation_replay_uses_its_receipt_revision() {
        let dir=tempfile::tempdir().unwrap();let boot=Arc::new(AppBootstrap::start(&dir.path().join("data"),&dir.path().join("cache")).unwrap());let svc=AppServices::new(boot);
        let generation=svc.boot.db.current_meta().unwrap().generation_id;
        let(body,_)=svc.library.create_topic("original-write",Some(&generation),"First","",None).unwrap();let expected=svc.boot.db.current_meta().unwrap().data_revision;
        svc.library.create_topic("later-write",Some(&generation),"Later","",None).unwrap();
        let reply=ok_res(&svc,"original-write".into(),&generation,body);
        if let IpcResult::Ok{data_revision,..}=reply{assert_eq!(data_revision,expected);}else{panic!("unexpected mutation error");}
    }
    #[test]
    fn reg_b27_read_envelope_keeps_snapshot_revision_across_an_interleaved_commit() {
        let dir=tempfile::tempdir().unwrap();let boot=Arc::new(AppBootstrap::start(&dir.path().join("data"),&dir.path().join("cache")).unwrap());let svc=AppServices::new(boot);
        let (meta,body)=svc.settings.settings_versioned_snapshot(None).unwrap();let generation=svc.boot.db.current_meta().unwrap().generation_id;
        svc.library.create_topic("interleaving",Some(&generation),"Another commit","",None).unwrap();
        let expected=body.data_revision;
        let reply=ok_res_at(&svc,"read".into(),meta,body);
        if let IpcResult::Ok{data_revision,..}=reply{assert_eq!(data_revision,expected);}else{panic!("unexpected read error");}
    }
}

#[cfg(test)]
mod scoped_model_download_tests {
    use super::*;

    #[test]
    fn cancel_touches_only_selected_model() {
        let root=tempfile::tempdir().unwrap();
        let svc=AppServices::new(Arc::new(AppBootstrap::start(
            &root.path().join("data"), &root.path().join("cache"),
        ).unwrap()));
        let generation=svc.boot.db.current_meta().unwrap().generation_id;
        let downloads=svc.boot.data_dir.join("downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let a=find_model_manifest("qwen3-0.6b").unwrap();
        let b=find_model_manifest("qwen3-1.7b").unwrap();
        for entry in [a,b] {
            for ext in ["part","ckpt.json"] {
                std::fs::write(downloads.join(format!("{}.{}",entry.filename,ext)),b"test").unwrap();
            }
        }
        assert_eq!(cancel_model_download_for(&svc,&generation,"unknown").unwrap_err().code, "INVALID_INPUT");
        assert_eq!(std::fs::read_dir(&downloads).unwrap().count(),4);
        svc.dl_busy.store(true,Ordering::SeqCst);
        *svc.boot.download_model.lock().unwrap()=Some(b.id);
        cancel_model_download_for(&svc,&generation,a.id).unwrap();
        assert!(!svc.dl_cancel.load(Ordering::SeqCst));
        assert_eq!(std::fs::read_dir(&downloads).unwrap().count(),2);
        cancel_model_download_for(&svc,&generation,b.id).unwrap();
        assert!(svc.dl_cancel.load(Ordering::SeqCst));
        assert_eq!(std::fs::read_dir(&downloads).unwrap().count(),2);
        svc.dl_busy.store(false,Ordering::SeqCst);
        cancel_model_download_for(&svc,&generation,b.id).unwrap();
        cancel_model_download_for(&svc,&generation,b.id).unwrap();
        assert_eq!(std::fs::read_dir(&downloads).unwrap().count(),0);
    }

    #[test]
    fn model_download_failure_persists_the_error_code() {
        let root = tempfile::tempdir().unwrap();
        let boot = AppBootstrap::start(&root.path().join("data"), &root.path().join("cache")).unwrap();
        let generation = boot.db.current_meta().unwrap().generation_id;
        let entry = find_model_manifest("qwen3-0.6b").unwrap();
        let error = DomainError::new("MODEL_HASH_MISMATCH", "download_checksum_detail", false);

        record_model_download_failure(&boot, &generation, entry, &error, 1).unwrap();

        let conn = boot.db.lock_writer().unwrap();
        let row: (String, String, String) = conn.query_row(
            "SELECT transfer_state, integrity_state, last_error FROM model_installations WHERE model_id = ?1",
            [entry.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(row, ("failed".into(), "invalid".into(), error.code));
    }

    #[test]
    fn catalogue_keeps_an_interrupted_model_failed_while_another_downloads() {
        let root = tempfile::tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(
            &root.path().join("data"), &root.path().join("cache"),
        ).unwrap());
        let settings = SettingsService::new(boot.clone(), Arc::new(LocalAiRuntime::new()));
        let a = find_model_manifest("qwen3-0.6b").unwrap();
        let b = find_model_manifest("qwen3-1.7b").unwrap();
        boot.db.with_write("", None, "qa_seed_downloads", &json!({}), |ctx| {
            record_download(&ctx.tx, a, DownloadState::Downloading, 1)?;
            record_download(&ctx.tx, b, DownloadState::Downloading, 2)?;
            Ok(())
        }).unwrap();
        boot.dl_busy.store(true, Ordering::SeqCst);
        *boot.download_model.lock().unwrap() = Some(b.id);

        let models = settings.get_model_catalog(None).unwrap();
        let failed = models.iter().find(|model| model.id == a.id).unwrap();
        assert_eq!(failed.transfer_state, "failed");
        assert_eq!(failed.last_error.as_deref(), Some("COMMIT_FAILED"));
        assert_eq!(models.iter().find(|model| model.id == b.id).unwrap().transfer_state, "downloading");
    }

    #[test]
    fn completion_propagates_the_database_failure_and_retries_cleanly() {
        let root=tempfile::tempdir().unwrap();
        let boot=AppBootstrap::start(&root.path().join("data"),&root.path().join("cache")).unwrap();
        let generation=boot.db.current_meta().unwrap().generation_id;
        let entry=find_model_manifest("qwen3-0.6b").unwrap();
        boot.db.lock_writer().unwrap().execute_batch(
            "CREATE TRIGGER qa_commit_failure BEFORE INSERT ON model_installations
             BEGIN SELECT RAISE(ABORT,'injected QA failure'); END;"
        ).unwrap();
        assert_eq!(commit_model_download(&boot,&generation,entry,1).unwrap_err().code,"COMMIT_FAILED");
        boot.db.lock_writer().unwrap().execute_batch("DROP TRIGGER qa_commit_failure").unwrap();
        let (_, _, events)=commit_model_download(&boot,&generation,entry,2).unwrap();
        assert!(events.iter().any(|e|e.event_type=="data.storage_changed"));
        let c=boot.db.lock_writer().unwrap();
        assert_eq!(c.query_row("SELECT count(*) FROM model_installations WHERE model_id=?1 AND installation_state='present'",
            [entry.id],|r|r.get::<_,i64>(0)).unwrap(),1);
    }

    #[test]
    fn cancel_removes_an_unregistered_final_file_and_reports_storage_once() {
        let root = tempfile::tempdir().unwrap();
        let svc = AppServices::new(Arc::new(AppBootstrap::start(
            &root.path().join("data"), &root.path().join("cache"),
        ).unwrap()));
        let generation = svc.boot.db.current_meta().unwrap().generation_id;
        let a = find_model_manifest("qwen3-0.6b").unwrap();
        let model_dir = svc.boot.data_dir.join("models").join(a.id);
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(model_dir.join(a.filename), b"orphan after a failed install").unwrap();
        svc.boot.db.with_write("", None, "qa_seed_failed_install", &json!({}), |ctx| {
            record_download(&ctx.tx, a, DownloadState::Failed {
                transfer: "failed", integrity: None, compatibility: None, durable: 0, error: "COMMIT_FAILED",
            }, 1)?;
            Ok(())
        }).unwrap();

        let events = cancel_model_download_for(&svc, &generation, a.id).unwrap();
        assert!(!model_dir.join(a.filename).exists(), "the unregistered file must be removed");
        assert!(events.iter().filter(|e| e.event_type == "data.storage_changed").count() == 1);
        let (transfer, error): (String, Option<String>) = svc.boot.db.with_read(None, |conn, _| {
            Ok(conn.query_row(
                "SELECT transfer_state, last_error FROM model_installations WHERE model_id = ?1",
                [a.id], |r| Ok((r.get(0)?, r.get(1)?)),
            ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?)
        }).unwrap().1;
        assert_eq!(transfer, "absent");
        assert_eq!(error, None);

        let repeated = cancel_model_download_for(&svc, &generation, a.id).unwrap();
        assert!(repeated.is_empty(), "repeating the cancel must not report a second storage change");
    }

    #[test]
    fn cancel_keeps_an_installed_model_and_its_file() {
        let root = tempfile::tempdir().unwrap();
        let svc = AppServices::new(Arc::new(AppBootstrap::start(
            &root.path().join("data"), &root.path().join("cache"),
        ).unwrap()));
        let generation = svc.boot.db.current_meta().unwrap().generation_id;
        let a = find_model_manifest("qwen3-0.6b").unwrap();
        let model_dir = svc.boot.data_dir.join("models").join(a.id);
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(model_dir.join(a.filename), b"installed model bytes").unwrap();
        svc.boot.db.with_write("", None, "qa_seed_installed", &json!({}), |ctx| {
            record_download(&ctx.tx, a, DownloadState::Downloading, 1)?;
            ctx.tx.execute(
                "UPDATE model_installations SET transfer_state='complete', installation_state='present',
                        integrity_state='valid', compatibility_state='compatible', durable_bytes=expected_bytes
                 WHERE model_id=?1",
                [a.id],
            ).map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
            Ok(())
        }).unwrap();

        let events = cancel_model_download_for(&svc, &generation, a.id).unwrap();
        assert!(model_dir.join(a.filename).exists(), "an installed model file must survive cancel");
        assert!(events.is_empty());
        let (transfer, installation): (String, String) = svc.boot.db.with_read(None, |conn, _| {
            Ok(conn.query_row(
                "SELECT transfer_state, installation_state FROM model_installations WHERE model_id = ?1",
                [a.id], |r| Ok((r.get(0)?, r.get(1)?)),
            ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?)
        }).unwrap().1;
        assert_eq!(transfer, "complete");
        assert_eq!(installation, "present");
    }

    #[test]
    fn cancel_rejects_a_busy_lease_and_preserves_the_failed_model() {
        let root = tempfile::tempdir().unwrap();
        let svc = AppServices::new(Arc::new(AppBootstrap::start(
            &root.path().join("data"), &root.path().join("cache"),
        ).unwrap()));
        let settings = SettingsService::new(svc.boot.clone(), Arc::new(LocalAiRuntime::new()));
        let generation = svc.boot.db.current_meta().unwrap().generation_id;
        let a = find_model_manifest("qwen3-0.6b").unwrap();
        let b = find_model_manifest("qwen3-1.7b").unwrap();
        let final_path = svc.boot.data_dir.join("models").join(a.id).join(a.filename);
        let downloads = svc.boot.data_dir.join("downloads");
        let partial = downloads.join(format!("{}.part", a.filename));
        let checkpoint = downloads.join(format!("{}.ckpt.json", a.filename));
        std::fs::create_dir_all(final_path.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::write(&final_path, b"orphan after a failed install").unwrap();
        std::fs::write(&partial, b"partial download").unwrap();
        std::fs::write(&checkpoint, b"{}").unwrap();
        svc.boot.db.with_write("", None, "qa_seed_busy_cancel", &json!({}), |ctx| {
            record_download(&ctx.tx, a, DownloadState::Failed {
                transfer: "failed", integrity: None, compatibility: None, durable: 0, error: "COMMIT_FAILED",
            }, 1)?;
            record_download(&ctx.tx, b, DownloadState::Downloading, 2)?;
            Ok(())
        }).unwrap();

        // Another model holds the app-wide model lease while its own worker downloads it.
        let lease = svc.boot.try_acquire_model_guard().unwrap();
        svc.dl_busy.store(true, Ordering::SeqCst);
        *svc.boot.download_model.lock().unwrap() = Some(b.id);

        let error = cancel_model_download_for(&svc, &generation, a.id).unwrap_err();
        assert_eq!(error.code, "ACTIVE_JOB_CONFLICT");
        assert!(final_path.is_file(), "a rejected cancel must keep the unregistered file");
        assert!(partial.is_file(), "a rejected cancel must keep the partial download");
        assert!(checkpoint.is_file(), "a rejected cancel must keep the download checkpoint");
        let (transfer, last_error): (String, Option<String>) = svc.boot.db.with_read(None, |conn, _| {
            Ok(conn.query_row(
                "SELECT transfer_state, last_error FROM model_installations WHERE model_id = ?1",
                [a.id], |r| Ok((r.get(0)?, r.get(1)?)),
            ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?)
        }).unwrap().1;
        assert_eq!(transfer, "failed");
        assert_eq!(last_error.as_deref(), Some("COMMIT_FAILED"));
        let outbox: i64 = svc.boot.db.with_read(None, |conn, _| {
            Ok(conn.query_row(
                "SELECT count(*) FROM event_outbox WHERE event_type = 'data.storage_changed'",
                [], |r| r.get(0),
            ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?)
        }).unwrap().1;
        assert_eq!(outbox, 0, "a rejected cancel must not record a storage event");
        let models = settings.get_model_catalog(Some(&generation)).unwrap();
        assert_eq!(models.iter().find(|m| m.id == a.id).unwrap().transfer_state, "failed");
        assert_eq!(models.iter().find(|m| m.id == b.id).unwrap().transfer_state, "downloading");
        assert!(!svc.dl_cancel.load(Ordering::SeqCst), "the worker for B must keep running");

        // Once B releases the lease the same cancel cleans A and reports one storage change.
        *svc.boot.download_model.lock().unwrap() = None;
        svc.dl_busy.store(false, Ordering::SeqCst);
        drop(lease);
        let events = cancel_model_download_for(&svc, &generation, a.id).unwrap();
        assert_eq!(events.iter().filter(|e| e.event_type == "data.storage_changed").count(), 1);
        assert!(!final_path.exists());
        assert!(!partial.exists());
        assert!(!checkpoint.exists());
        let (transfer, last_error): (String, Option<String>) = svc.boot.db.with_read(None, |conn, _| {
            Ok(conn.query_row(
                "SELECT transfer_state, last_error FROM model_installations WHERE model_id = ?1",
                [a.id], |r| Ok((r.get(0)?, r.get(1)?)),
            ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?)
        }).unwrap().1;
        assert_eq!(transfer, "absent");
        assert_eq!(last_error, None);
        let repeated = cancel_model_download_for(&svc, &generation, a.id).unwrap();
        assert!(repeated.is_empty(), "repeating the cancel must not report a second storage change");
    }

    #[test]
    fn a_failed_commit_records_a_retryable_error_row() {
        let root = tempfile::tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(
            &root.path().join("data"), &root.path().join("cache"),
        ).unwrap());
        let entry = find_model_manifest("qwen3-0.6b").unwrap();
        boot.db.with_write("", None, "qa_seed_downloading", &json!({}), |ctx| {
            record_download(&ctx.tx, entry, DownloadState::Downloading, 1)?;
            Ok(())
        }).unwrap();
        boot.db.with_write("", None, "qa_record_failure", &json!({}), |ctx| {
            record_download(&ctx.tx, entry, DownloadState::Failed {
                transfer: "failed", integrity: None, compatibility: None, durable: 0, error: "COMMIT_FAILED",
            }, 2)?;
            Ok(())
        }).unwrap();
        let (transfer, error): (String, Option<String>) = boot.db.with_read(None, |conn, _| {
            Ok(conn.query_row(
                "SELECT transfer_state, last_error FROM model_installations WHERE model_id = ?1",
                [entry.id], |r| Ok((r.get(0)?, r.get(1)?)),
            ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?)
        }).unwrap().1;
        assert_eq!(transfer, "failed");
        assert_eq!(error.as_deref(), Some("COMMIT_FAILED"));
        let settings = SettingsService::new(boot.clone(), Arc::new(LocalAiRuntime::new()));
        let row = settings.get_model_catalog(None).unwrap().into_iter().find(|m| m.id == entry.id).unwrap();
        assert_eq!(row.transfer_state, "failed");
        assert_eq!(row.last_error.as_deref(), Some("COMMIT_FAILED"));
    }
}
