use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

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
    "cache_stats",
    "list_cached_emails",
    "read_cached_email",
];

#[derive(Default)]
pub struct MailRuntime {
    child: Mutex<Option<Child>>,
    pipe_name: Mutex<Option<String>>,
}

impl Drop for MailRuntime {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            if let Some(mut child) = child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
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
        return Ok(path);
    }
    Err("Windows mail service executable is missing; build or bundle the sidecar first".to_string())
}

fn pipe_path(name: &str) -> String {
    format!(r"\\.\pipe\{name}")
}

fn request(pipe_name: &str, method: &str, params: Value) -> Result<Value, String> {
    let mut last_error = String::new();
    for attempt in 0..4 {
        match request_once(pipe_name, method, params.clone()) {
            Ok(value) => return Ok(value),
            Err(error) => {
                last_error = error;
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(60));
                }
            }
        }
    }
    Err(last_error)
}

fn request_once(pipe_name: &str, method: &str, params: Value) -> Result<Value, String> {
    if !ALLOWED_METHODS.contains(&method) {
        return Err("Unsupported mail service method".to_string());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let payload = json!({ "id": id, "method": method, "params": params });
    let mut stream = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe_path(pipe_name))
        .map_err(|_| "Windows mail service is not running".to_string())?;
    let line = serde_json::to_string(&payload)
        .map_err(|_| "Cannot encode mail service request".to_string())?;
    stream
        .write_all(line.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .and_then(|_| stream.flush())
        .map_err(|_| "Cannot send mail service request".to_string())?;
    let mut response = String::new();
    BufReader::new(stream)
        .read_line(&mut response)
        .map_err(|_| "Cannot read mail service response".to_string())?;
    let value: Value = serde_json::from_str(&response)
        .map_err(|_| "Mail service returned invalid JSON".to_string())?;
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

fn child_alive(runtime: &MailRuntime) -> bool {
    if let Ok(mut guard) = runtime.child.lock() {
        if let Some(child) = guard.as_mut() {
            return matches!(child.try_wait(), Ok(None));
        }
    }
    false
}

pub fn start(app: &AppHandle, runtime: &MailRuntime) -> Result<Value, String> {
    if child_alive(runtime) {
        let pipe = runtime
            .pipe_name
            .lock()
            .map_err(|_| "Mail service state is unavailable".to_string())?
            .clone()
            .ok_or_else(|| "Mail service pipe is unavailable".to_string())?;
        return request(&pipe, "health", json!({}));
    }
    let executable = service_executable(app)?;
    let pipe_name = format!("courseplanner-mail-{}", uuid::Uuid::new_v4());
    let mut command = Command::new(executable);
    command
        .arg("--pipe")
        .arg(&pipe_name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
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
    if let Ok(mut guard) = runtime.pipe_name.lock() {
        *guard = Some(pipe_name.clone());
    }
    for _ in 0..50 {
        match request(&pipe_name, "health", json!({})) {
            Ok(value) => return Ok(value),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Err("Windows mail service did not become ready".to_string())
}

pub fn stop(runtime: &MailRuntime) -> Result<Value, String> {
    let pipe = runtime
        .pipe_name
        .lock()
        .map_err(|_| "Mail service state is unavailable".to_string())?
        .clone();
    if let Some(pipe) = pipe {
        let _ = request(&pipe, "shutdown", json!({}));
    }
    if let Ok(mut guard) = runtime.child.lock() {
        if let Some(mut child) = guard.take() {
            for _ in 0..20 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    if let Ok(mut guard) = runtime.pipe_name.lock() {
        *guard = None;
    }
    Ok(json!({ "stopped": true }))
}

pub fn call(runtime: &MailRuntime, method: &str, params: Value) -> Result<Value, String> {
    let pipe = runtime
        .pipe_name
        .lock()
        .map_err(|_| "Mail service state is unavailable".to_string())?
        .clone()
        .ok_or_else(|| "Windows mail service is not running".to_string())?;
    request(&pipe, method, params)
}

pub fn status(runtime: &MailRuntime) -> Value {
    if !child_alive(runtime) {
        return json!({ "running": false });
    }
    let pipe = runtime
        .pipe_name
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    match pipe {
        Some(pipe) => match request(&pipe, "health", json!({})) {
            Ok(health) => json!({ "running": true, "health": health }),
            Err(error) => json!({ "running": true, "error": error }),
        },
        None => json!({ "running": false }),
    }
}
