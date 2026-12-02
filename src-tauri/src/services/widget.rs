use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::database::Database;

const WIDGET_LABEL: &str = "widget";
const FULLSCREEN_POLL_INTERVAL: Duration = Duration::from_millis(750);
const POSITION_DEBOUNCE_DELAY: Duration = Duration::from_millis(400);
const WIDGET_WIDTH: f64 = 396.0;
const WIDGET_HEIGHT_NORMAL: f64 = 504.0;
const WIDGET_HEIGHT_COMPACT: f64 = 236.0;
/// Outer physical padding (in logical pixels) outside the window frame.
/// Combined with the 18px logical shadow margin inside `.widget-shell`, this
/// leaves a balanced 24px visual breathing margin from monitor edges & taskbar.
const CORNER_OUTER_PAD_LOGICAL: f64 = 6.0;

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetMonitorInfo {
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub is_primary: bool,
    pub is_current: bool,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetOptions {
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default)]
    pub layer: String,
    pub locked: bool,
    pub compact: bool,
    pub auto_hide_fullscreen: bool,
}

fn normalize_layer(raw: Option<&str>, fallback_top: bool) -> String {
    match raw.map(str::trim) {
        Some("desktop") => "desktop".to_string(),
        Some("normal") => "normal".to_string(),
        Some("top") => "top".to_string(),
        _ => if fallback_top { "top" } else { "normal" }.to_string(),
    }
}

fn normalize_options(mut value: WidgetOptions) -> WidgetOptions {
    let layer = normalize_layer(
        if value.layer.trim().is_empty() {
            None
        } else {
            Some(value.layer.as_str())
        },
        value.always_on_top,
    );
    value.always_on_top = layer == "top";
    value.layer = layer;
    value
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetTodoConfig {
    pub mode: String,
    pub auto_days: i64,
    pub pinned_ids: Vec<String>,
    pub sync_content: bool,
}

fn normalize_todo_config(mut config: WidgetTodoConfig) -> WidgetTodoConfig {
    if !matches!(config.mode.as_str(), "auto" | "manual" | "hybrid") {
        config.mode = "hybrid".to_string();
    }
    config.auto_days = config.auto_days.clamp(1, 60);
    let mut seen = std::collections::HashSet::new();
    let mut normalized_pins = Vec::with_capacity(config.pinned_ids.len().min(200));
    for id in config.pinned_ids {
        let trimmed = id.trim();
        if !trimmed.is_empty() && trimmed.len() <= 128 && seen.insert(trimmed.to_string()) {
            normalized_pins.push(trimmed.to_string());
            if normalized_pins.len() >= 200 {
                break;
            }
        }
    }
    config.pinned_ids = normalized_pins;
    config
}

#[derive(Clone, Default)]
struct VisibilityState {
    wanted: bool,
    auto_hidden: bool,
    enabled: bool,
    closed: bool,
}

struct VisibilityMonitor {
    state: Mutex<VisibilityState>,
    changed: Condvar,
}

impl Default for VisibilityMonitor {
    fn default() -> Self {
        Self {
            state: Mutex::new(VisibilityState::default()),
            changed: Condvar::new(),
        }
    }
}

static VISIBILITY: OnceLock<VisibilityMonitor> = OnceLock::new();
static WATCHER_RUNNING: AtomicBool = AtomicBool::new(false);
static PENDING_POSITION: OnceLock<Mutex<Option<(i32, i32)>>> = OnceLock::new();
static POSITION_GENERATION: AtomicU64 = AtomicU64::new(0);

fn monitor() -> &'static VisibilityMonitor {
    VISIBILITY.get_or_init(VisibilityMonitor::default)
}

fn pending_position() -> &'static Mutex<Option<(i32, i32)>> {
    PENDING_POSITION.get_or_init(|| Mutex::new(None))
}

fn update_visibility(update: impl FnOnce(&mut VisibilityState)) {
    let mon = monitor();
    if let Ok(mut state) = mon.state.lock() {
        update(&mut state);
        mon.changed.notify_all();
    }
}

