//! Secret storage wrapper.
//!
//! Windows uses Credential Manager. Android LAN credentials use an AES-GCM
//! key held in Android Keystore, with verified migration of legacy private files.

#[cfg(not(target_os = "windows"))]
use std::io::Write;
#[cfg(not(target_os = "windows"))]
use std::path::PathBuf;
#[cfg(not(target_os = "windows"))]
use std::sync::OnceLock;

#[cfg(not(target_os = "windows"))]
static SECRET_DIR: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "windows")]
const SERVICE: &str = "Course Planner";
#[cfg(target_os = "windows")]
const CANVAS_FEED_USER: &str = "canvas-calendar-feed-url";

#[cfg(any(target_os = "android", test))]
#[derive(Debug, PartialEq)]
enum MigrationAction { Missing, ReadEncrypted, MigrateLegacy, RemoveMatchingLegacy, Conflict }

#[cfg(any(target_os = "android", test))]
fn migration_action(encrypted: Option<&str>, legacy: Option<&str>) -> MigrationAction {
    match (encrypted, legacy) {
        (None, None) => MigrationAction::Missing,
        (Some(_), None) => MigrationAction::ReadEncrypted,
        (None, Some(_)) => MigrationAction::MigrateLegacy,
        (Some(a), Some(b)) if a == b => MigrationAction::RemoveMatchingLegacy,
        _ => MigrationAction::Conflict,
    }
}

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

#[cfg(any(target_os = "windows", target_os = "android"))]
pub fn available() -> bool {
    true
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

#[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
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

#[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
pub fn set_named_secret(name: &str, value: &str) -> Result<(), String> {
    non_windows_set("Course Planner LAN", name, value)
}

#[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
pub fn get_named_secret(name: &str) -> Result<Option<String>, String> {
    non_windows_get("Course Planner LAN", name)
}

#[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
pub fn delete_named_secret(name: &str) -> Result<(), String> {
    non_windows_delete("Course Planner LAN", name)
}

#[cfg(target_os = "android")]
mod android_lan {
    use jni::{objects::{JClass, JObject, JString, JValue}, JavaVM};
    use std::sync::Mutex;
    static LOCK: Mutex<()> = Mutex::new(());
    const SERVICE: &str = "Course Planner LAN";

    fn call(method: &str, name: &str, value: Option<&str>) -> Result<Option<String>, String> {
        let context = ndk_context::android_context();
        let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|_| "Android Keystore unavailable")?;
        let mut env = vm.attach_current_thread().map_err(|_| "Android Keystore unavailable")?;
        // ndk-context supplies the activity as a global JNI reference.
        let activity = unsafe { JObject::from_raw(context.context().cast()) };
        let result = (|| -> jni::errors::Result<Option<String>> {
            let loader = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let class_name = env.new_string("com.courseplanner.desktop.AndroidSecretStore")?;
            let class = env.call_method(loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&class_name)])?.l()?;
            let class = JClass::from(class);
            let name = env.new_string(name)?;
            if let Some(value) = value {
                let value = env.new_string(value)?;
                env.call_static_method(class, method, "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&activity), JValue::Object(&name), JValue::Object(&value)])?;
                Ok(None)
            } else if method == "get" {
                let result = env.call_static_method(class, method, "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&activity), JValue::Object(&name)])?.l()?;
                if result.is_null() { Ok(None) } else { Ok(Some(env.get_string(&JString::from(result))?.into())) }
            } else {
                env.call_static_method(class, method, "(Landroid/content/Context;Ljava/lang/String;)V", &[JValue::Object(&activity), JValue::Object(&name)])?;
                Ok(None)
            }
        })();
        if result.is_err() { let _ = env.exception_clear(); }
        result.map_err(|_| "Android Keystore operation failed; existing credentials were preserved".to_string())
    }

    fn read_migrating(name: &str) -> Result<Option<String>, String> {
        let encrypted = call("get", name, None)?;
        let legacy = super::non_windows_get(SERVICE, name)?;
        match super::migration_action(encrypted.as_deref(), legacy.as_deref()) {
            super::MigrationAction::RemoveMatchingLegacy => {
                super::non_windows_delete(SERVICE, name)?;
                Ok(encrypted)
            }
            super::MigrationAction::Conflict => Err("Legacy and encrypted LAN credentials differ; both were preserved".into()),
            super::MigrationAction::ReadEncrypted => Ok(encrypted),
            super::MigrationAction::MigrateLegacy => {
                let old = legacy.expect("migration requires legacy data");
                call("set", name, Some(&old))?;
                if call("get", name, None)?.as_deref() != Some(old.as_str()) {
                    return Err("LAN credential migration verification failed; legacy value preserved".into());
                }
                super::non_windows_delete(SERVICE, name)?;
                Ok(Some(old))
            }
            super::MigrationAction::Missing => Ok(None),
        }
    }
    pub fn get(name: &str) -> Result<Option<String>, String> {
        let _guard = LOCK.lock().map_err(|_| "LAN secret lock failed")?;
        read_migrating(name)
    }
    pub fn set(name: &str, value: &str) -> Result<(), String> {
        let _guard = LOCK.lock().map_err(|_| "LAN secret lock failed")?;
        // Complete a legacy migration first, so a failed write cannot strand a
        // conflicting old value. AtomicFile preserves the previous ciphertext.
        read_migrating(name)?;
        call("set", name, Some(value))?;
        Ok(())
    }
    pub fn delete(name: &str) -> Result<(), String> {
        let _guard = LOCK.lock().map_err(|_| "LAN secret lock failed")?;
        // Do not delete encrypted credentials if removal of a legacy copy fails.
        super::non_windows_delete(SERVICE, name)?;
        call("delete", name, None)?;
        Ok(())
    }
}

#[cfg(test)]
mod migration_tests {
    use super::{migration_action, MigrationAction::*};
    #[test]
    fn migration_never_deletes_a_missing_or_conflicting_secret() {
        assert_eq!(migration_action(None, None), Missing);
        assert_eq!(migration_action(None, Some("old")), MigrateLegacy);
        assert_eq!(migration_action(Some("new"), None), ReadEncrypted);
        assert_eq!(migration_action(Some("same"), Some("same")), RemoveMatchingLegacy);
        assert_eq!(migration_action(Some("new"), Some("old")), Conflict);
    }
}
#[cfg(target_os = "android")]
pub fn set_canvas_feed_url(url: &str) -> Result<(), String> {
    android_lan::set("canvas-calendar-feed-url", url)
}

#[cfg(target_os = "android")]
pub fn get_canvas_feed_url() -> Result<Option<String>, String> {
    android_lan::get("canvas-calendar-feed-url")
}

#[cfg(target_os = "android")]
pub fn clear_canvas_feed_url() -> Result<(), String> {
    android_lan::delete("canvas-calendar-feed-url")
}

#[cfg(target_os = "android")]
pub fn set_named_secret(name: &str, value: &str) -> Result<(), String> { android_lan::set(name, value) }
#[cfg(target_os = "android")]
pub fn get_named_secret(name: &str) -> Result<Option<String>, String> { android_lan::get(name) }
#[cfg(target_os = "android")]
pub fn delete_named_secret(name: &str) -> Result<(), String> { android_lan::delete(name) }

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
