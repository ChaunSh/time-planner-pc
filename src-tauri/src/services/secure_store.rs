//! Windows Credential Manager wrapper for secrets that must never enter SQLite,
//! the frontend, logs, or LAN synchronization.
//!
//! On non-Windows targets the functions fail explicitly. Android deliberately
//! does not receive the Canvas feed URL; Android keeps using pasted ICS text.

const SERVICE: &str = "Course Planner";
const CANVAS_FEED_USER: &str = "canvas-calendar-feed-url";

pub fn available() -> bool {
    cfg!(target_os = "windows")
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
pub fn set_canvas_feed_url(_url: &str) -> Result<(), String> {
    Err("Canvas feed URL storage is available on Windows only".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn get_canvas_feed_url() -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(not(target_os = "windows"))]
pub fn clear_canvas_feed_url() -> Result<(), String> {
    Ok(())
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
pub fn set_named_secret(_name: &str, _value: &str) -> Result<(), String> {
    Err("LAN secure storage is currently available on Windows only".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn get_named_secret(_name: &str) -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(not(target_os = "windows"))]
pub fn delete_named_secret(_name: &str) -> Result<(), String> {
    Ok(())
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
pub fn set_ai_api_key(_value: &str) -> Result<(), String> {
    Err("AI is available on Windows only".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn get_ai_api_key() -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(not(target_os = "windows"))]
pub fn delete_ai_api_key() -> Result<(), String> {
    Ok(())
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
