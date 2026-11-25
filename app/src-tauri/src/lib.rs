pub mod app_services;
pub mod domain;
pub mod infra;
mod menu;

use app_services::bootstrap::AppBootstrap;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Clone, Serialize)]
pub struct NativePermissionStatus {
    pub status: String,
    pub available: bool,
}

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
fn get_notification_permission_status() -> NativePermissionStatus {
    // UI-only pass: report explicit unavailable/not_determined status instead of faking OS grant
    NativePermissionStatus {
        status: "not_determined".to_string(),
        available: false,
    }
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
            let bootstrap = AppBootstrap::start(&data_dir, &cache_dir)
                .map_err(|e| format!("bootstrap failed ({}): {}", e.code, e.message_key))?;
            app.manage(bootstrap);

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
            get_notification_permission_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running Knowledge desktop shell");
}
