use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

const MAX_MAIL_IPC_BYTES: u64 = 32 * 1024 * 1024;

const ALLOWED_METHODS: &[&str] = &[
    "health",
    "get_config",
    "set_config",
    "auth_status",
    "start_auth",
    "sign_out",
    "sync_now",
    "get_retention",
    "set_retention",
    "get_sync_status",
    "set_sync_interval",
    "cleanup",
    "clear_cache",
    "cache_stats",
    "list_cached_emails",
    "read_cached_email",
    "render_email_pdf",
    "shutdown",
];

#[derive(Default)]
pub struct MailRuntime {
    child: Mutex<Option<Child>>,
    lifecycle: Mutex<()>,
}

// Stable within a Windows account so a later UI process can reconnect to the
// service. The pipe itself is restricted to the current user by the server.
fn user_pipe_name() -> &'static str {
    static PIPE_NAME: OnceLock<String> = OnceLock::new();
    PIPE_NAME.get_or_init(|| {
        let domain = std::env::var("USERDOMAIN").unwrap_or_default();
        let user = std::env::var("USERNAME").unwrap_or_default();
        let identity = format!("{}\\{}", domain.to_lowercase(), user.to_lowercase());
        let hash = hex::encode(Sha256::digest(identity.as_bytes()));
        format!("courseplanner-mail-v1-{}", &hash[..24])
    })
}

fn service_executable(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    if let Ok(value) = std::env::var("COURSE_PLANNER_MAIL_SERVICE") {
        let path = std::path::PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(
            resource_dir
                .join("resources")
                .join("mail-service")
                .join("CoursePlanner.MailService.exe"),
        );
        candidates.push(
            resource_dir
                .join("mail-service")
                .join("CoursePlanner.MailService.exe"),
        );
        candidates.push(resource_dir.join("CoursePlanner.MailService.exe"));
    }
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(
                directory
                    .join("mail-service")
                    .join("CoursePlanner.MailService.exe"),
            );
            candidates.push(directory.join("CoursePlanner.MailService.exe"));
        }
    }
    candidates.push(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("windows-mail-service")
            .join("bin")
            .join("Release")
            .join("net10.0")
            .join("CoursePlanner.MailService.exe"),
    );
    if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
        return Ok(strip_verbatim_prefix(path));
    }
    Err("Windows mail service executable is missing; build or bundle the sidecar first".to_string())
}

fn strip_verbatim_prefix(path: std::path::PathBuf) -> std::path::PathBuf {
    if let Some(raw) = path.to_str() {
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                return std::path::PathBuf::from(stripped);
            }
        }
    }
    path
}

// Keep the persisted command exact and compare before changing it: never
// overwrite an entry with this name that is not the one we installed.
fn startup_command(executable: &std::path::Path, pipe: &str) -> Result<String, String> {
    let path = executable
        .to_str()
        .ok_or_else(|| "Mail service path is not valid Unicode".to_string())?;
    if !executable.is_absolute() || path.contains(['"', '\0']) || pipe.contains(['"', '\0']) {
        return Err("Mail service startup path is invalid".to_string());
    }
    Ok(format!("\"{path}\" --pipe \"{pipe}\""))
}

trait StartupStore {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, value: &str) -> Result<(), String>;
    fn remove(&self) -> Result<(), String>;
}

fn owned_startup_command(value: &str, pipe: &str) -> bool {
    let suffix = format!("\" --pipe \"{pipe}\"");
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix(&suffix))
        .and_then(|path| path.rsplit(['\\', '/']).next())
        .is_some_and(|name| name.eq_ignore_ascii_case("CoursePlanner.MailService.exe"))
}

fn startup_enabled(store: &impl StartupStore, pipe: &str) -> Result<bool, String> {
    match store.read()? {
        None => Ok(false),
        Some(value) if owned_startup_command(&value, pipe) => Ok(true),
        Some(_) => Err("An existing mail service startup entry differs from this installation; review it in Windows startup settings".to_string()),
    }
}

