pub mod app_services;
pub mod domain;
pub mod infra;
pub mod ipc;
mod menu;

use app_services::bootstrap::AppBootstrap;
use domain::types::IpcResult;
use ipc::{run_blocking, AppServices};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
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
async fn sync_settings_broadcast(
    app: AppHandle, svc: State<'_, AppServices>, payload: serde_json::Value, generation: String,
) -> Result<(), String> {
    let svc = svc.inner().clone();
    let request_id = Uuid::new_v4().to_string();
    let result = run_blocking(request_id.clone(), move || {
        let meta = match svc.boot.db.current_meta() {
            Ok(meta) => meta,
            Err(error) => return IpcResult::err(request_id, generation, error),
        };
        if meta.generation_id != generation {
            return IpcResult::err(request_id, generation, domain::types::DomainError::new(
                "STALE_GENERATION", "STALE_GENERATION", false,
            ));
        }
        let emitted = app.emit(
            "knowledge://settings-sync",
            serde_json::json!({ "values": payload, "generation": generation }),
        ).map_err(|error| error.to_string());
        IpcResult::ok(request_id, generation, meta.data_revision, meta.event_sequence, emitted)
    }).await?;
    match result {
        IpcResult::Ok { data, .. } => data,
        IpcResult::Error { error, .. } => Err(error.code),
        IpcResult::Cancelled { .. } => Err("CANCELLED".into()),
    }
}

#[tauri::command]
async fn get_notification_permission_status(app: AppHandle, svc: State<'_, AppServices>) -> Result<IpcResult<String>, String> {
    let svc = svc.inner().clone();
    let request_id = Uuid::new_v4().to_string();
    run_blocking(request_id.clone(), move || {
        let status = match app.notification().permission_state() {
            Ok(state) => format!("{state:?}").to_lowercase(),
            Err(_) => "denied".to_string(),
        };
        let meta = svc.boot.db.current_meta().ok();
        IpcResult::ok(
            request_id,
            meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default(),
            meta.as_ref().map(|m| m.data_revision).unwrap_or(0),
            meta.as_ref().map(|m| m.event_sequence).unwrap_or(0),
            status,
        )
    }).await
}

