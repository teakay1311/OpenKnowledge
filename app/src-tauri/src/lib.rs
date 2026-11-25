pub mod app_services;
pub mod domain;
pub mod infra;
pub mod ipc;
mod menu;

use app_services::bootstrap::AppBootstrap;
use domain::types::IpcResult;
use ipc::AppServices;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use uuid::Uuid;

fn sanitize_deep_link(deep_link: Option<String>) -> Option<String> {
    match deep_link.as_deref() {
        Some("general")
        | Some("general:sound")
        | Some("general:notifications")
        | Some("general:shortcuts")
        | Some("general:advanced")
        | Some("ai")
        | Some("data") => deep_link,
        _ => None,
    }
}

pub fn open_settings_window_inner<R: Runtime>(
    app: &AppHandle<R>,
    deep_link: Option<String>,
) -> Result<(), String> {
    let safe_link = sanitize_deep_link(deep_link);
    if let Some(existing) = app.get_webview_window("settings") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        if let Some(link) = safe_link {
            let _ = existing.emit("knowledge://settings-deeplink", link);
        }
        return Ok(());
    }

    let url = match safe_link {
        Some(ref link) => format!("settings.html?link={}", link),
        None => "settings.html".to_string(),
    };

    let mut builder = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App(url.into()))
        .title("Cài đặt")
        .inner_size(860.0, 680.0)
        .min_inner_size(640.0, 480.0)
        .resizable(true)
        .center();

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }

    builder.build().map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::command]
fn open_settings_window(app: AppHandle, deep_link: Option<String>) -> Result<(), String> {
    open_settings_window_inner(&app, deep_link)
}

#[tauri::command]
fn close_settings_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("settings") {
        win.close().map_err(|err| err.to_string())?;
    }
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.set_focus();
    }
    Ok(())
}

#[tauri::command]
fn sync_settings_broadcast(app: AppHandle, payload: serde_json::Value) -> Result<(), String> {
    app.emit("knowledge://settings-sync", payload)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn get_notification_permission_status(app: AppHandle, svc: State<'_, AppServices>) -> IpcResult<String> {
    let status = match app.notification().permission_state() {
        Ok(state) => format!("{state:?}").to_lowercase(),
        Err(_) => "denied".to_string(),
    };
    let meta = svc.boot.db.current_meta().ok();
    IpcResult::ok(
        Uuid::new_v4().to_string(),
        meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default(),
        meta.as_ref().map(|m| m.data_revision).unwrap_or(0),
        meta.as_ref().map(|m| m.event_sequence).unwrap_or(0),
        status,
    )
}

#[tauri::command]
fn request_notification_permission(app: AppHandle, svc: State<'_, AppServices>) -> IpcResult<String> {
    let status = match app.notification().request_permission() {
        Ok(state) => format!("{state:?}").to_lowercase(),
        Err(_) => "denied".to_string(),
    };
    let meta = svc.boot.db.current_meta().ok();
    IpcResult::ok(
        Uuid::new_v4().to_string(),
        meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default(),
        meta.as_ref().map(|m| m.data_revision).unwrap_or(0),
        meta.as_ref().map(|m| m.event_sequence).unwrap_or(0),
        status,
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("failed to resolve app_data_dir: {e}"))?;
            let cache_dir = app
                .path()
                .app_cache_dir()
                .map_err(|e| format!("failed to resolve app_cache_dir: {e}"))?;
            let bootstrap = Arc::new(
                AppBootstrap::start(&data_dir, &cache_dir)
                    .map_err(|e| format!("bootstrap failed ({}): {}", e.code, e.message_key))?,
            );
            let services = AppServices::new(bootstrap);
            let bg_settings = services.settings.clone();
            let bg_handle = app.handle().clone();
            app.manage(services);

            // Background scheduler for auto-backup retention & daily review reminders (60s cadence)
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                interval.tick().await; // skip immediate boot tick
                loop {
                    interval.tick().await;
                    if let Some((title, body)) = bg_settings.run_scheduled_tick() {
                        let _ = bg_handle.notification().builder().title(&title).body(&body).show();
                    }
                }
            });

            let app_menu = menu::build_app_menu(app.handle())?;
            app.set_menu(app_menu)?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            menu::handle_menu_event(app, event.id().as_ref());
        })
        .invoke_handler(tauri::generate_handler![
            open_settings_window,
            close_settings_window,
            sync_settings_broadcast,
            get_notification_permission_status,
            request_notification_permission,
            ipc::bootstrap_app,
            ipc::get_dashboard_snapshot,
            ipc::get_search_results,
            ipc::record_topic_access,
            ipc::register_import_paths,
            ipc::release_import_handles,
            ipc::start_import,
            ipc::get_task_snapshot,
            ipc::resolve_duplicate,
            ipc::submit_pdf_password,
            ipc::cancel_job,
            ipc::hide_task_receipt,
            ipc::reprocess_document,
            ipc::list_folders,
            ipc::create_folder,
            ipc::rename_folder,
            ipc::delete_folder,
            ipc::get_library_snapshot,
            ipc::get_topic_detail,
            ipc::create_topic,
            ipc::update_topic_metadata,
            ipc::move_topics,
            ipc::duplicate_topic,
            ipc::get_delete_topics_impact,
            ipc::delete_topics,
            ipc::save_content_draft,
            ipc::publish_content_revision,
            ipc::detach_source,
            ipc::resolve_review_issue,
            ipc::render_source_page,
            ipc::export_knowledge,
            ipc::create_practice_entity,
            ipc::open_source_external,
            ipc::complete_lesson,
            ipc::complete_chapter_summary,
            ipc::start_or_resume_session,
            ipc::reveal_flashcard,
            ipc::mark_item_assisted,
            ipc::grade_flashcard,
            ipc::undo_flashcard_grade,
            ipc::submit_qa_answer,
            ipc::submit_self_assessment,
            ipc::submit_game_action,
            ipc::skip_session_item,
            ipc::finish_or_pause_session,
            ipc::report_content_issue,
            ipc::get_settings_snapshot,
            ipc::update_settings,
            ipc::save_shortcut,
            ipc::reset_settings,
            ipc::get_storage_snapshot,
            ipc::clear_cache,
            ipc::open_data_folder,
            ipc::open_model_folder,
            ipc::validate_backup_folder,
            ipc::start_backup,
            ipc::validate_restore_package,
            ipc::restore_backup,
            ipc::get_delete_knowledge_impact,
            ipc::delete_all_knowledge,
            ipc::get_model_catalog,
            ipc::start_model_download,
            ipc::pause_model_download,
            ipc::cancel_model_download,
            ipc::request_ai_shutdown,
            ipc::test_installed_model,
            ipc::delete_installed_model,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Knowledge desktop shell");
}
