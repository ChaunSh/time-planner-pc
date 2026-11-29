//! Secret storage wrapper.
//!
//! Windows uses Credential Manager. Android and other non-Windows targets use
//! app-private files with 0600 permissions, because the mobile build has no
//! Windows Credential Manager. Files live under the Tauri app data directory
//! and are never synchronized or exposed to the webview.

#[cfg(not(target_os = "windows"))]
use std::io::Write;
#[cfg(not(target_os = "windows"))]
use std::path::PathBuf;
#[cfg(not(target_os = "windows"))]
use std::sync::OnceLock;

#[cfg(not(target_os = "windows"))]
static SECRET_DIR: OnceLock<PathBuf> = OnceLock::new();

const SERVICE: &str = "Course Planner";
const CANVAS_FEED_USER: &str = "canvas-calendar-feed-url";

pub fn init(app: &tauri::AppHandle) {
    #[cfg(not(target_os = "windows"))]
    {
        use tauri::Manager;
        if SECRET_DIR.get().is_some() {
            return;
        }
        if let Ok(directory) = app.path().app_data_dir() {
            let secrets = directory.join("secrets");
            let _ = std::fs::create_dir_all(&secrets);
            let _ = SECRET_DIR.set(secrets);
        }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = app;
    }
}

pub fn available() -> bool {
    cfg!(target_os = "windows")
}

#[cfg(not(target_os = "windows"))]
fn non_windows_path(service: &str, user: &str) -> Result<PathBuf, String> {
    let directory = SECRET_DIR
        .get()
        .ok_or_else(|| "Secure storage has not been initialized".to_string())?;
    let name: String = format!("{service}-{user}")
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    Ok(directory.join(name))
}

#[cfg(not(target_os = "windows"))]
fn non_windows_set(service: &str, user: &str, value: &str) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = non_windows_path(service, user)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create secure storage: {error}"))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("Cannot write secure storage: {error}"))?;
    file.write_all(value.as_bytes())
        .map_err(|error| format!("Cannot write secure storage: {error}"))
}

#[cfg(not(target_os = "windows"))]
fn non_windows_get(service: &str, user: &str) -> Result<Option<String>, String> {
    let path = non_windows_path(service, user)?;
    match std::fs::read_to_string(path) {
        Ok(value) if !value.trim().is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Cannot read secure storage: {error}")),
    }
}

#[cfg(not(target_os = "windows"))]
fn non_windows_delete(service: &str, user: &str) -> Result<(), String> {
    let path = non_windows_path(service, user)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Cannot remove secure storage: {error}")),
    }
}

#[cfg(target_os = "windows")]
pub fn set_canvas_feed_url(url: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, CANVAS_FEED_USER)
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    entry
        .set_password(url)
        .map_err(|_| "Windows secure storage rejected the Canvas feed credential".to_string())
}

#[cfg(target_os = "windows")]
pub fn get_canvas_feed_url() -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(SERVICE, CANVAS_FEED_USER)
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    match entry.get_password() {
        Ok(value) if !value.trim().is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("Cannot read the Canvas feed credential from Windows secure storage".to_string()),
    }
}

#[cfg(target_os = "windows")]
pub fn clear_canvas_feed_url() -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, CANVAS_FEED_USER)
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Windows secure storage could not remove the Canvas feed credential".to_string()),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_canvas_feed_url(url: &str) -> Result<(), String> {
    non_windows_set(SERVICE, CANVAS_FEED_USER, url)
}

#[cfg(not(target_os = "windows"))]
pub fn get_canvas_feed_url() -> Result<Option<String>, String> {
    non_windows_get(SERVICE, CANVAS_FEED_USER)
}

#[cfg(not(target_os = "windows"))]
pub fn clear_canvas_feed_url() -> Result<(), String> {
    non_windows_delete(SERVICE, CANVAS_FEED_USER)
}

#[cfg(target_os = "windows")]
pub fn set_named_secret(name: &str, value: &str) -> Result<(), String> {
    let entry = keyring::Entry::new("Course Planner LAN", name)
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    entry
        .set_password(value)
        .map_err(|_| "Windows secure storage rejected the LAN credential".to_string())
}

#[cfg(target_os = "windows")]
pub fn get_named_secret(name: &str) -> Result<Option<String>, String> {
    let entry = keyring::Entry::new("Course Planner LAN", name)
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    match entry.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("Cannot read the LAN credential from Windows secure storage".to_string()),
    }
}

#[cfg(target_os = "windows")]
pub fn delete_named_secret(name: &str) -> Result<(), String> {
    let entry = keyring::Entry::new("Course Planner LAN", name)
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Cannot remove the LAN credential from Windows secure storage".to_string()),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_named_secret(name: &str, value: &str) -> Result<(), String> {
    non_windows_set("Course Planner LAN", name, value)
}

#[cfg(not(target_os = "windows"))]
pub fn get_named_secret(name: &str) -> Result<Option<String>, String> {
    non_windows_get("Course Planner LAN", name)
}

#[cfg(not(target_os = "windows"))]
pub fn delete_named_secret(name: &str) -> Result<(), String> {
    non_windows_delete("Course Planner LAN", name)
}

#[cfg(target_os = "windows")]
pub fn set_ai_api_key(value: &str) -> Result<(), String> {
    let entry = keyring::Entry::new("Course Planner AI", "api-key")
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    entry
        .set_password(value)
        .map_err(|_| "Windows secure storage rejected the AI key".to_string())
}

#[cfg(target_os = "windows")]
pub fn get_ai_api_key() -> Result<Option<String>, String> {
    let entry = keyring::Entry::new("Course Planner AI", "api-key")
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    match entry.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("Cannot read the AI key from Windows secure storage".to_string()),
    }
}

#[cfg(target_os = "windows")]
pub fn delete_ai_api_key() -> Result<(), String> {
    let entry = keyring::Entry::new("Course Planner AI", "api-key")
        .map_err(|_| "Windows secure storage is unavailable".to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Cannot remove the AI key from Windows secure storage".to_string()),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_ai_api_key(value: &str) -> Result<(), String> {
    non_windows_set("Course Planner AI", "api-key", value)
}

#[cfg(not(target_os = "windows"))]
pub fn get_ai_api_key() -> Result<Option<String>, String> {
    non_windows_get("Course Planner AI", "api-key")
}

#[cfg(not(target_os = "windows"))]
pub fn delete_ai_api_key() -> Result<(), String> {
    non_windows_delete("Course Planner AI", "api-key")
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    #[test]
    fn credential_manager_round_trips_and_removes_a_secret() {
        let user = format!("canvas-feed-test-{}", uuid::Uuid::new_v4());
        let entry = keyring::Entry::new("Course Planner Tests", &user).expect("create entry");
        entry
            .set_password("https://canvas.example.edu/feed.ics?token=not-logged")
            .expect("store secret");
        assert_eq!(
            entry.get_password().expect("read secret"),
            "https://canvas.example.edu/feed.ics?token=not-logged"
        );
        entry.delete_credential().expect("remove secret");
        assert!(matches!(entry.get_password(), Err(keyring::Error::NoEntry)));
    }
}