#[tauri::command]
async fn request_notification_permission(app: AppHandle, svc: State<'_, AppServices>) -> Result<IpcResult<String>, String> {
    let svc = svc.inner().clone();
    let request_id = Uuid::new_v4().to_string();
    run_blocking(request_id.clone(), move || {
        let status = match app.notification().request_permission() {
            Ok(state) => format!("{state:?}").to_lowercase(),
            Err(_) => "denied".to_string(),
        };
        let meta = svc.boot.db.current_meta().ok();
        IpcResult::ok(
            request_id,
            meta.as_ref().map(|m| m.generation_id.clone()).unwrap_or_default(),
            meta.as_ref().map(|m| m.data_revision).unwrap_or(0),
            meta.as_ref().map(|m| m.event_sequence).unwrap_or(0),
            status,
        )
    }).await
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
            let bootstrap = match AppBootstrap::start(&data_dir, &cache_dir) {
                Ok(boot) => Arc::new(boot),
                Err(error) if error.code == "RESTORE_RECOVERY_REQUIRED" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    let handle = app.handle().clone();
                    app.dialog()
                        .message("Không thể mở dữ liệu hiện có. Dữ liệu cần được khôi phục trước khi tiếp tục.")
                        .title("Cần khôi phục dữ liệu")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                    return Ok(());
                }
                Err(error) => return Err(format!("bootstrap failed ({}): {}", error.code, error.message_key).into()),
            };
            let services = AppServices::new(bootstrap);
            let bg_settings = services.settings.clone();
            let bg_handle = app.handle().clone();
            let remember_win = services
                .settings
                .get_settings_snapshot(None)
                .ok()
                .and_then(|s| s.get("advanced.remember_window").and_then(|v| v.as_bool()))
                .unwrap_or(true);
            app.manage(services);

            let win_state_path = data_dir.join("window_state.json");
            if remember_win {
                if let Some(main_win) = app.get_webview_window("main") {
                    if let Ok(raw) = std::fs::read_to_string(&win_state_path) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                            let monitors = main_win.available_monitors().unwrap_or_default();
                            let win_w = v.get("width").and_then(|x| x.as_u64()).map(|w| w as u32);
                            let win_h = v.get("height").and_then(|x| x.as_u64()).map(|h| h as u32);
                            let pos_xy = (
                                v.get("x").and_then(|x| x.as_i64()),
                                v.get("y").and_then(|y| y.as_i64()),
                            );
                            if let (Some(x), Some(y)) = pos_xy {
                                let w_i = win_w.unwrap_or(1280) as i64;
                                let h_i = win_h.unwrap_or(800) as i64;
                                let matching_mon = monitors.iter().find(|m| {
                                    let mp = m.position();
                                    let ms = m.size();
                                    let mx0 = mp.x as i64;
                                    let my0 = mp.y as i64;
                                    let mx1 = mx0 + ms.width as i64;
                                    let my1 = my0 + ms.height as i64;
                                    x < mx1 && x.saturating_add(w_i) > mx0 && y < my1 && y.saturating_add(h_i) > my0
                                });
                                if let Some(mon) = matching_mon {
                                    let mp = mon.position();
                                    let ms = mon.size();
                                    let scale = mon.scale_factor().max(1.0);
                                    let min_w = (760.0 * scale).round() as u32;
                                    let min_h = (520.0 * scale).round() as u32;
                                    let clamped_size = match (win_w, win_h) {
                                        (Some(w), Some(h)) => Some((
                                            w.clamp(min_w, ms.width.max(min_w)),
                                            h.clamp(min_h, ms.height.max(min_h)),
                                        )),
                                        _ => None,
                                    };
                                    let eff_w = clamped_size.map(|(w, _)| w as i64).unwrap_or(w_i.min(ms.width as i64));
                                    let eff_h = clamped_size.map(|(_, h)| h as i64).unwrap_or(h_i.min(ms.height as i64));
                                    let mx0 = mp.x as i64;
                                    let my0 = mp.y as i64;
                                    let mx1 = mx0 + ms.width as i64;
                                    let my1 = my0 + ms.height as i64;
                                    let clamped_x = x.clamp(mx0, (mx1 - eff_w).max(mx0));
                                    let clamped_y = y.clamp(my0, (my1 - eff_h).max(my0));
                                    // Position first so macOS resolves backing scale factor on target display before sizing
                                    let _ = main_win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
                                        clamped_x as i32,
                                        clamped_y as i32,
                                    )));
                                    if let Some((w, h)) = clamped_size {
                                        let _ = main_win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w, h)));
                                    }
                                } else {
                                    let scale = main_win.scale_factor().unwrap_or(1.0).max(1.0);
                                    let min_w = (760.0 * scale).round() as u32;
                                    let min_h = (520.0 * scale).round() as u32;
                                    if let (Some(w), Some(h)) = (win_w, win_h) {
                                        let _ = main_win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
                                            w.max(min_w),
                                            h.max(min_h),
                                        )));
                                    }
                                    let _ = main_win.center();
                                }
                            } else if let (Some(w), Some(h)) = (win_w, win_h) {
                                let scale = main_win.scale_factor().unwrap_or(1.0).max(1.0);
                                let min_w = (760.0 * scale).round() as u32;
                                let min_h = (520.0 * scale).round() as u32;
                                let _ = main_win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
                                    w.max(min_w),
                                    h.max(min_h),
                                )));
                            }
                        }
                    }
                }
            }

            // Background scheduler for auto-backup retention & daily review reminders (60s cadence)
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                interval.tick().await; // skip immediate boot tick
                loop {
                    interval.tick().await;
                    let tick_settings = bg_settings.clone();
                    let tick_res = tokio::task::spawn_blocking(move || tick_settings.run_scheduled_tick())
                        .await
                        .ok()
                        .flatten();
                    if let Some((nid, gen_id, title, body)) = tick_res {
                        let granted = matches!(
                            bg_handle.notification().permission_state(),
                            Ok(tauri_plugin_notification::PermissionState::Granted)
                        );
                        let outcome = if !granted {
                            "discarded"
                        } else if bg_handle.notification().builder().title(&title).body(&body).show().is_ok() {
                            "delivered"
                        } else {
                            "deferred"
                        };
                        let fin_settings = bg_settings.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            fin_settings.finalize_notification_in_generation(&nid, Some(&gen_id), outcome);
                        })
                        .await;
                    }
                }
            });

            let app_menu = menu::build_app_menu(app.handle())?;
            app.set_menu(app_menu)?;
            Ok(())
        })
        .on_window_event({
            let win_write_seq = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let win_write_lock = std::sync::Arc::new(std::sync::Mutex::new(()));
            move |win, event| {
                if win.label() != "main" {
                    return;
                }
                if matches!(
                    event,
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) | tauri::WindowEvent::CloseRequested { .. }
                ) {
                    let Some(svc) = win.try_state::<AppServices>() else {
                        return;
                    };
                    if !svc.boot.remember_window.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    if let (Ok(sz), Ok(pos)) = (win.inner_size(), win.outer_position()) {
                        let scale = win.scale_factor().unwrap_or(1.0).max(1.0);
                        let min_w = (760.0 * scale).round() as u32;
                        let min_h = (520.0 * scale).round() as u32;
                        if sz.width >= min_w && sz.height >= min_h {
                            let seq = win_write_seq.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                            let seq_ref = win_write_seq.clone();
                            let lock_ref = win_write_lock.clone();
                            let data_dir = svc.boot.data_dir.clone();
                            let width = sz.width;
                            let height = sz.height;
                            let x = pos.x;
                            let y = pos.y;
                            let is_closing = matches!(event, tauri::WindowEvent::CloseRequested { .. });
                            let write_fn = move || {
                                let _guard = lock_ref.lock();
                                if seq_ref.load(std::sync::atomic::Ordering::SeqCst) != seq {
                                    return;
                                }
                                let state_path = data_dir.join("window_state.json");
                                let tmp_path = data_dir.join(format!("window_state.{}.tmp", uuid::Uuid::new_v4()));
                                let json = serde_json::json!({
                                    "width": width,
                                    "height": height,
                                    "x": x,
                                    "y": y
                                });
                                if let Ok(bytes) = serde_json::to_vec(&json) {
                                    if std::fs::write(&tmp_path, bytes).is_ok() {
                                        let _ = std::fs::rename(&tmp_path, &state_path);
                                    }
                                }
                            };
                            if is_closing {
                                write_fn();
                            } else {
                                tauri::async_runtime::spawn_blocking(write_fn);
                            }
                        }
                    }
                }
            }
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
            ipc::get_search_page,
            ipc::record_topic_access,
            ipc::register_import_paths,
            ipc::release_import_handles,
            ipc::start_import,
            ipc::get_task_snapshot,
            ipc::resolve_duplicate,
            ipc::submit_pdf_password,
            ipc::retry_import_job,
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
            ipc::load_content_draft,
            ipc::load_content_editor_draft,
            ipc::editor_source_blocks,
            ipc::validate_editor_source_selection,
            ipc::save_content_draft,
            ipc::publish_content_revision,
            ipc::detach_source,
            ipc::resolve_review_issue,
            ipc::render_source_page,
            ipc::export_knowledge,
            ipc::create_practice_entity,
            ipc::open_source_external,
            ipc::export_source_original,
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