fn flush_pending_position(app: &AppHandle) {
    let position = pending_position().lock().ok().and_then(|mut guard| guard.take());
    if let (Some((x, y)), Some(db)) = (position, app.try_state::<Database>()) {
        let xs = x.to_string();
        let ys = y.to_string();
        let _ = db.set_settings(&[("widget_x", &xs), ("widget_y", &ys)]);
    }
}

fn schedule_position_save(app: AppHandle, x: i32, y: i32) {
    if let Ok(mut guard) = pending_position().lock() {
        *guard = Some((x, y));
    }
    let generation = POSITION_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(POSITION_DEBOUNCE_DELAY).await;
        if POSITION_GENERATION.load(Ordering::Acquire) != generation {
            return;
        }
        let _ = tauri::async_runtime::spawn_blocking(move || flush_pending_position(&app)).await;
    });
}

fn external_fullscreen() -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == std::process::id() {
            return false;
        }
        let mut state = 0;
        SHQueryUserNotificationState(&mut state) == 0 && matches!(state, 2 | 3)
    }
}

#[derive(Debug, PartialEq)]
enum VisibilityAction {
    Hide,
    Show,
    Clear,
    None,
}

fn visibility_action(state: &VisibilityState, fullscreen: bool, visible: bool) -> VisibilityAction {
    if state.enabled && state.wanted && fullscreen {
        if !state.auto_hidden && visible {
            VisibilityAction::Hide
        } else {
            VisibilityAction::None
        }
    } else if state.auto_hidden {
        if state.wanted {
            VisibilityAction::Show
        } else {
            VisibilityAction::Clear
        }
    } else {
        VisibilityAction::None
    }
}

fn watcher_needs_polling(state: &VisibilityState) -> bool {
    state.auto_hidden || (state.enabled && state.wanted)
}

fn start_fullscreen_watcher(window: tauri::WebviewWindow) {
    if WATCHER_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        monitor().changed.notify_all();
        return;
    }
    std::thread::spawn(move || {
        struct WatcherReset;
        impl Drop for WatcherReset {
            fn drop(&mut self) {
                WATCHER_RUNNING.store(false, Ordering::Release);
            }
        }
        let _reset = WatcherReset;
        let mon = monitor();

        loop {
            let snapshot = {
                let Ok(mut state) = mon.state.lock() else {
                    return;
                };
                while !state.closed && !watcher_needs_polling(&state) {
                    let Ok(guard) = mon.changed.wait(state) else {
                        return;
                    };
                    state = guard;
                }
                if state.closed {
                    return;
                }
                let Ok((guard, _)) = mon.changed.wait_timeout(state, FULLSCREEN_POLL_INTERVAL) else {
                    return;
                };
                state = guard;
                if state.closed {
                    return;
                }
                if !watcher_needs_polling(&state) {
                    continue;
                }
                state.clone()
            };

            // Perform Win32 and Tauri window calls outside the mutex to prevent
            // AB-BA deadlocks with the UI thread.
            let Ok(visible) = window.is_visible() else {
                return;
            };
            let fullscreen = if snapshot.enabled && snapshot.wanted {
                external_fullscreen()
            } else {
                false
            };

            match visibility_action(&snapshot, fullscreen, visible) {
                VisibilityAction::Hide => {
                    if window.hide().is_ok() {
                        update_visibility(|state| {
                            if state.enabled && state.wanted {
                                state.auto_hidden = true;
                            }
                        });
                    }
                }
                VisibilityAction::Show => {
                    if window.show().is_ok() {
                        update_visibility(|state| state.auto_hidden = false);
                    }
                }
                VisibilityAction::Clear => {
                    update_visibility(|state| state.auto_hidden = false);
                }
                VisibilityAction::None => (),
            }
        }
    });
}

fn option(db: &Database, key: &str, default: bool) -> Result<bool, String> {
    Ok(db.get_setting(key)?.map(|v| v == "true").unwrap_or(default))
}

