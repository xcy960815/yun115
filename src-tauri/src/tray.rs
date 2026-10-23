use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

use crate::AppCore;

const TRAY_ID: &str = "tray";

/// 创建托盘菜单（显示主窗口 / 关闭到托盘开关 / 退出）。
pub fn create_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let close_to_tray = app
        .try_state::<AppCore>()
        .and_then(|core| core.close_to_tray().ok())
        .unwrap_or(true);

    let show_item = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let close_to_tray_item = CheckMenuItem::with_id(
        app,
        "close_to_tray",
        "关闭时最小化到托盘",
        true,
        close_to_tray,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    Menu::with_items(app, &[&show_item, &close_to_tray_item, &quit_item])
}

/// 按当前设置刷新托盘菜单勾选状态。
pub fn update_tray_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = create_tray_menu(app) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

/// 显示并聚焦主窗口。
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// 切换主窗口显示/隐藏。
pub fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        if visible {
            let _ = window.hide();
        } else {
            show_main_window(app);
        }
    }
}

fn toggle_close_to_tray(app: &AppHandle) {
    let Some(core) = app.try_state::<AppCore>() else {
        return;
    };
    let Ok(current) = core.close_to_tray() else {
        return;
    };
    if core.set_close_to_tray(!current).is_ok() {
        update_tray_menu(app);
    }
}

/// 在 setup 中创建系统托盘并绑定菜单与点击事件。
pub fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let menu = create_tray_menu(app.handle())?;
    let icon = app
        .default_window_icon()
        .cloned()
        .expect("缺少应用图标，无法创建系统托盘");

    let _tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .icon(icon)
        .tooltip("Yun115")
        .show_menu_on_left_click(false)
        .on_menu_event(|app: &AppHandle, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "close_to_tray" => toggle_close_to_tray(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 仅在左键抬起时切换，避免按下+抬起各触发一次。
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}
