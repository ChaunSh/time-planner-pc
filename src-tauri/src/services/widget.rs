#[cfg(desktop)]
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetOptions {
    pub always_on_top: bool,
    pub locked: bool,
    pub compact: bool,
    pub auto_hide_fullscreen: bool,
}

#[cfg(desktop)]
#[derive(Default)]
struct VisibilityState { wanted: bool, auto_hidden: bool, enabled: bool }
#[cfg(desktop)]
static VISIBILITY: std::sync::OnceLock<std::sync::Mutex<VisibilityState>> = std::sync::OnceLock::new();
#[cfg(desktop)]
fn visibility() -> &'static std::sync::Mutex<VisibilityState> {
    VISIBILITY.get_or_init(|| std::sync::Mutex::new(VisibilityState::default()))
}

#[cfg(target_os = "windows")]
fn external_fullscreen() -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" { fn SHQueryUserNotificationState(state: *mut i32) -> i32; }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() { return false; }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == std::process::id() { return false; }
        let mut state = 0;
        SHQueryUserNotificationState(&mut state) == 0 && matches!(state, 2 | 3)
    }
}
#[cfg(all(desktop, not(target_os = "windows")))]
fn external_fullscreen() -> bool { false }

#[cfg(desktop)]
#[derive(Debug, PartialEq)]
enum VisibilityAction { Hide, Show, Clear, None }
#[cfg(desktop)]
fn visibility_action(state: &VisibilityState, fullscreen: bool, visible: bool) -> VisibilityAction {
    if state.enabled && state.wanted && fullscreen {
        if !state.auto_hidden && visible { VisibilityAction::Hide } else { VisibilityAction::None }
    } else if state.auto_hidden {
        if state.wanted { VisibilityAction::Show } else { VisibilityAction::Clear }
    } else { VisibilityAction::None }
}

#[cfg(desktop)]
fn start_fullscreen_watcher(window: tauri::WebviewWindow) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(750));
        let Ok(mut state) = visibility().lock() else { continue; };
        match visibility_action(&state, external_fullscreen(), window.is_visible().unwrap_or(false)) {
            VisibilityAction::Hide => if window.hide().is_ok() { state.auto_hidden = true; },
            VisibilityAction::Show => if window.show().is_ok() { state.auto_hidden = false; },
            VisibilityAction::Clear => state.auto_hidden = false,
            VisibilityAction::None => (),
        }
    });
}

#[cfg(desktop)]
fn option(db: &Database, key: &str, default: bool) -> Result<bool, String> {
    Ok(db.get_setting(key)?.map(|v| v == "true").unwrap_or(default))
}

#[cfg(desktop)]
pub fn options(app: &AppHandle) -> Result<WidgetOptions, String> {
    let db = app.state::<Database>();
    Ok(WidgetOptions { always_on_top: option(&db, "widget_top", true)?,
        locked: option(&db, "widget_locked", false)?, compact: option(&db, "widget_compact", false)?,
        auto_hide_fullscreen: option(&db, "widget_auto_hide_fullscreen", false)? })
}

#[cfg(desktop)]
pub fn set_options(app: &AppHandle, value: WidgetOptions) -> Result<WidgetOptions, String> {
    let window = app.get_webview_window(WIDGET_LABEL).ok_or("Widget is not open")?;
    window.set_always_on_top(value.always_on_top).map_err(|e| format!("Cannot change widget stacking: {e}"))?;
    window.set_size(LogicalSize::new(360.0, if value.compact { 220.0 } else { 404.0 }))
        .map_err(|e| format!("Cannot resize widget: {e}"))?;
    let db = app.state::<Database>();
    db.set_setting("widget_top", &value.always_on_top.to_string())?;
    db.set_setting("widget_locked", &value.locked.to_string())?;
    db.set_setting("widget_compact", &value.compact.to_string())?;
    db.set_setting("widget_auto_hide_fullscreen", &value.auto_hide_fullscreen.to_string())?;
    if let Ok(mut state) = visibility().lock() { state.enabled = value.auto_hide_fullscreen; }
    Ok(value)
}

#[cfg(desktop)]
pub fn click_through(app: &AppHandle) -> Result<bool, String> {
    option(&app.state::<Database>(), "widget_click_through", false)
}

#[cfg(desktop)]
pub fn set_click_through(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let previous = click_through(app)?;
    let window = app.get_webview_window(WIDGET_LABEL);
    if let Some(window) = &window {
        window.set_ignore_cursor_events(enabled)
            .map_err(|e| format!("Cannot change widget click-through: {e}"))?;
    }
    if let Err(error) = app.state::<Database>().set_setting("widget_click_through", &enabled.to_string()) {
        if let Some(window) = window { let _ = window.set_ignore_cursor_events(previous); }
        return Err(error);
    }
    Ok(enabled)
}