fn find_desktop_owner_hwnd() -> *mut std::ffi::c_void {
    use std::ffi::c_void;
    use std::ptr::null_mut;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn FindWindowExW(
            parent: *mut c_void,
            child_after: *mut c_void,
            class_name: *const u16,
            window_name: *const u16,
        ) -> *mut c_void;
    }
    let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let progman_cls = to_wide("Progman");
    let defview_cls = to_wide("SHELLDLL_DefView");
    let workerw_cls = to_wide("WorkerW");
    unsafe {
        let progman = FindWindowW(progman_cls.as_ptr(), std::ptr::null());
        if !progman.is_null() {
            let defview = FindWindowExW(progman, null_mut(), defview_cls.as_ptr(), std::ptr::null());
            if !defview.is_null() {
                return progman;
            }
        }
        let mut worker = FindWindowExW(null_mut(), null_mut(), workerw_cls.as_ptr(), std::ptr::null());
        while !worker.is_null() {
            let defview = FindWindowExW(worker, null_mut(), defview_cls.as_ptr(), std::ptr::null());
            if !defview.is_null() {
                return worker;
            }
            worker = FindWindowExW(null_mut(), worker, workerw_cls.as_ptr(), std::ptr::null());
        }
        progman
    }
}

fn set_win32_owner_and_zorder(hwnd: *mut std::ffi::c_void, layer: &str) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
        fn SetWindowPos(
            hwnd: *mut c_void,
            insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }
    const GWLP_HWNDPARENT: i32 = -8;
    const HWND_TOP: *mut c_void = std::ptr::null_mut();
    const HWND_BOTTOM: *mut c_void = 1usize as *mut c_void;
    const HWND_TOPMOST: *mut c_void = (-1isize) as *mut c_void;
    const HWND_NOTOPMOST: *mut c_void = (-2isize) as *mut c_void;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const FLAGS: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;

    unsafe {
        match layer {
            "desktop" => {
                let owner = find_desktop_owner_hwnd();
                if !owner.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner as isize);
                }
                SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, FLAGS);
            }
            "top" => {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, FLAGS);
            }
            _ => {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
                SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, FLAGS);
                SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, FLAGS);
            }
        }
    }
}

fn apply_window_layer(window: &tauri::WebviewWindow, layer: &str) -> Result<(), String> {
    match layer {
        "desktop" => {
            window
                .set_always_on_top(false)
                .map_err(|e| format!("Cannot change widget stacking: {e}"))?;
            window
                .set_always_on_bottom(true)
                .map_err(|e| format!("Cannot pin widget to desktop layer: {e}"))?;
        }
        "top" => {
            window
                .set_always_on_bottom(false)
                .map_err(|e| format!("Cannot change widget stacking: {e}"))?;
            window
                .set_always_on_top(true)
                .map_err(|e| format!("Cannot pin widget on top: {e}"))?;
        }
        _ => {
            window
                .set_always_on_bottom(false)
                .map_err(|e| format!("Cannot change widget stacking: {e}"))?;
            window
                .set_always_on_top(false)
                .map_err(|e| format!("Cannot change widget stacking: {e}"))?;
        }
    }
    if let Ok(hwnd) = window.hwnd() {
        set_win32_owner_and_zorder(hwnd.0, layer);
    }
    Ok(())
}

pub fn options(app: &AppHandle) -> Result<WidgetOptions, String> {
    let db = app.state::<Database>();
    let values = db.get_settings(&[
        "widget_top",
        "widget_layer",
        "widget_locked",
        "widget_compact",
        "widget_auto_hide_fullscreen",
    ])?;
    let flag = |key: &str, default: bool| {
        values
            .get(key)
            .map(|value| value == "true")
            .unwrap_or(default)
    };
    let legacy_top = flag("widget_top", true);
    let layer = normalize_layer(values.get("widget_layer").map(String::as_str), legacy_top);
    Ok(WidgetOptions {
        always_on_top: layer == "top",
        layer,
        locked: flag("widget_locked", false),
        compact: flag("widget_compact", false),
        auto_hide_fullscreen: flag("widget_auto_hide_fullscreen", false),
    })
}

