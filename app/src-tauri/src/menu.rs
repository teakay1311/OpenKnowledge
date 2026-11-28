use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub const MENU_EVENT_NAME: &str = "knowledge://menu-action";

pub fn build_app_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    // 1. Knowledge menu (App menu)
    let about_meta = AboutMetadata {
        name: Some("Knowledge".into()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        copyright: Some("© 2026 Knowledge. Offline-first personal learning.".into()),
        ..Default::default()
    };
    let settings_item = MenuItem::with_id(app, "app.settings", "Cài đặt…", true, Some("CmdOrCtrl+,"))?;
    let knowledge_menu = Submenu::with_items(
        app,
        "Knowledge",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("Giới thiệu Knowledge"), Some(about_meta))?,
            &PredefinedMenuItem::separator(app)?,
            &settings_item,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some("Ẩn Knowledge"))?,
            &PredefinedMenuItem::hide_others(app, Some("Ẩn các ứng dụng khác"))?,
            &PredefinedMenuItem::show_all(app, Some("Hiện tất cả"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some("Thoát Knowledge"))?,
        ],
    )?;

    // 2. File menu (customizable shortcuts are handled by frontend so overrides work cleanly)
    let file_new_topic = MenuItem::with_id(app, "file.new_topic", "Tạo chủ đề mới", true, None::<&str>)?;
    let file_import = MenuItem::with_id(app, "file.import", "Nhập tài liệu…", true, None::<&str>)?;
    let file_save = MenuItem::with_id(app, "file.save", "Lưu bản nháp", true, Some("CmdOrCtrl+S"))?;
    let file_export = MenuItem::with_id(app, "file.export", "Xuất kiến thức…", true, None::<&str>)?;
    let file_backup = MenuItem::with_id(app, "file.backup", "Sao lưu dữ liệu…", true, None::<&str>)?;
    let file_restore = MenuItem::with_id(app, "file.restore", "Khôi phục dữ liệu…", true, None::<&str>)?;
    let file_menu = Submenu::with_items(
        app,
        "Tệp",
        true,
        &[
            &file_new_topic,
            &file_import,
            &PredefinedMenuItem::separator(app)?,
            &file_save,
            &file_export,
            &PredefinedMenuItem::separator(app)?,
            &file_backup,
            &file_restore,
        ],
    )?;

    // 3. Edit menu
    let edit_find = MenuItem::with_id(app, "edit.find", "Tìm kiếm", true, Some("CmdOrCtrl+F"))?;
    let edit_menu = Submenu::with_items(
        app,
        "Sửa",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("Hoàn tác"))?,
            &PredefinedMenuItem::redo(app, Some("Làm lại"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some("Cắt"))?,
            &PredefinedMenuItem::copy(app, Some("Sao chép"))?,
            &PredefinedMenuItem::paste(app, Some("Dán"))?,
            &PredefinedMenuItem::select_all(app, Some("Chọn tất cả"))?,
            &PredefinedMenuItem::separator(app)?,
            &edit_find,
        ],
    )?;

    // 4. View menu (customizable navigation/sidebar shortcuts handled by frontend)
    let view_dashboard = MenuItem::with_id(app, "view.dashboard", "Tổng quan", true, None::<&str>)?;
    let view_library = MenuItem::with_id(app, "view.library", "Thư viện", true, None::<&str>)?;
    let view_learning = MenuItem::with_id(app, "view.learning", "Học tập", true, None::<&str>)?;
    let view_toggle_sidebar = MenuItem::with_id(app, "view.toggle_sidebar", "Hiện/ẩn thanh bên", true, None::<&str>)?;
    let view_zoom_in = MenuItem::with_id(app, "view.zoom_in", "Phóng to", true, Some("CmdOrCtrl+="))?;
    let view_zoom_out = MenuItem::with_id(app, "view.zoom_out", "Thu nhỏ", true, Some("CmdOrCtrl+-"))?;
    let view_zoom_reset = MenuItem::with_id(app, "view.zoom_reset", "Khôi phục kích thước", true, Some("CmdOrCtrl+0"))?;
    let view_ui_100 = MenuItem::with_id(app, "view.ui_scale_100", "Khôi phục giao diện 100%", true, None::<&str>)?;
    let view_focus = MenuItem::with_id(app, "view.focus_mode", "Chế độ tập trung", true, None::<&str>)?;
    let view_menu = Submenu::with_items(
        app,
        "Hiển thị",
        true,
        &[
            &view_dashboard,
            &view_library,
            &view_learning,
            &PredefinedMenuItem::separator(app)?,
            &view_toggle_sidebar,
            &view_focus,
            &PredefinedMenuItem::separator(app)?,
            &view_zoom_in,
            &view_zoom_out,
            &view_zoom_reset,
            &view_ui_100,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, Some("Toàn màn hình"))?,
        ],
    )?;

    // 5. Window menu
    let win_main = MenuItem::with_id(app, "window.main", "Cửa sổ chính", true, None::<&str>)?;
    let win_settings = MenuItem::with_id(app, "window.settings", "Cài đặt", true, None::<&str>)?;
    let window_menu = Submenu::with_items(
        app,
        "Cửa sổ",
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some("Thu nhỏ"))?,
            &PredefinedMenuItem::close_window(app, Some("Đóng cửa sổ"))?,
            &PredefinedMenuItem::separator(app)?,
            &win_main,
            &win_settings,
        ],
    )?;

    // 6. Help menu
    let help_guide = MenuItem::with_id(app, "help.offline_guide", "Hướng dẫn sử dụng (Offline)", true, None::<&str>)?;
    let help_shortcuts = MenuItem::with_id(app, "help.shortcuts", "Danh sách phím tắt", true, None::<&str>)?;
    let help_licenses = MenuItem::with_id(app, "help.licenses", "Giấy phép mã nguồn mở", true, None::<&str>)?;
    let help_menu = Submenu::with_items(
        app,
        "Trợ giúp",
        true,
        &[&help_guide, &help_shortcuts, &help_licenses],
    )?;

    Menu::with_items(
        app,
        &[
            &knowledge_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &window_menu,
            &help_menu,
        ],
    )
}

pub fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, menu_id: &str) {
    match menu_id {
        "app.settings" | "window.settings" => {
            let _ = crate::open_settings_window_inner(app, None);
        }
        "help.shortcuts" => {
            let _ = crate::open_settings_window_inner(app, Some("general:shortcuts".to_string()));
        }
        "window.main" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
        action => {
            if let Some(win) = app.get_webview_window("main") {
                let is_accel_action = matches!(
                    action,
                    "edit.find" | "file.save" | "view.zoom_in" | "view.zoom_out" | "view.zoom_reset"
                );
                if is_accel_action {
                    if win.is_focused().unwrap_or(false) {
                        let _ = win.emit(MENU_EVENT_NAME, action.to_string());
                    }
                } else {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                    let _ = win.emit(MENU_EVENT_NAME, action.to_string());
                }
            }
        }
    }
}