#[cfg(mobile)]
pub fn options(_: &tauri::AppHandle) -> Result<WidgetOptions, String> { Err("Windows only".into()) }
#[cfg(mobile)]
pub fn set_options(_: &tauri::AppHandle, _: WidgetOptions) -> Result<WidgetOptions, String> { Err("Windows only".into()) }
#[cfg(mobile)]
pub fn click_through(_: &tauri::AppHandle) -> Result<bool, String> { Err("Windows only".into()) }
#[cfg(mobile)]
pub fn set_click_through(_: &tauri::AppHandle, _: bool) -> Result<bool, String> { Err("Windows only".into()) }

// A visible portion of the header must remain reachable on any monitor.
#[cfg(desktop)]
fn reachable(x: i32, y: i32, monitors: &[(i32, i32, u32, u32)]) -> bool {
    monitors.iter().any(|&(mx, my, w, h)| {
        let (x, y, mx, my) = (x as i64, y as i64, mx as i64, my as i64);
        x + 80 <= mx + w as i64 && x + 280 >= mx && y >= my && y + 40 <= my + h as i64
    })
}

#[cfg(desktop)]
fn ensure_visible(window: &tauri::WebviewWindow) {
    let Ok(position) = window.outer_position() else { return; };
    let Ok(monitors) = window.available_monitors() else { return; };
    let bounds: Vec<_> = monitors.iter().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect();
    if !bounds.is_empty() && !reachable(position.x, position.y, &bounds) {
        let _ = window.center();
    }
}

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
        if let Ok(mut state) = visibility().lock() { state.wanted = true; state.auto_hidden = false; }
        ensure_visible(&window);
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
    let preferences = options(app)?;
    if let Ok(mut state) = visibility().lock() {
        state.wanted = true; state.auto_hidden = false; state.enabled = preferences.auto_hide_fullscreen;
    }

    let window = WebviewWindowBuilder::new(
        app,
        WIDGET_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("Course Planner Widget")
    .inner_size(360.0, if preferences.compact { 220.0 } else { 404.0 })
    .min_inner_size(320.0, 180.0)
    .decorations(false)
    .transparent(true)
    .resizable(false)
    .always_on_top(preferences.always_on_top)
    .skip_taskbar(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|error| format!("Cannot create desktop widget: {error}"))?;

    window.set_ignore_cursor_events(click_through(app)?)
        .map_err(|e| format!("Cannot apply widget click-through: {e}"))?;

    if let (Some(x), Some(y)) = (x, y) {
        let monitors: Vec<_> = window.available_monitors().unwrap_or_default().iter().map(|m| {
            (m.position().x, m.position().y, m.size().width, m.size().height)
        }).collect();
        if monitors.is_empty() || reachable(x, y, &monitors) {
            let _ = window.set_position(PhysicalPosition::new(x, y));
        } else { let _ = window.center(); }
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
    start_fullscreen_watcher(window);
    Ok(true)
}

#[cfg(all(test, desktop))]
mod tests {
    use super::{reachable, visibility_action, VisibilityAction, VisibilityState};
    #[test]
    fn restored_position_must_have_a_reachable_header() {
        let monitors = [(0, 0, 1920, 1080), (-1280, 0, 1280, 1024)];
        assert!(reachable(-1200, 20, &monitors));
        assert!(reachable(1800, 20, &monitors));
        assert!(!reachable(5000, 20, &monitors));
        assert!(!reachable(20, 1070, &monitors));
        assert!(!reachable(i32::MAX, i32::MAX, &monitors));
    }
    #[test]
    fn auto_hide_respects_user_intent() {
        let mut state = VisibilityState { wanted: true, auto_hidden: false, enabled: true };
        assert_eq!(visibility_action(&state, true, true), VisibilityAction::Hide);
        state.auto_hidden = true;
        assert_eq!(visibility_action(&state, false, false), VisibilityAction::Show);
        state.wanted = false;
        assert_eq!(visibility_action(&state, false, false), VisibilityAction::Clear);
        state.auto_hidden = false;
        assert_eq!(visibility_action(&state, false, false), VisibilityAction::None);
        state.wanted = true;
        state.enabled = false;
        assert_eq!(visibility_action(&state, true, true), VisibilityAction::None);
    }
}

#[cfg(desktop)]
pub fn hide(app: &AppHandle) -> Result<bool, String> {
    if let Ok(mut state) = visibility().lock() { state.wanted = false; state.auto_hidden = false; }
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
        let wanted = visibility().lock().map(|state| state.wanted).unwrap_or_else(|_| window.is_visible().unwrap_or(false));
        if wanted {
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