pub fn set_options(app: &AppHandle, value: WidgetOptions) -> Result<WidgetOptions, String> {
    let value = normalize_options(value);
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        apply_window_layer(&window, &value.layer)?;
        let target_height = if value.compact {
            WIDGET_HEIGHT_COMPACT
        } else {
            WIDGET_HEIGHT_NORMAL
        };
        window
            .set_size(LogicalSize::new(WIDGET_WIDTH, target_height))
            .map_err(|e| format!("Cannot resize widget: {e}"))?;
        clamp_window_into_work_area(app, &window);
    }
    let db = app.state::<Database>();
    let top = value.always_on_top.to_string();
    let locked = value.locked.to_string();
    let compact = value.compact.to_string();
    let auto_hide = value.auto_hide_fullscreen.to_string();
    db.set_settings(&[
        ("widget_top", &top),
        ("widget_layer", &value.layer),
        ("widget_locked", &locked),
        ("widget_compact", &compact),
        ("widget_auto_hide_fullscreen", &auto_hide),
    ])?;
    update_visibility(|state| state.enabled = value.auto_hide_fullscreen);
    let _ = app.emit("widget-options-updated", &value);
    Ok(value)
}

fn compute_corner_position(
    work_x: i32,
    work_y: i32,
    work_w: u32,
    work_h: u32,
    win_w: u32,
    win_h: u32,
    pad: i32,
    corner: &str,
) -> Result<(i32, i32), String> {
    let min_x = work_x.saturating_add(pad);
    let max_x = work_x
        .saturating_add(work_w as i32)
        .saturating_sub(win_w as i32)
        .saturating_sub(pad)
        .max(min_x);
    let min_y = work_y.saturating_add(pad);
    let max_y = work_y
        .saturating_add(work_h as i32)
        .saturating_sub(win_h as i32)
        .saturating_sub(pad)
        .max(min_y);
    match corner {
        "top-left" => Ok((min_x, min_y)),
        "top-right" => Ok((max_x, min_y)),
        "bottom-left" => Ok((min_x, max_y)),
        "bottom-right" => Ok((max_x, max_y)),
        _ => Err("Unknown widget corner".to_string()),
    }
}

fn clamp_position_to_work_area(
    x: i32,
    y: i32,
    work_x: i32,
    work_y: i32,
    work_w: u32,
    work_h: u32,
    win_w: u32,
    win_h: u32,
    pad: i32,
) -> (i32, i32) {
    let min_x = work_x.saturating_add(pad);
    let max_x = work_x
        .saturating_add(work_w as i32)
        .saturating_sub(win_w as i32)
        .saturating_sub(pad)
        .max(min_x);
    let min_y = work_y.saturating_add(pad);
    let max_y = work_y
        .saturating_add(work_h as i32)
        .saturating_sub(win_h as i32)
        .saturating_sub(pad)
        .max(min_y);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

fn persist_position_now(app: &AppHandle, x: i32, y: i32) {
    POSITION_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut pending) = pending_position().lock() {
        *pending = None;
    }
    let _ = app
        .state::<Database>()
        .set_settings(&[("widget_x", &x.to_string()), ("widget_y", &y.to_string())]);
}

fn clamp_window_into_work_area(app: &AppHandle, window: &tauri::WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let Ok(pos) = window.outer_position() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let work = monitor.work_area();
    let pad = (CORNER_OUTER_PAD_LOGICAL * monitor.scale_factor().max(0.5)).round() as i32;
    let (nx, ny) = clamp_position_to_work_area(
        pos.x,
        pos.y,
        work.position.x,
        work.position.y,
        work.size.width,
        work.size.height,
        size.width,
        size.height,
        pad,
    );
    if nx != pos.x || ny != pos.y {
        if window.set_position(PhysicalPosition::new(nx, ny)).is_ok() {
            persist_position_now(app, nx, ny);
        }
    }
}

