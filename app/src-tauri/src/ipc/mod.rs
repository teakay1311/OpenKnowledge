use crate::app_services::bootstrap::AppBootstrap;
use crate::app_services::import_service::{
    ImportService, StagedFileHandle, StartImportPayload, StartImportResult, TaskJobView,
};
use crate::app_services::learning_service::{DashboardSnapshot, LearningService, SessionSnapshot};
use crate::app_services::library_service::{
    EntityNodeProjection, FolderProjection, ImpactProjection, LibraryService, SearchHitProjection,
    SourcePageRender, TopicProjection,
};
use crate::app_services::settings_service::{
    CacheClearResult, DeleteAllImpact, ModelRowSnapshot, SettingsService, StorageSnapshot,
};
use crate::domain::types::{DomainError, EventEnvelope, Id, IpcResult, TemplatePayload};
use crate::infra::ai::downloader::download_and_verify_model;
use crate::infra::ai::manifest::find_model_manifest;
use crate::infra::ai::runtime::{AiIntent, LocalAiRuntime, ModelTestResult};
use crate::infra::backup::{BackupCreatedReceipt, RestorePreflightReport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

pub const DOMAIN_EVENT_CHANNEL: &str = "knowledge://domain-event";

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
        Self {
            boot,
            import,
            library,
            learning,
            settings,
            ai_runtime,
            dl_pause: Arc::new(AtomicBool::new(false)),
            dl_cancel: Arc::new(AtomicBool::new(false)),
            dl_busy: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn emit_all(app: &AppHandle, events: Vec<EventEnvelope<Value>>) {
    for ev in events {
        let _ = app.emit(DOMAIN_EVENT_CHANNEL, ev);
    }
}

fn ok_res<T>(svc: &AppServices, req_id: String, data: T) -> IpcResult<T> {
    match svc.boot.db.current_meta() {
        Ok(m) => IpcResult::ok(req_id, m.generation_id, m.data_revision, m.event_sequence, data),
        Err(e) => IpcResult::err(req_id, String::new(), e),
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
pub fn get_dashboard_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<DashboardSnapshot> {
    match svc.learning.get_dashboard_snapshot(generation.as_deref()) {
        Ok(snap) => ok_res(&svc, request_id, snap),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_search_results(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    query: String,
    limit: Option<usize>,
) -> IpcResult<Vec<SearchHitProjection>> {
    match svc.library.search(generation.as_deref(), &query, limit.unwrap_or(20)) {
        Ok(hits) => ok_res(&svc, request_id, hits),
        Err(e) => err_res(&svc, request_id, e),
    }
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
    match svc.learning.record_topic_access(&request_id, generation.as_deref(), &topic_id, &context) {
        Ok((done, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, done)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

// =========================================================================
// Smart Import & Tasks
// =========================================================================

#[tauri::command]
pub fn register_import_paths(
    svc: State<'_, AppServices>,
    request_id: String,
    paths: Vec<String>,
) -> IpcResult<Vec<StagedFileHandle>> {
    let pbufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let handles = svc.import.register_native_paths(&pbufs);
    ok_res(&svc, request_id, handles)
}

#[tauri::command]
pub fn release_import_handles(
    svc: State<'_, AppServices>,
    request_id: String,
    handle_ids: Vec<Id>,
) -> IpcResult<bool> {
    svc.import.release_handles(&handle_ids);
    ok_res(&svc, request_id, true)
}

#[tauri::command]
pub fn start_import(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    payload: StartImportPayload,
) -> IpcResult<StartImportResult> {
    match svc.import.start_import(&request_id, generation.as_deref(), &payload) {
        Ok((res, evs)) => {
            emit_all(&app, evs);
            // Spawn background heavy worker for queued jobs (non-blocking for UI!)
            let imp = svc.import.clone();
            let app_clone = app.clone();
            let job_ids = res.job_ids.clone();
            std::thread::spawn(move || {
                for jid in job_ids {
                    if let Ok((_view, job_evs)) = imp.process_job(&jid) {
                        emit_all(&app_clone, job_evs);
                    }
                }
            });
            ok_res(&svc, request_id, res)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_task_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<Vec<TaskJobView>> {
    match svc.import.get_task_snapshot(generation.as_deref()) {
        Ok(jobs) => ok_res(&svc, request_id, jobs),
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
    match svc
        .import
        .resolve_duplicate(&request_id, generation.as_deref(), &job_id, &decision, apply_remaining)
    {
        Ok((view, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, view)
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
    match svc.import.submit_pdf_password(&job_id, password.as_deref(), skip) {
        Ok((view, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, view)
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
    match svc.import.cancel_job(&job_id) {
        Ok((view, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, view)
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
    match svc.import.hide_terminal_receipt(&job_id) {
        Ok(()) => ok_res(&svc, request_id, true),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn reprocess_document(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    source_version_id: Option<String>,
) -> IpcResult<Vec<Id>> {
    match svc
        .import
        .reprocess_document(&request_id, generation.as_deref(), &topic_id, source_version_id.as_deref())
    {
        Ok((pids, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, pids)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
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
    match svc.library.list_folders(generation.as_deref()) {
        Ok(list) => ok_res(&svc, request_id, list),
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
    match svc.library.create_folder(&request_id, generation.as_deref(), &name) {
        Ok((f, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, f)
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
) -> IpcResult<FolderProjection> {
    match svc.library.rename_folder(&request_id, generation.as_deref(), &folder_id, &name) {
        Ok((f, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, f)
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
    match svc.library.delete_folder(&request_id, generation.as_deref(), &folder_id) {
        Ok((moved, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, moved)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_library_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    folder_id: Option<String>,
    query: Option<String>,
) -> IpcResult<Vec<TopicProjection>> {
    match svc
        .library
        .get_library_snapshot(generation.as_deref(), folder_id.as_deref(), query.as_deref())
    {
        Ok(list) => ok_res(&svc, request_id, list),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_topic_detail(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
) -> IpcResult<TopicProjection> {
    match svc.library.get_topic_detail(generation.as_deref(), &topic_id) {
        Ok(p) => ok_res(&svc, request_id, p),
        Err(e) => err_res(&svc, request_id, e),
    }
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
    match svc
        .library
        .create_topic(&request_id, generation.as_deref(), &title, &description, folder_id.as_deref())
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, p)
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
) -> IpcResult<TopicProjection> {
    match svc
        .library
        .update_topic_metadata(&request_id, generation.as_deref(), &topic_id, &title, &description)
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, p)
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
    match svc
        .library
        .move_topics(&request_id, generation.as_deref(), &topic_ids, &destination_folder_id)
    {
        Ok((moved, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, moved)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn duplicate_topic(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_id: String,
    new_title: Option<String>,
    target_folder_id: Option<String>,
) -> IpcResult<TopicProjection> {
    match svc.library.duplicate_topic(
        &request_id,
        generation.as_deref(),
        &topic_id,
        new_title.as_deref(),
        target_folder_id.as_deref(),
    ) {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_delete_topics_impact(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
) -> IpcResult<ImpactProjection> {
    match svc.library.get_delete_topics_impact(generation.as_deref(), &topic_ids) {
        Ok(imp) => ok_res(&svc, request_id, imp),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn delete_topics(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
    impact_token: Option<String>,
) -> IpcResult<Vec<Id>> {
    match svc
        .library
        .delete_topics(&request_id, generation.as_deref(), &topic_ids, impact_token.as_deref())
    {
        Ok((removed, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, removed)
        }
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
    match svc
        .library
        .save_content_draft(&request_id, generation.as_deref(), &entity_id, &payload)
    {
        Ok((did, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, did)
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
    match svc
        .library
        .publish_content_revision(&request_id, generation.as_deref(), &entity_id, &title, &payload)
    {
        Ok((p, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, p)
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
    match svc
        .library
        .detach_source(&request_id, generation.as_deref(), &topic_id, &source_version_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, ok)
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
    match svc
        .library
        .resolve_or_dismiss_issue(&request_id, generation.as_deref(), &issue_id, &action)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn render_source_page(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    source_version_id: String,
    page: u32,
    scale_percent: f64,
) -> IpcResult<SourcePageRender> {
    match svc
        .library
        .render_source_page(generation.as_deref(), &source_version_id, page, scale_percent)
    {
        Ok(r) => ok_res(&svc, request_id, r),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn export_knowledge(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    topic_ids: Vec<Id>,
    dest_path: String,
) -> IpcResult<usize> {
    match svc
        .library
        .export_knowledge_json(generation.as_deref(), &topic_ids, &PathBuf::from(dest_path))
    {
        Ok(cnt) => ok_res(&svc, request_id, cnt),
        Err(e) => err_res(&svc, request_id, e),
    }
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
            ok_res(&svc, request_id, p)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn open_source_external(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    source_version_id: String,
) -> IpcResult<bool> {
    match svc
        .library
        .prepare_external_source_file(generation.as_deref(), &source_version_id)
    {
        Ok(path) => match app.opener().open_path(path, None::<&str>) {
            Ok(()) => ok_res(&svc, request_id, true),
            Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
        },
        Err(e) => err_res(&svc, request_id, e),
    }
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
    seen_slide_ids: Vec<Id>,
) -> IpcResult<bool> {
    match svc
        .learning
        .complete_lesson(&request_id, generation.as_deref(), &lesson_id, &seen_slide_ids)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, ok)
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
    match svc
        .learning
        .complete_chapter_summary(&request_id, generation.as_deref(), &chapter_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, ok)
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
) -> IpcResult<SessionSnapshot> {
    match svc.learning.start_or_resume_session(
        &request_id,
        generation.as_deref(),
        &scope_kind,
        topic_id.as_deref(),
        chapter_id.as_deref(),
        &mode,
        &submode,
        game_type.as_deref(),
        max_count,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .reveal_flashcard(&request_id, generation.as_deref(), &session_id, &item_id)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<bool> {
    match svc
        .learning
        .mark_item_assisted(&request_id, generation.as_deref(), &session_id, &item_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, ok)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .grade_flashcard(&request_id, generation.as_deref(), &session_id, &item_id, rating)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .undo_flashcard_grade(&request_id, generation.as_deref(), &session_id)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .submit_qa_answer(&request_id, generation.as_deref(), &session_id, &item_id, &answer)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .submit_self_assessment(&request_id, generation.as_deref(), &session_id, &item_id, &level)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .submit_game_action(&request_id, generation.as_deref(), &session_id, &item_id, &action)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc
        .learning
        .skip_session_item(&request_id, generation.as_deref(), &session_id, &item_id)
    {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<SessionSnapshot> {
    match svc.learning.finish_or_pause_session(
        &request_id,
        generation.as_deref(),
        &session_id,
        finish,
        active_segment_ms,
    ) {
        Ok((s, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, s)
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
) -> IpcResult<Id> {
    match svc.learning.report_content_issue(
        &request_id,
        generation.as_deref(),
        &entity_id,
        &reason_code,
        &note,
        session_id.as_deref(),
        item_id.as_deref(),
        skip_current,
    ) {
        Ok((iid, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, iid)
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
) -> IpcResult<BTreeMap<String, Value>> {
    match svc.settings.get_settings_snapshot(generation.as_deref()) {
        Ok(m) => ok_res(&svc, request_id, m),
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
) -> IpcResult<BTreeMap<String, Value>> {
    match svc.settings.update_settings(&request_id, generation.as_deref(), &patch) {
        Ok((full, evs)) => {
            emit_all(&app, evs);
            let _ = app.emit("knowledge://settings-sync", &full);
            ok_res(&svc, request_id, full)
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
) -> IpcResult<BTreeMap<String, Value>> {
    match svc
        .settings
        .save_shortcut(&request_id, generation.as_deref(), &action_id, &keys)
    {
        Ok((full, evs)) => {
            emit_all(&app, evs);
            let _ = app.emit("knowledge://settings-sync", &full);
            ok_res(&svc, request_id, full)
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
) -> IpcResult<BTreeMap<String, Value>> {
    match svc.settings.reset_settings(&request_id, generation.as_deref()) {
        Ok((full, evs)) => {
            emit_all(&app, evs);
            let _ = app.emit("knowledge://settings-sync", &full);
            ok_res(&svc, request_id, full)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_storage_snapshot(
    svc: State<'_, AppServices>,
    request_id: String,
) -> IpcResult<StorageSnapshot> {
    match svc.settings.get_storage_snapshot() {
        Ok(s) => ok_res(&svc, request_id, s),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn clear_cache(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
) -> IpcResult<CacheClearResult> {
    match svc.settings.clear_cache() {
        Ok(r) => {
            let _ = app.emit(
                DOMAIN_EVENT_CHANNEL,
                EventEnvelope {
                    event_id: Uuid::new_v4().to_string(),
                    event_type: "data.storage_changed".into(),
                    database_generation_id: svc.boot.db.current_meta().map(|m| m.generation_id).unwrap_or_default(),
                    data_revision: svc.boot.db.current_meta().map(|m| m.data_revision).unwrap_or(0),
                    sequence: svc.boot.db.current_meta().map(|m| m.event_sequence).unwrap_or(0),
                    payload: json!({ "category": "cache" }),
                },
            );
            ok_res(&svc, request_id, r)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn open_data_folder(app: AppHandle, svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    let p = svc.boot.data_dir.to_string_lossy().to_string();
    match app.opener().open_path(p, None::<&str>) {
        Ok(()) => ok_res(&svc, request_id, true),
        Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
    }
}

#[tauri::command]
pub fn open_model_folder(app: AppHandle, svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    let dir = svc.boot.data_dir.join("models");
    let _ = std::fs::create_dir_all(&dir);
    match app.opener().open_path(dir.to_string_lossy().to_string(), None::<&str>) {
        Ok(()) => ok_res(&svc, request_id, true),
        Err(e) => err_res(&svc, request_id, DomainError::new("PERMISSION_DENIED", e.to_string(), false)),
    }
}

#[tauri::command]
pub fn validate_backup_folder(
    svc: State<'_, AppServices>,
    request_id: String,
    folder_path: String,
) -> IpcResult<bool> {
    match svc.settings.validate_backup_folder(&PathBuf::from(folder_path)) {
        Ok(ok) => ok_res(&svc, request_id, ok),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn start_backup(
    svc: State<'_, AppServices>,
    request_id: String,
    dest_path: String,
    kind: String,
    includes_models: bool,
) -> IpcResult<BackupCreatedReceipt> {
    match svc
        .settings
        .start_backup(&PathBuf::from(dest_path), &kind, includes_models)
    {
        Ok(r) => ok_res(&svc, request_id, r),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn validate_restore_package(
    svc: State<'_, AppServices>,
    request_id: String,
    archive_path: String,
) -> IpcResult<RestorePreflightReport> {
    match svc.settings.validate_restore_package(&PathBuf::from(archive_path)) {
        Ok(r) => ok_res(&svc, request_id, r),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn restore_backup(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    archive_path: String,
) -> IpcResult<Value> {
    let prev_gen = svc.boot.db.current_meta().map(|m| m.generation_id).unwrap_or_default();
    match svc.settings.restore_backup(&PathBuf::from(archive_path)) {
        Ok((new_gen, safety_path)) => {
            let _ = app.emit(
                DOMAIN_EVENT_CHANNEL,
                EventEnvelope {
                    event_id: Uuid::new_v4().to_string(),
                    event_type: "data.restored".into(),
                    database_generation_id: new_gen.clone(),
                    data_revision: 0,
                    sequence: 0,
                    payload: json!({ "new_generation": new_gen, "previous_generation": prev_gen }),
                },
            );
            ok_res(&svc, request_id, json!({ "database_generation_id": new_gen, "safety_backup_path": safety_path }))
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_delete_knowledge_impact(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<DeleteAllImpact> {
    match svc.settings.get_delete_knowledge_impact(generation.as_deref()) {
        Ok(imp) => ok_res(&svc, request_id, imp),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn delete_all_knowledge(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    typed_confirmation: String,
) -> IpcResult<Id> {
    match svc.settings.delete_all_knowledge(&typed_confirmation) {
        Ok(new_gen) => {
            let _ = app.emit(
                DOMAIN_EVENT_CHANNEL,
                EventEnvelope {
                    event_id: Uuid::new_v4().to_string(),
                    event_type: "knowledge.changed".into(),
                    database_generation_id: new_gen.clone(),
                    data_revision: 0,
                    sequence: 0,
                    payload: json!({ "subtype": "delete_all" }),
                },
            );
            ok_res(&svc, request_id, new_gen)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn get_model_catalog(
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
) -> IpcResult<Vec<ModelRowSnapshot>> {
    match svc.settings.get_model_catalog(generation.as_deref()) {
        Ok(rows) => ok_res(&svc, request_id, rows),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn start_model_download(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    model_id: String,
) -> IpcResult<bool> {
    let Some(entry) = find_model_manifest(&model_id) else {
        return err_res(&svc, request_id, DomainError::invalid_input("model_id", "unknown model"));
    };
    if svc.dl_busy.swap(true, Ordering::SeqCst) {
        return err_res(&svc, request_id, DomainError::new("ACTIVE_JOB_CONFLICT", "Đang tải một model khác.", true));
    }
    svc.dl_pause.store(false, Ordering::SeqCst);
    svc.dl_cancel.store(false, Ordering::SeqCst);

    let models_dir = svc.boot.data_dir.join("models");
    let downloads_dir = svc.boot.data_dir.join("downloads");
    let boot = svc.boot.clone();
    let pause = svc.dl_pause.clone();
    let cancel = svc.dl_cancel.clone();
    let busy = svc.dl_busy.clone();
    let app_clone = app.clone();

    tauri::async_runtime::spawn(async move {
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
                        database_generation_id: boot.db.current_meta().map(|m| m.generation_id).unwrap_or_default(),
                        data_revision: boot.db.current_meta().map(|m| m.data_revision).unwrap_or(0),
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

        let now = chrono::Utc::now().timestamp_millis();
        if let Ok(conn) = boot.db.lock_writer() {
            match &res {
                Ok(_) => {
                    let _ = conn.execute(
                        "INSERT INTO model_installations
                         (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, updated_at)
                         VALUES (?1, ?2, ?3, ?4, 'complete', 'valid', 'present', 'compatible', ?4, ?5)
                         ON CONFLICT(model_id) DO UPDATE SET transfer_state = 'complete', integrity_state = 'valid', installation_state = 'present', compatibility_state = 'compatible', durable_bytes = excluded.durable_bytes, last_error = NULL, updated_at = excluded.updated_at",
                        rusqlite::params![entry.id, entry.revision, entry.sha256, entry.expected_bytes as i64, now],
                    );
                    // First verified model selected automatically, keeping ai.enabled = false (Spec F §8.2)
                    let cur_sel: Option<String> = conn
                        .query_row("SELECT value_json FROM settings WHERE key = 'ai.selected_model_id'", [], |r| r.get(0))
                        .ok();
                    if cur_sel.as_deref() == Some("null") || cur_sel.is_none() {
                        let _ = conn.execute(
                            "UPDATE settings SET value_json = ?1, updated_at = ?2 WHERE key = 'ai.selected_model_id'",
                            rusqlite::params![serde_json::to_string(entry.id).unwrap(), now],
                        );
                    }
                }
                Err(e) => {
                    let st = if e.code == "PAUSED" {
                        "paused"
                    } else if e.code == "CANCELLED" {
                        "cancelled"
                    } else {
                        "network_error"
                    };
                    let _ = conn.execute(
                        "INSERT INTO model_installations
                         (model_id, manifest_revision, expected_sha256, expected_bytes, transfer_state, integrity_state, installation_state, compatibility_state, durable_bytes, last_error, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'unchecked', 'absent', 'unknown', 0, ?6, ?7)
                         ON CONFLICT(model_id) DO UPDATE SET transfer_state = excluded.transfer_state, last_error = excluded.last_error, updated_at = excluded.updated_at",
                        rusqlite::params![entry.id, entry.revision, entry.sha256, entry.expected_bytes as i64, st, &e.message_key, now],
                    );
                }
            }
        }
        busy.store(false, Ordering::SeqCst);
        let _ = app_clone.emit(
            DOMAIN_EVENT_CHANNEL,
            EventEnvelope {
                event_id: Uuid::new_v4().to_string(),
                event_type: "task.finished".into(),
                database_generation_id: boot.db.current_meta().map(|m| m.generation_id).unwrap_or_default(),
                data_revision: boot.db.current_meta().map(|m| m.data_revision).unwrap_or(0),
                sequence: 0,
                payload: json!({ "kind": "model_download", "model_id": entry.id, "ok": res.is_ok() }),
            },
        );
    });

    ok_res(&svc, request_id, true)
}

#[tauri::command]
pub fn pause_model_download(svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    svc.dl_pause.store(true, Ordering::SeqCst);
    ok_res(&svc, request_id, true)
}

#[tauri::command]
pub fn cancel_model_download(svc: State<'_, AppServices>, request_id: String) -> IpcResult<bool> {
    svc.dl_cancel.store(true, Ordering::SeqCst);
    ok_res(&svc, request_id, true)
}

#[tauri::command]
pub fn request_ai_shutdown(
    svc: State<'_, AppServices>,
    request_id: String,
    mode: String, // "finish_then_off" | "safe_cancel"
) -> IpcResult<bool> {
    let next = if mode == "safe_cancel" {
        AiIntent::PendingOffCancel
    } else {
        AiIntent::PendingOffFinish
    };
    svc.ai_runtime.set_intent(next);
    ok_res(&svc, request_id, true)
}

#[tauri::command]
pub fn test_installed_model(
    svc: State<'_, AppServices>,
    request_id: String,
    model_id: String,
) -> IpcResult<ModelTestResult> {
    match svc.settings.test_installed_model(&model_id) {
        Ok(res) => ok_res(&svc, request_id, res),
        Err(e) => err_res(&svc, request_id, e),
    }
}

#[tauri::command]
pub fn delete_installed_model(
    app: AppHandle,
    svc: State<'_, AppServices>,
    request_id: String,
    generation: Option<String>,
    model_id: String,
) -> IpcResult<bool> {
    match svc
        .settings
        .delete_installed_model(&request_id, generation.as_deref(), &model_id)
    {
        Ok((ok, evs)) => {
            emit_all(&app, evs);
            ok_res(&svc, request_id, ok)
        }
        Err(e) => err_res(&svc, request_id, e),
    }
}
