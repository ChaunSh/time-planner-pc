//! Windows single-instance guard with tray/window restoration.
//!
//! Uses a per-user Windows named mutex to ensure only one HKUST Scheduler
//! instance runs per Windows user session. When a second instance is launched,
//! it signals the running instance via a per-user named pipe (and falls back
//! to Win32 window activation) to restore/focus the main window, then exits.

use std::ffi::c_void;
use std::io::Write;
use std::sync::OnceLock;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tauri::AppHandle;

const ERROR_ALREADY_EXISTS: u32 = 183;
const PIPE_ACCESS_INBOUND: u32 = 0x0000_0001;
const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
const PIPE_WAIT: u32 = 0x0000_0000;
const INVALID_HANDLE_VALUE: *mut c_void = (-1isize) as *mut c_void;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *mut c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut c_void;
    fn GetLastError() -> u32;
    fn CreateNamedPipeW(
        lp_name: *const u16,
        dw_open_mode: u32,
        dw_pipe_mode: u32,
        n_max_instances: u32,
        n_out_buffer_size: u32,
        n_in_buffer_size: u32,
        n_default_time_out: u32,
        lp_security_attributes: *mut c_void,
    ) -> *mut c_void;
    fn ConnectNamedPipe(h_named_pipe: *mut c_void, lp_overlapped: *mut c_void) -> i32;
    fn DisconnectNamedPipe(h_named_pipe: *mut c_void) -> i32;
    fn CloseHandle(h_object: *mut c_void) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
    fn ShowWindow(h_wnd: *mut c_void, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(h_wnd: *mut c_void) -> i32;
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn user_instance_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| {
        let domain = std::env::var("USERDOMAIN").unwrap_or_default();
        let user = std::env::var("USERNAME").unwrap_or_default();
        let identity = format!(
            "hkust-scheduler-v1:{}\\{}",
            domain.to_lowercase(),
            user.to_lowercase()
        );
        hex::encode(Sha256::digest(identity.as_bytes()))[..24].to_string()
    })
}

fn wake_pipe_path() -> String {
    format!(r"\\.\pipe\hkust-scheduler-wake-{}", user_instance_hash())
}

pub struct InstanceGuard {
    handle: *mut c_void,
}

unsafe impl Send for InstanceGuard {}
unsafe impl Sync for InstanceGuard {}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

/// Acquires the single-instance mutex for the current Windows user.
/// Returns `Some(InstanceGuard)` if this is the primary instance, or `None`
/// after signaling the existing instance to restore its main window.
pub fn acquire_or_focus_existing() -> Option<InstanceGuard> {
    let mutex_name = wide_null(&format!(
        "Local\\HKUSTScheduler-Instance-{}",
        user_instance_hash()
    ));
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, mutex_name.as_ptr()) };
    if handle.is_null() {
        // If Windows denies mutex creation for any unexpected reason, allow startup.
        return Some(InstanceGuard {
            handle: std::ptr::null_mut(),
        });
    }
    let last_error = unsafe { GetLastError() };
    if last_error == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        signal_existing_instance();
        return None;
    }
    Some(InstanceGuard { handle })
}

fn signal_existing_instance() {
    let path = wake_pipe_path();
    for _ in 0..8 {
        if let Ok(mut stream) = std::fs::OpenOptions::new().write(true).open(&path) {
            let _ = stream.write_all(b"SHOW\n");
            let _ = stream.flush();
            return;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    // Fallback: locate the existing main window by title and restore it directly.
    let title = wide_null("HKUST Scheduler");
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

/// Listens on a per-user named pipe for secondary launch notifications and
/// restores/focuses the main window (including when hidden in the system tray).
pub fn spawn_wake_listener(app: AppHandle) {
    std::thread::spawn(move || {
        let path_w = wide_null(&wake_pipe_path());
        loop {
            let pipe = unsafe {
                CreateNamedPipeW(
                    path_w.as_ptr(),
                    PIPE_ACCESS_INBOUND,
                    PIPE_TYPE_BYTE | PIPE_WAIT,
                    4,
                    0,
                    256,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if pipe == INVALID_HANDLE_VALUE || pipe.is_null() {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
            if connected != 0 || unsafe { GetLastError() } == 535 {
                let _ = crate::services::widget::open_main(&app);
            }
            unsafe {
                DisconnectNamedPipe(pipe);
                CloseHandle(pipe);
            }
        }
    });
}