fn set_startup(
    store: &impl StartupStore,
    expected: &str,
    pipe: &str,
    enabled: bool,
) -> Result<bool, String> {
    let existing = store.read()?;
    match existing.as_deref() {
        Some(value) if !owned_startup_command(value, pipe) => {
            return Err("An existing mail service startup entry differs from this installation; review it in Windows startup settings".to_string());
        }
        Some(value) if enabled => {
            if value != expected {
                store.write(expected)?;
            }
            Ok(true)
        }
        None if enabled => {
            store.write(expected)?;
            Ok(true)
        }
        Some(_) => {
            store.remove()?;
            Ok(false)
        }
        None => Ok(false),
    }
}

struct WindowsStartup;

impl StartupStore for WindowsStartup {
    fn read(&self) -> Result<Option<String>, String> {
        use winreg::{enums::*, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = match root.open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_READ,
        ) {
            Ok(key) => key,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Cannot read current-user startup settings: {error}")),
        };
        match key.get_value("CoursePlannerMailService") {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("Cannot read mail startup entry: {error}")),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        use winreg::{enums::*, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = root
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map_err(|error| format!("Cannot open current-user startup settings: {error}"))?;
        key.set_value("CoursePlannerMailService", &value)
            .map_err(|error| format!("Cannot enable mail startup: {error}"))
    }

    fn remove(&self) -> Result<(), String> {
        use winreg::{enums::*, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = root
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                KEY_SET_VALUE,
            )
            .map_err(|error| format!("Cannot open current-user startup settings: {error}"))?;
        key.delete_value("CoursePlannerMailService")
            .map_err(|error| format!("Cannot disable mail startup: {error}"))
    }
}

pub fn autostart_status(_app: &AppHandle) -> Result<bool, String> {
    startup_enabled(&WindowsStartup, user_pipe_name())
}

pub fn set_autostart(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let pipe = user_pipe_name();
    // Disabling stays possible even if an upgrade removed the old executable.
    if !enabled {
        return set_startup(&WindowsStartup, "", pipe, false);
    }
    set_startup(
        &WindowsStartup,
        &startup_command(&service_executable(app)?, pipe)?,
        pipe,
        true,
    )
}

const APP_STARTUP_VALUE_NAME: &str = "HKUSTScheduler";

fn app_startup_command(executable: &std::path::Path) -> Result<String, String> {
    let path = executable
        .to_str()
        .ok_or("Application path is not valid UTF-8")?;
    if path.contains('"') || path.contains('\r') || path.contains('\n') {
        return Err("Application path cannot be registered for startup".to_string());
    }
    Ok(format!("\"{path}\""))
}

fn owned_app_startup_command(value: &str) -> bool {
    let trimmed = value.trim().trim_matches('"').to_ascii_lowercase();
    trimmed.ends_with("course-planner.exe")
        || trimmed.ends_with("hkust scheduler.exe")
        || trimmed.ends_with("time planner.exe")
}

fn app_startup_enabled(store: &impl StartupStore) -> Result<bool, String> {
    Ok(store
        .read()?
        .is_some_and(|value| owned_app_startup_command(&value)))
}

fn set_app_startup(
    store: &impl StartupStore,
    expected: &str,
    enabled: bool,
) -> Result<bool, String> {
    let existing = store.read()?;
    match existing.as_deref() {
        Some(value) if !owned_app_startup_command(value) => Err(
            "An existing Time Planner startup entry differs from this installation; review it in Windows startup settings"
                .to_string(),
        ),
        Some(value) if enabled => {
            if value != expected {
                store.write(expected)?;
            }
            Ok(true)
        }
        None if enabled => {
            store.write(expected)?;
            Ok(true)
        }
        Some(_) => {
            store.remove()?;
            Ok(false)
        }
        None => Ok(false),
    }
}

struct WindowsAppStartup;

impl StartupStore for WindowsAppStartup {
    fn read(&self) -> Result<Option<String>, String> {
        use winreg::{enums::*, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = match root.open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_READ,
        ) {
            Ok(key) => key,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Cannot read current-user startup settings: {error}")),
        };
        match key.get_value(APP_STARTUP_VALUE_NAME) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("Cannot read app startup entry: {error}")),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        use winreg::{enums::*, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = root
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map_err(|error| format!("Cannot open current-user startup settings: {error}"))?;
        key.set_value(APP_STARTUP_VALUE_NAME, &value)
            .map_err(|error| format!("Cannot enable app startup: {error}"))
    }

