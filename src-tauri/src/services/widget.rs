#[cfg(desktop)]
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent};

#[cfg(desktop)]
use crate::database::Database;

const WIDGET_LABEL: &str = "widget";

#[cfg(desktop)]
fn parse_position(value: Option<String>) -> Option<i32> {
    value.and_then(|value| value.parse::<i32>().ok())
}

#[cfg(desktop)]
pub fn show(app: &AppHandle) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        window
            .show()
            .map_err(|error| format!("Cannot show desktop widget: {error}"))?;
        window
            .set_focus()
            .map_err(|error| format!("Cannot focus desktop widget: {error}"))?;
        return Ok(true);
    }

    let db = app.state::<Database>();
    let x = parse_position(db.get_setting("widget_x")?);
    let y = parse_position(db.get_setting("widget_y")?);

    let window = WebviewWindowBuilder::new(
        app,
        WIDGET_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("Course Planner Widget")
    .inner_size(360.0, 404.0)
    .min_inner_size(320.0, 340.0)
    .decorations(false)
    .transparent(true)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|error| format!("Cannot create desktop widget: {error}"))?;

    if let (Some(x), Some(y)) = (x, y) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }

    let app_handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Moved(position) = event {
            if let Some(db) = app_handle.try_state::<Database>() {
                let _ = db.set_setting("widget_x", &position.x.to_string());
                let _ = db.set_setting("widget_y", &position.y.to_string());
            }
        }
    });

    window
        .show()
        .map_err(|error| format!("Cannot show desktop widget: {error}"))?;
    Ok(true)
}

#[cfg(desktop)]
pub fn hide(app: &AppHandle) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        window
            .hide()
            .map_err(|error| format!("Cannot hide desktop widget: {error}"))?;
    }
    Ok(false)
}

#[cfg(desktop)]
pub fn toggle(app: &AppHandle) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        if window.is_visible().unwrap_or(false) {
            return hide(app);
        }
        return show(app);
    }
    show(app)
}

#[cfg(desktop)]
pub fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WIDGET_LABEL)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

#[cfg(desktop)]
pub fn open_main(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window
            .show()
            .map_err(|error| format!("Cannot show main window: {error}"))?;
        window
            .set_focus()
            .map_err(|error| format!("Cannot focus main window: {error}"))?;
    }
    Ok(())
}

#[cfg(mobile)]
pub fn show(_app: &tauri::AppHandle) -> Result<bool, String> {
    Err("The desktop widget is available on Windows only".to_string())
}

#[cfg(mobile)]
pub fn hide(_app: &tauri::AppHandle) -> Result<bool, String> {
    Ok(false)
}

#[cfg(mobile)]
pub fn toggle(_app: &tauri::AppHandle) -> Result<bool, String> {
    Err("The desktop widget is available on Windows only".to_string())
}

#[cfg(mobile)]
pub fn is_visible(_app: &tauri::AppHandle) -> bool {
    false
}

#[cfg(mobile)]
pub fn open_main(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}