fn monitor_key(monitor: &tauri::Monitor) -> (i32, i32, u32, u32) {
    (
        monitor.position().x,
        monitor.position().y,
        monitor.size().width,
        monitor.size().height,
    )
}

pub fn list_monitors(app: &AppHandle) -> Result<Vec<WidgetMonitorInfo>, String> {
    let host = app
        .get_webview_window(WIDGET_LABEL)
        .or_else(|| app.get_webview_window("main"))
        .ok_or("No window is available to query monitors")?;
    let monitors = host
        .available_monitors()
        .map_err(|e| format!("Cannot enumerate monitors: {e}"))?;
    let primary_key = host.primary_monitor().ok().flatten().map(|m| monitor_key(&m));
    let current_key = app
        .get_webview_window(WIDGET_LABEL)
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| monitor_key(&m))
        .or(primary_key);

    Ok(monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let key = monitor_key(&monitor);
            let raw_name = monitor
                .name()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Display {}", index + 1));
            WidgetMonitorInfo {
                index,
                name: raw_name,
                width: monitor.size().width,
                height: monitor.size().height,
                scale_factor: monitor.scale_factor(),
                is_primary: Some(key) == primary_key,
                is_current: Some(key) == current_key,
            }
        })
        .collect())
}

pub fn snap_to_corner(
    app: &AppHandle,
    corner: &str,
    monitor_index: Option<usize>,
) -> Result<(), String> {
    if !matches!(corner, "top-left" | "top-right" | "bottom-left" | "bottom-right") {
        return Err("Unknown widget corner".to_string());
    }
    if app.get_webview_window(WIDGET_LABEL).is_none() || !is_visible(app) {
        show(app)?;
    }
    let window = app
        .get_webview_window(WIDGET_LABEL)
        .ok_or("Widget is not open")?;
    let prefs = options(app)?;

    let target_monitor = if let Some(index) = monitor_index {
        window
            .available_monitors()
            .map_err(|e| format!("Cannot enumerate monitors: {e}"))?
            .into_iter()
            .nth(index)
            .ok_or("Selected monitor is no longer available")?
    } else {
        window
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| window.primary_monitor().ok().flatten())
            .or_else(|| {
                window
                    .available_monitors()
                    .ok()
                    .and_then(|mut list| if list.is_empty() { None } else { Some(list.remove(0)) })
            })
            .ok_or("No display monitor detected")?
    };

    let current_key = window.current_monitor().ok().flatten().map(|m| monitor_key(&m));
    let same_monitor = current_key == Some(monitor_key(&target_monitor));
    let target_scale = target_monitor.scale_factor().max(0.5);
    let logical_h = if prefs.compact {
        WIDGET_HEIGHT_COMPACT
    } else {
        WIDGET_HEIGHT_NORMAL
    };
    let (est_w, est_h) = if same_monitor {
        window
            .outer_size()
            .map(|s| (s.width, s.height))
            .unwrap_or((
                (WIDGET_WIDTH * target_scale).round() as u32,
                (logical_h * target_scale).round() as u32,
            ))
    } else {
        (
            (WIDGET_WIDTH * target_scale).round() as u32,
            (logical_h * target_scale).round() as u32,
        )
    };

    let work = target_monitor.work_area();
    let pad = (CORNER_OUTER_PAD_LOGICAL * target_scale).round() as i32;
    let (x1, y1) = compute_corner_position(
        work.position.x,
        work.position.y,
        work.size.width,
        work.size.height,
        est_w,
        est_h,
        pad,
        corner,
    )?;
    window
        .set_position(PhysicalPosition::new(x1, y1))
        .map_err(|e| format!("Cannot move desktop widget: {e}"))?;

    // Re-read outer_size after moving across monitors so mixed-DPI adjustments
    // still land with exact aesthetic margins on the target display.
    let mut final_pos = (x1, y1);
    if let Ok(actual) = window.outer_size() {
        if actual.width != est_w || actual.height != est_h {
            if let Ok((x2, y2)) = compute_corner_position(
                work.position.x,
                work.position.y,
                work.size.width,
                work.size.height,
                actual.width,
                actual.height,
                pad,
                corner,
            ) {
                if (x2, y2) != (x1, y1) && window.set_position(PhysicalPosition::new(x2, y2)).is_ok() {
                    final_pos = (x2, y2);
                }
            }
        }
    }
    persist_position_now(app, final_pos.0, final_pos.1);
    Ok(())
}