    fn remove(&self) -> Result<(), String> {
        use winreg::{enums::*, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = root
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                KEY_SET_VALUE,
            )
            .map_err(|error| format!("Cannot open current-user startup settings: {error}"))?;
        key.delete_value(APP_STARTUP_VALUE_NAME)
            .map_err(|error| format!("Cannot disable app startup: {error}"))
    }
}

pub fn app_autostart_status() -> Result<bool, String> {
    app_startup_enabled(&WindowsAppStartup)
}

pub fn set_app_autostart(enabled: bool) -> Result<bool, String> {
    if !enabled {
        return set_app_startup(&WindowsAppStartup, "", false);
    }
    let exe = std::env::current_exe()
        .map_err(|error| format!("Cannot resolve current application path: {error}"))?;
    let cmd = app_startup_command(&exe)?;
    set_app_startup(&WindowsAppStartup, &cmd, true)
}

fn pipe_path(name: &str) -> String {
    format!(r"\\.\pipe\{name}")
}

fn request(pipe_name: &str, method: &str, params: Value) -> Result<Value, String> {
    // Do not replay a request after a failure: the server may have completed
    // a mutating operation before the response was lost.
    request_once(pipe_name, method, params)
}

fn open_pipe_with_busy_retry(path: &str) -> Result<std::fs::File, String> {
    // Windows NamedPipeServerStream briefly returns ERROR_PIPE_BUSY (231) when
    // multiple UI requests arrive before the server opens its next instance.
    // Retrying before any bytes are written is side-effect free.
    const ERROR_PIPE_BUSY: i32 = 231;
    for attempt in 0..80 {
        match std::fs::OpenOptions::new().read(true).write(true).open(path) {
            Ok(file) => return Ok(file),
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempt < 79 => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return Err("Windows mail service is not running".to_string()),
        }
    }
    Err("Windows mail service is not running".to_string())
}

fn request_once(pipe_name: &str, method: &str, params: Value) -> Result<Value, String> {
    if !ALLOWED_METHODS.contains(&method) {
        return Err("Unsupported mail service method".to_string());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let payload = json!({ "id": id, "method": method, "params": params });
    let mut stream = open_pipe_with_busy_retry(&pipe_path(pipe_name))?;
    let line = serde_json::to_string(&payload)
        .map_err(|_| "Cannot encode mail service request".to_string())?;
    stream
        .write_all(line.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .and_then(|_| stream.flush())
        .map_err(|_| "Cannot send mail service request".to_string())?;
    let mut response = String::new();
    let mut limited = BufReader::new(stream).take(MAX_MAIL_IPC_BYTES + 1);
    limited
        .read_line(&mut response)
        .map_err(|_| "Cannot read mail service response".to_string())?;
    if response.len() as u64 > MAX_MAIL_IPC_BYTES {
        return Err("Mail service response exceeded size limit".to_string());
    }
    let value: Value = serde_json::from_str(&response)
        .map_err(|_| "Mail service returned invalid JSON".to_string())?;
    if value.get("id").and_then(Value::as_str) != Some(id.as_str()) {
        return Err("Mail service returned a mismatched response".to_string());
    }
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(value.get("result").cloned().unwrap_or(Value::Null))
    } else {
        Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Mail service request failed")
            .to_string())
    }
}

pub fn start(app: &AppHandle, runtime: &MailRuntime) -> Result<Value, String> {
    let _lock = runtime
        .lifecycle
        .lock()
        .map_err(|_| "Mail service state is unavailable".to_string())?;
    let pipe_name = user_pipe_name();
    if let Ok(health) = request(pipe_name, "health", json!({})) {
        return Ok(health);
    }
    let executable = service_executable(app)?;
    let mut command = Command::new(executable);
    command
        .arg("--pipe")
        .arg(pipe_name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let child = command
        .spawn()
        .map_err(|error| format!("Cannot start Windows mail service: {error}"))?;
    if let Ok(mut guard) = runtime.child.lock() {
        *guard = Some(child);
    }
    for _ in 0..50 {
        match request(pipe_name, "health", json!({})) {
            Ok(value) => return Ok(value),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    if let Ok(mut guard) = runtime.child.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    Err("Windows mail service did not become ready".to_string())
}

pub fn stop(runtime: &MailRuntime) -> Result<Value, String> {
    let _lock = runtime
        .lifecycle
        .lock()
        .map_err(|_| "Mail service state is unavailable".to_string())?;
    let pipe = user_pipe_name();
    request(pipe, "shutdown", json!({}))?;
    if let Ok(mut guard) = runtime.child.lock() {
        let mut exited = false;
        if let Some(child) = guard.as_mut() {
            for _ in 0..20 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    exited = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if !exited && !matches!(child.try_wait(), Ok(Some(_))) {
                return Err("Mail service did not stop; try again".to_string());
            }
        }
        if let Some(mut child) = guard.take() {
            let _ = child.wait();
        }
    }
    Ok(json!({ "stopped": true }))
}

pub fn call(runtime: &MailRuntime, method: &str, params: Value) -> Result<Value, String> {
    let _ = runtime;
    request(user_pipe_name(), method, params)
}

pub fn status(_runtime: &MailRuntime) -> Value {
    match request(user_pipe_name(), "health", json!({})) {
        Ok(health) => json!({ "running": true, "health": health }),
        Err(_) => json!({ "running": false }),
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct MemoryStore(RefCell<Option<String>>);
    impl StartupStore for MemoryStore {
        fn read(&self) -> Result<Option<String>, String> {
            Ok(self.0.borrow().clone())
        }
        fn write(&self, value: &str) -> Result<(), String> {
            *self.0.borrow_mut() = Some(value.into());
            Ok(())
        }
        fn remove(&self) -> Result<(), String> {
            *self.0.borrow_mut() = None;
            Ok(())
        }
    }

    #[test]
    fn startup_requires_explicit_enable_and_disables_without_touching_other_values() {
        let store = MemoryStore::default();
        let expected = startup_command(
            std::path::Path::new(r"C:\Program Files\Course Planner\CoursePlanner.MailService.exe"),
            "courseplanner-mail-v1-user",
        )
        .unwrap();
        assert_eq!(
            expected,
            r#""C:\Program Files\Course Planner\CoursePlanner.MailService.exe" --pipe "courseplanner-mail-v1-user""#
        );
        let pipe = "courseplanner-mail-v1-user";
        assert!(!startup_enabled(&store, pipe).unwrap());
        assert!(set_startup(&store, &expected, pipe, true).unwrap());
        assert!(set_startup(&store, &expected, pipe, true).unwrap());
        assert!(!set_startup(&store, "", pipe, false).unwrap());
        *store.0.borrow_mut() =
            Some(format!("\"C:\\Old Install\\CoursePlanner.MailService.exe\" --pipe \"{pipe}\""));
        assert!(startup_enabled(&store, pipe).unwrap());
        assert!(!set_startup(&store, "", pipe, false).unwrap());
        *store.0.borrow_mut() = Some("unrelated command".into());
        assert!(set_startup(&store, &expected, pipe, true).is_err());
        assert!(set_startup(&store, &expected, pipe, false).is_err());
        assert_eq!(store.read().unwrap().as_deref(), Some("unrelated command"));
    }

    #[test]
    fn app_autostart_toggles_cleanly_without_touching_unrelated_entries() {
        let store = MemoryStore::default();
        let expected = app_startup_command(std::path::Path::new(
            r"C:\Users\Test\AppData\Local\Time Planner\course-planner.exe",
        ))
        .unwrap();
        assert_eq!(
            expected,
            r#""C:\Users\Test\AppData\Local\Time Planner\course-planner.exe""#
        );
        assert!(!app_startup_enabled(&store).unwrap());
        assert!(set_app_startup(&store, &expected, true).unwrap());
        assert!(app_startup_enabled(&store).unwrap());
        assert!(!set_app_startup(&store, "", false).unwrap());
        assert!(!app_startup_enabled(&store).unwrap());

        *store.0.borrow_mut() = Some("other-app.exe".into());
        assert!(set_app_startup(&store, &expected, true).is_err());
        assert!(set_app_startup(&store, "", false).is_err());
        assert_eq!(store.read().unwrap().as_deref(), Some("other-app.exe"));
    }
}
