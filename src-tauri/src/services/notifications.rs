//! Cross-platform system event start notifications.
//!
//! - Settings (`enabled`, multiple `leadMinutes`, Android `keepAliveService`)
//!   are persisted in SQLite `app_settings` and applied globally to all events.
//! - The projected upcoming event schedule is written atomically to
//!   `reminders.json` in `app_data_dir`.
//! - Windows runs a lightweight background loop dispatching native Windows
//!   Toast notifications via WinRT.
//! - Android delegates to `ReminderScheduler` + `ReminderPushService` +
//!   `AlarmManager` on the native Android system notification channel.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::database::Database;

const SETTING_REMINDERS: &str = "event_reminder_settings";
#[cfg(target_os = "windows")]
const WINDOWS_APP_ID: &str = "com.courseplanner.desktop";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSettings {
    pub enabled: bool,
    pub lead_minutes: Vec<i64>,
    #[serde(default = "default_true")]
    pub keep_alive_service: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ReminderSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            lead_minutes: vec![15],
            keep_alive_service: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderEvent {
    pub id: String,
    pub title: String,
    pub start_millis: i64,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub event_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReminderPayloadFile {
    enabled: bool,
    lead_minutes: Vec<i64>,
    keep_alive_service: bool,
    language: String,
    events: Vec<ReminderEvent>,
}

#[derive(Default)]
pub struct ReminderRuntime {
    pub events: Mutex<Vec<ReminderEvent>>,
    pub language: Mutex<String>,
    pub fired: Mutex<HashMap<String, i64>>,
}

pub fn normalize_settings(mut settings: ReminderSettings) -> ReminderSettings {
    let mut unique = BTreeSet::new();
    for minutes in settings.lead_minutes {
        if (0..=1440).contains(&minutes) {
            unique.insert(minutes);
        }
    }
    settings.lead_minutes = unique.into_iter().collect();
    settings
}

pub fn get_settings(db: &Database) -> Result<ReminderSettings, String> {
    match db.get_setting(SETTING_REMINDERS)? {
        Some(raw) => Ok(normalize_settings(
            serde_json::from_str(&raw).unwrap_or_default(),
        )),
        None => Ok(ReminderSettings::default()),
    }
}

pub fn set_settings(
    app: &AppHandle,
    db: &Database,
    settings: ReminderSettings,
) -> Result<ReminderSettings, String> {
    let normalized = normalize_settings(settings);
    let serialized = serde_json::to_string(&normalized)
        .map_err(|error| format!("Cannot encode reminder settings: {error}"))?;
    db.set_setting(SETTING_REMINDERS, &serialized)?;
    let _ = app.emit("reminder-settings-updated", &normalized);
    if let Some(runtime) = app.try_state::<ReminderRuntime>() {
        let events = runtime.events.lock().map(|g| g.clone()).unwrap_or_default();
        let lang = runtime
            .language
            .lock()
            .map(|g| if g.is_empty() { "zh".to_string() } else { g.clone() })
            .unwrap_or_else(|_| "zh".to_string());
        let _ = write_schedule_file(app, &normalized, &lang, &events);
    }
    #[cfg(target_os = "android")]
    let _ = crate::services::android_widget::sync_reminders();
    Ok(normalized)
}

pub fn sync_schedule(
    app: &AppHandle,
    db: &Database,
    events: Vec<ReminderEvent>,
    language: String,
) -> Result<(), String> {
    let settings = get_settings(db)?;
    let lang = if language == "en" { "en" } else { "zh" }.to_string();
    if let Some(runtime) = app.try_state::<ReminderRuntime>() {
        if let Ok(mut guard) = runtime.events.lock() {
            *guard = events.clone();
        }
        if let Ok(mut guard) = runtime.language.lock() {
            *guard = lang.clone();
        }
    }
    write_schedule_file(app, &settings, &lang, &events)?;
    #[cfg(target_os = "android")]
    let _ = crate::services::android_widget::sync_reminders();
    Ok(())
}

fn write_schedule_file(
    app: &AppHandle,
    settings: &ReminderSettings,
    language: &str,
    events: &[ReminderEvent],
) -> Result<(), String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Cannot resolve app data directory: {error}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Cannot create app data directory: {error}"))?;
    let payload = ReminderPayloadFile {
        enabled: settings.enabled,
        lead_minutes: settings.lead_minutes.clone(),
        keep_alive_service: settings.keep_alive_service,
        language: language.to_string(),
        events: events.to_vec(),
    };
    let serialized = serde_json::to_string(&payload)
        .map_err(|error| format!("Cannot encode reminders file: {error}"))?;
    let tmp = directory.join(format!("reminders-{}.tmp", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, serialized)
        .map_err(|error| format!("Cannot write reminders file: {error}"))?;
    if let Err(error) = std::fs::rename(&tmp, directory.join("reminders.json")) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Cannot publish reminders file: {error}"));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn send_system_toast(title: &str, body: &str) -> Result<(), String> {
    use tauri_winrt_notification::{Sound, Toast};
    let primary = Toast::new(WINDOWS_APP_ID)
        .title(title)
        .text1(body)
        .sound(Some(Sound::Default))
        .show();
    if primary.is_ok() {
        return Ok(());
    }
    Toast::new(Toast::POWERSHELL_APP_ID)
        .title(title)
        .text1(body)
        .sound(Some(Sound::Default))
        .show()
        .map_err(|error| format!("Windows notification failed: {error}"))
}

#[cfg(target_os = "windows")]
pub fn send_test_notification(language: &str) -> Result<bool, String> {
    let (title, body) = if language == "en" {
        (
            "HKUST Scheduler",
            "System event notifications are active.",
        )
    } else {
        (
            "HKUST Scheduler",
            "系统日程开始通知已就绪。",
        )
    };
    send_system_toast(title, body)?;
    Ok(true)
}

#[cfg(target_os = "android")]
pub fn send_test_notification(language: &str) -> Result<bool, String> {
    let (title, body) = if language == "en" {
        (
            "HKUST Scheduler",
            "System event notifications are active.",
        )
    } else {
        (
            "HKUST Scheduler",
            "系统日程开始通知已就绪。",
        )
    };
    crate::services::android_widget::send_test_notification(title, body)
}

#[cfg(not(any(target_os = "windows", target_os = "android")))]
pub fn send_test_notification(_language: &str) -> Result<bool, String> {
    Ok(false)
}

#[cfg(target_os = "windows")]
pub fn spawn_windows_reminder_loop(app: AppHandle) {
    // Hydrate cached events from reminders.json on startup so reminders work even
    // before the WebView finishes loading.
    if let Ok(dir) = app.path().app_data_dir() {
        if let Ok(raw) = std::fs::read_to_string(dir.join("reminders.json")) {
            if let Ok(parsed) = serde_json::from_str::<ReminderPayloadFile>(&raw) {
                if let Some(runtime) = app.try_state::<ReminderRuntime>() {
                    if let Ok(mut g) = runtime.events.lock() {
                        *g = parsed.events;
                    }
                    if let Ok(mut g) = runtime.language.lock() {
                        *g = parsed.language;
                    }
                }
            }
        }
    }

    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(20));
        loop {
            interval.tick().await;
            let app_clone = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                check_and_fire_windows(&app_clone);
            })
            .await;
        }
    });
}