pub fn todo_config(app: &AppHandle) -> Result<WidgetTodoConfig, String> {
    let db = app.state::<Database>();
    let values = db.get_settings(&[
        "widget_todo_mode",
        "widget_todo_auto_days",
        "widget_todo_pinned_ids",
        "widget_sync_content",
    ])?;
    let mode = values
        .get("widget_todo_mode")
        .cloned()
        .unwrap_or_else(|| "hybrid".to_string());
    let auto_days = values
        .get("widget_todo_auto_days")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(7);
    let pinned_ids: Vec<String> = values
        .get("widget_todo_pinned_ids")
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default();
    let sync_content = values
        .get("widget_sync_content")
        .map(|v| v != "false")
        .unwrap_or(true);
    Ok(normalize_todo_config(WidgetTodoConfig {
        mode,
        auto_days,
        pinned_ids,
        sync_content,
    }))
}

pub fn set_todo_config(
    app: &AppHandle,
    config: WidgetTodoConfig,
) -> Result<WidgetTodoConfig, String> {
    let normalized = normalize_todo_config(config);
    let days_str = normalized.auto_days.to_string();
    let pinned_json = serde_json::to_string(&normalized.pinned_ids)
        .map_err(|_| "Cannot serialize widget pinned ToDos".to_string())?;
    let sync_str = normalized.sync_content.to_string();
    let db = app.state::<Database>();
    db.set_settings(&[
        ("widget_todo_mode", &normalized.mode),
        ("widget_todo_auto_days", &days_str),
        ("widget_todo_pinned_ids", &pinned_json),
        ("widget_sync_content", &sync_str),
    ])?;
    let _ = app.emit("widget-todo-config-updated", &normalized);
    Ok(normalized)
}

pub fn click_through(app: &AppHandle) -> Result<bool, String> {
    option(&app.state::<Database>(), "widget_click_through", false)
}

pub fn set_click_through(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let previous = click_through(app)?;
    let window = app.get_webview_window(WIDGET_LABEL);
    if let Some(window) = &window {
        window
            .set_ignore_cursor_events(enabled)
            .map_err(|e| format!("Cannot change widget click-through: {e}"))?;
    }
    if let Err(error) = app
        .state::<Database>()
        .set_setting("widget_click_through", &enabled.to_string())
    {
        if let Some(window) = window {
            let _ = window.set_ignore_cursor_events(previous);
        }
        return Err(error);
    }
    let _ = app.emit("widget-click-through-updated", enabled);
    Ok(enabled)
}

// A visible portion of the header must remain reachable on any monitor.
fn reachable(x: i32, y: i32, monitors: &[(i32, i32, u32, u32)]) -> bool {
    monitors.iter().any(|&(mx, my, w, h)| {
        let (x, y, mx, my) = (x as i64, y as i64, mx as i64, my as i64);
        x + 80 <= mx + w as i64 && x + 280 >= mx && y >= my && y + 40 <= my + h as i64
    })
}

fn ensure_visible(window: &tauri::WebviewWindow) {
    let Ok(position) = window.outer_position() else {
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let bounds: Vec<_> = monitors
        .iter()
        .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height))
        .collect();
    if !bounds.is_empty() && !reachable(position.x, position.y, &bounds) {
        let _ = window.center();
    }
}

fn parse_position(value: Option<String>) -> Option<i32> {
    value.and_then(|value| value.parse::<i32>().ok())
}