#[cfg(target_os = "windows")]
fn check_and_fire_windows(app: &AppHandle) {
    let db = app.state::<Database>();
    let Ok(settings) = get_settings(&db) else {
        return;
    };
    if !settings.enabled || settings.lead_minutes.is_empty() {
        return;
    }
    let runtime = app.state::<ReminderRuntime>();
    let events = runtime.events.lock().map(|g| g.clone()).unwrap_or_default();
    let language = runtime
        .language
        .lock()
        .map(|g| if g.is_empty() { "zh".to_string() } else { g.clone() })
        .unwrap_or_else(|_| "zh".to_string());
    let now_ms = chrono::Utc::now().timestamp_millis();
    let grace_ms = 90_000i64;
    let is_zh = language != "en";

    let Ok(mut fired) = runtime.fired.lock() else {
        return;
    };
    fired.retain(|_, ts| now_ms - *ts < 48 * 3_600_000);

    for event in &events {
        if event.title.trim().is_empty() || event.start_millis <= 0 {
            continue;
        }
        for &lead in &settings.lead_minutes {
            let trigger_ms = event.start_millis - lead * 60_000;
            if trigger_ms > now_ms + 5_000 || trigger_ms < now_ms - grace_ms {
                continue;
            }
            let key = format!("{}:{}:{}", event.id, event.start_millis, lead);
            if fired.contains_key(&key) {
                continue;
            }
            let local_start = chrono::DateTime::from_timestamp_millis(event.start_millis)
                .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M").to_string())
                .unwrap_or_default();
            let lead_text = if lead <= 0 {
                if is_zh { "现在开始".to_string() } else { "Starting now".to_string() }
            } else if is_zh {
                format!("将在 {lead} 分钟后开始")
            } else {
                format!("Starts in {lead} min")
            };
            let mut body = if local_start.is_empty() {
                lead_text
            } else {
                format!("{lead_text} · {local_start}")
            };
            if !event.location.trim().is_empty() {
                body.push_str(" · ");
                body.push_str(event.location.trim());
            }
            if send_system_toast(event.title.trim(), &body).is_ok() {
                fired.insert(key, now_ms);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_multiple_reminder_lead_times() {
        let normalized = normalize_settings(ReminderSettings {
            enabled: true,
            lead_minutes: vec![30, 15, -5, 15, 0, 2000, 60],
            keep_alive_service: true,
        });
        assert_eq!(normalized.lead_minutes, vec![0, 15, 30, 60]);
    }
}