pub fn show(app: &AppHandle) -> Result<bool, String> {
    let preferences = options(app)?;
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        update_visibility(|state| {
            state.wanted = true;
            state.auto_hidden = false;
            state.closed = false;
        });
        ensure_visible(&window);
        let _ = apply_window_layer(&window, &preferences.layer);
        window
            .show()
            .map_err(|error| format!("Cannot show desktop widget: {error}"))?;
        if preferences.layer != "desktop" {
            let _ = window.set_focus();
        }
        start_fullscreen_watcher(window);
        let _ = app.emit("widget-visibility-updated", true);
        return Ok(true);
    }

    let db = app.state::<Database>();
    let x = parse_position(db.get_setting("widget_x")?);
    let y = parse_position(db.get_setting("widget_y")?);
    update_visibility(|state| {
        state.wanted = true;
        state.auto_hidden = false;
        state.enabled = preferences.auto_hide_fullscreen;
        state.closed = false;
    });

    let window = WebviewWindowBuilder::new(
        app,
        WIDGET_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("HKUST Scheduler Widget")
    .inner_size(
        WIDGET_WIDTH,
        if preferences.compact {
            WIDGET_HEIGHT_COMPACT
        } else {
            WIDGET_HEIGHT_NORMAL
        },
    )
    .min_inner_size(340.0, 210.0)
    .decorations(false)
    .transparent(true)
    .resizable(false)
    .always_on_top(preferences.layer == "top")
    .always_on_bottom(preferences.layer == "desktop")
    .skip_taskbar(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|error| format!("Cannot create desktop widget: {error}"))?;

    window
        .set_ignore_cursor_events(click_through(app)?)
        .map_err(|e| format!("Cannot apply widget click-through: {e}"))?;

    if let (Some(x), Some(y)) = (x, y) {
        let monitors: Vec<_> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height))
            .collect();
        if monitors.is_empty() || reachable(x, y, &monitors) {
            let _ = window.set_position(PhysicalPosition::new(x, y));
        } else {
            let _ = window.center();
        }
    }

    let app_handle = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) => {
            schedule_position_save(app_handle.clone(), position.x, position.y);
        }
        WindowEvent::Destroyed => {
            flush_pending_position(&app_handle);
            update_visibility(|state| {
                state.wanted = false;
                state.auto_hidden = false;
                state.closed = true;
            });
            let _ = app_handle.emit("widget-visibility-updated", false);
        }
        _ => {}
    });

    let _ = apply_window_layer(&window, &preferences.layer);
    window
        .show()
        .map_err(|error| format!("Cannot show desktop widget: {error}"))?;
    start_fullscreen_watcher(window);
    let _ = app.emit("widget-visibility-updated", true);
    Ok(true)
}

pub fn hide(app: &AppHandle) -> Result<bool, String> {
    flush_pending_position(app);
    update_visibility(|state| {
        state.wanted = false;
        state.auto_hidden = false;
    });
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        window
            .hide()
            .map_err(|error| format!("Cannot hide desktop widget: {error}"))?;
    }
    let _ = app.emit("widget-visibility-updated", false);
    Ok(false)
}

pub fn toggle(app: &AppHandle) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window(WIDGET_LABEL) {
        let wanted = monitor()
            .state
            .lock()
            .map(|state| state.wanted)
            .unwrap_or_else(|_| window.is_visible().unwrap_or(false));
        if wanted {
            return hide(app);
        }
        return show(app);
    }
    show(app)
}

pub fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WIDGET_LABEL)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

pub fn open_main(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        window
            .show()
            .map_err(|error| format!("Cannot show main window: {error}"))?;
        window
            .set_focus()
            .map_err(|error| format!("Cannot focus main window: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_position_to_work_area, compute_corner_position, normalize_layer, normalize_options,
        normalize_todo_config, reachable, visibility_action, watcher_needs_polling,
        VisibilityAction, VisibilityState, WidgetOptions, WidgetTodoConfig,
    };

    #[test]
    fn widget_layer_normalizes_and_syncs_legacy_top_flag() {
        assert_eq!(normalize_layer(Some("desktop"), true), "desktop");
        assert_eq!(normalize_layer(Some("normal"), true), "normal");
        assert_eq!(normalize_layer(Some("top"), false), "top");
        assert_eq!(normalize_layer(None, true), "top");
        assert_eq!(normalize_layer(None, false), "normal");
        assert_eq!(normalize_layer(Some("invalid"), false), "normal");

        let desktop = normalize_options(WidgetOptions {
            always_on_top: true,
            layer: "desktop".to_string(),
            locked: false,
            compact: false,
            auto_hide_fullscreen: false,
        });
        assert_eq!(desktop.layer, "desktop");
        assert!(!desktop.always_on_top);

        let top = normalize_options(WidgetOptions {
            always_on_top: false,
            layer: "top".to_string(),
            locked: false,
            compact: false,
            auto_hide_fullscreen: false,
        });
        assert_eq!(top.layer, "top");
        assert!(top.always_on_top);
    }

    #[test]
    fn corner_snapping_handles_negative_multimonitor_and_dpi() {
        // Secondary monitor to the left of primary with taskbar at bottom (work height 1040).
        let (wx, wy, ww, wh) = (-1920, 0, 1920, 1040);
        let (win_w, win_h, pad) = (594, 756, 9); // 150% DPI
        assert_eq!(
            compute_corner_position(wx, wy, ww, wh, win_w, win_h, pad, "top-left").unwrap(),
            (-1911, 9)
        );
        assert_eq!(
            compute_corner_position(wx, wy, ww, wh, win_w, win_h, pad, "top-right").unwrap(),
            (-603, 9)
        );
        assert_eq!(
            compute_corner_position(wx, wy, ww, wh, win_w, win_h, pad, "bottom-left").unwrap(),
            (-1911, 275)
        );
        assert_eq!(
            compute_corner_position(wx, wy, ww, wh, win_w, win_h, pad, "bottom-right").unwrap(),
            (-603, 275)
        );
        assert!(compute_corner_position(wx, wy, ww, wh, win_w, win_h, pad, "center").is_err());

        // Expanding from compact to normal near bottom-right clamps cleanly above taskbar.
        assert_eq!(
            clamp_position_to_work_area(-603, 600, wx, wy, ww, wh, win_w, win_h, pad),
            (-603, 275)
        );
    }

    #[test]
    fn todo_config_normalizes_mode_days_and_pins() {
        let normalized = normalize_todo_config(WidgetTodoConfig {
            mode: "invalid".to_string(),
            auto_days: 999,
            pinned_ids: vec![
                "  todo-1  ".to_string(),
                "".to_string(),
                "todo-1".to_string(),
                "todo-2".to_string(),
            ],
            sync_content: false,
        });
        assert_eq!(normalized.mode, "hybrid");
        assert_eq!(normalized.auto_days, 60);
        assert_eq!(normalized.pinned_ids, vec!["todo-1", "todo-2"]);
        assert!(!normalized.sync_content);

        let manual = normalize_todo_config(WidgetTodoConfig {
            mode: "manual".to_string(),
            auto_days: 0,
            pinned_ids: vec![],
            sync_content: true,
        });
        assert_eq!(manual.mode, "manual");
        assert_eq!(manual.auto_days, 1);
    }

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
        let mut state = VisibilityState {
            wanted: true,
            auto_hidden: false,
            enabled: true,
            closed: false,
        };
        assert!(watcher_needs_polling(&state));
        assert_eq!(visibility_action(&state, true, true), VisibilityAction::Hide);
        state.auto_hidden = true;
        assert_eq!(visibility_action(&state, false, false), VisibilityAction::Show);
        state.wanted = false;
        assert!(watcher_needs_polling(&state));
        assert_eq!(visibility_action(&state, false, false), VisibilityAction::Clear);
        state.auto_hidden = false;
        assert!(!watcher_needs_polling(&state));
        assert_eq!(visibility_action(&state, false, false), VisibilityAction::None);
        state.wanted = true;
        state.enabled = false;
        assert!(!watcher_needs_polling(&state));
        assert_eq!(visibility_action(&state, true, true), VisibilityAction::None);
    }
}
