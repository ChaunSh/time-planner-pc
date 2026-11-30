use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};
use reqwest::Url;

use crate::database::Database;
use crate::models::{CanvasFeedStatus, CanvasFeedSyncResult};
use crate::services::secure_store;

pub const SETTING_LAST_SYNC: &str = "canvas_feed_last_sync";
pub const SETTING_REFRESH_MINUTES: &str = "canvas_feed_refresh_minutes";
const DEFAULT_REFRESH_MINUTES: i64 = 30;
const MAX_FEED_BYTES: usize = 12 * 1024 * 1024;
static SYNCING: AtomicBool = AtomicBool::new(false);

fn parse_feed_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Canvas feed URL cannot be empty".to_string());
    }
    if trimmed.len() > 4096 {
        return Err("Canvas feed URL is too long".to_string());
    }

    let url = Url::parse(trimmed)
        .map_err(|_| "Canvas feed URL is not a valid absolute URL".to_string())?;
    if url.scheme() != "https" {
        return Err("Canvas feed URL must use https".to_string());
    }
    if url.host_str().is_none() {
        return Err("Canvas feed URL must include a host".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Canvas feed URL must not embed a username or password".to_string());
    }
    Ok(url)
}

#[cfg(test)]
pub fn validate_feed_url(raw: &str) -> Result<String, String> {
    let url = parse_feed_url(raw)?;
    Ok(url.host_str().unwrap_or_default().to_string())
}

fn host_label(raw: &str) -> Option<String> {
    parse_feed_url(raw).ok()?.host_str().map(str::to_string)
}

fn same_https_origin(first: &Url, next: &Url) -> bool {
    first.scheme() == "https"
        && next.scheme() == "https"
        && first.host_str() == next.host_str()
        && first.port_or_known_default() == next.port_or_known_default()
        && next.username().is_empty()
        && next.password().is_none()
}

pub fn refresh_minutes(db: &Database) -> i64 {
    db.get_setting(SETTING_REFRESH_MINUTES)
        .ok()
        .flatten()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| (0..=1440).contains(value))
        .unwrap_or(DEFAULT_REFRESH_MINUTES)
}

pub fn status(db: &Database) -> Result<CanvasFeedStatus, String> {
    let url = secure_store::get_canvas_feed_url()?;
    Ok(CanvasFeedStatus {
        configured: url.is_some(),
        host: url.as_deref().and_then(host_label),
        last_synced_at: db.get_setting(SETTING_LAST_SYNC)?,
        auto_refresh_minutes: refresh_minutes(db),
        secure_storage_available: secure_store::available(),
    })
}

pub fn sync_due(status: &CanvasFeedStatus) -> bool {
    if !status.configured || status.auto_refresh_minutes <= 0 {
        return false;
    }
    let Some(last) = status
        .last_synced_at
        .as_deref()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
    else {
        return true;
    };
    let elapsed = Utc::now().signed_duration_since(last.with_timezone(&Utc));
    elapsed.num_minutes() >= status.auto_refresh_minutes
}

pub fn save_url(db: &Database, raw: &str) -> Result<CanvasFeedStatus, String> {
    if !secure_store::available() {
        return Err("Canvas feed URL storage is available on Windows only".to_string());
    }
    let url = parse_feed_url(raw)?;
    secure_store::set_canvas_feed_url(url.as_str())?;
    // A different feed must not inherit the previous feed's sync timestamp.
    db.delete_setting(SETTING_LAST_SYNC)?;
    status(db)
}

pub fn clear_url(db: &Database) -> Result<CanvasFeedStatus, String> {
    secure_store::clear_canvas_feed_url()?;
    db.delete_setting(SETTING_LAST_SYNC)?;
    status(db)
}

pub fn set_refresh_minutes(db: &Database, minutes: i64) -> Result<CanvasFeedStatus, String> {
    if !(0..=1440).contains(&minutes) {
        return Err("Canvas refresh interval must be between 0 and 1440 minutes".to_string());
    }
    db.set_setting(SETTING_REFRESH_MINUTES, &minutes.to_string())?;
    status(db)
}

async fn fetch_ics(url: &Url) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .user_agent("CoursePlanner/0.1 (Canvas calendar feed)")
        // Feed URLs are credentials. Do not let redirects transmit them over
        // HTTP or to a different origin, even transiently.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5
                || !attempt.previous().first().is_some_and(|first| same_https_origin(first, attempt.url()))
            {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| "Cannot initialize the network client".to_string())?;

    let mut response = client
        .get(url.clone())
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "Canvas feed request timed out".to_string()
            } else if error.is_connect() {
                "Cannot connect to the Canvas feed host".to_string()
            } else {
                "Canvas feed request failed".to_string()
            }
        })?;

    if !response.status().is_success() {
        return Err(format!(
            "Canvas feed returned HTTP {}; re-copy the Calendar Feed URL from Canvas",
            response.status().as_u16()
        ));
    }
    if response.url().scheme() != "https" {
        return Err("Canvas feed redirected to a non-HTTPS URL".to_string());
    }

    if response.content_length().unwrap_or(0) > MAX_FEED_BYTES as u64 {
        return Err("Canvas feed is too large".to_string());
    }

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await
        .map_err(|_| "Cannot read the Canvas feed response".to_string())? {
        if chunk.len() > MAX_FEED_BYTES.saturating_sub(bytes.len()) {
            return Err("Canvas feed is too large".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }

    let text = String::from_utf8(bytes)
        .map_err(|_| "Canvas feed is not valid UTF-8 text".to_string())?;
    let normalized = text.trim_start_matches('\u{feff}').trim_start();
    if !normalized.starts_with("BEGIN:VCALENDAR") {
        return Err(
            "Canvas feed did not return an ICS calendar; the link may have expired".to_string(),
        );
    }
    Ok(text)
}

pub async fn sync(db: &Database) -> Result<CanvasFeedSyncResult, String> {
    if SYNCING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("Canvas feed sync is already running".to_string());
    }

    let result = sync_inner(db).await;
    SYNCING.store(false, Ordering::Release);
    result
}

/// Windows-only background refresh. Android never receives the feed URL and
/// therefore never starts this task.
pub fn spawn_auto_refresh(app: tauri::AppHandle) {
    #[cfg(target_os = "windows")]
    {
        use tauri::{Emitter, Manager};

        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            loop {
                let wait_seconds = {
                    let db = app.state::<Database>();
                    match status(&db) {
                        Ok(state) if state.configured && sync_due(&state) => match sync(&db).await {
                            Ok(result) => {
                                let _ = app.emit("canvas-feed-synced", &result);
                                60
                            }
                            Err(message) => {
                                let _ = app.emit("canvas-feed-sync-failed", message);
                                300
                            }
                        },
                        _ => 60,
                    }
                };
                tokio::time::sleep(std::time::Duration::from_secs(wait_seconds)).await;
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

async fn sync_inner(db: &Database) -> Result<CanvasFeedSyncResult, String> {
    let raw = secure_store::get_canvas_feed_url()?
        .ok_or_else(|| "Canvas feed URL is not configured".to_string())?;
    let url = parse_feed_url(&raw)?;
    let text = fetch_ics(&url).await?;
    let summary = db.import_canvas_ics(&text)?;
    let synced_at = Utc::now().to_rfc3339();
    db.set_setting(SETTING_LAST_SYNC, &synced_at)?;
    Ok(CanvasFeedSyncResult {
        summary,
        synced_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_feed_urls() {
        assert_eq!(
            validate_feed_url("https://canvas.example.edu/feeds/calendars/user.ics?token=abc")
                .unwrap(),
            "canvas.example.edu"
        );
    }

    #[test]
    fn rejects_insecure_or_relative_urls() {
        assert!(validate_feed_url("http://canvas.example.edu/feed.ics").is_err());
        assert!(validate_feed_url("/feed.ics").is_err());
        assert!(validate_feed_url("https://user:pass@canvas.example.edu/feed.ics").is_err());
        assert!(validate_feed_url("").is_err());
    }

    #[test]
    fn redirects_must_stay_on_the_same_https_origin() {
        let original = Url::parse("https://canvas.example.edu/feed?token=secret").unwrap();
        for target in ["https://canvas.example.edu:443/new", "https://canvas.example.edu/new"] {
            assert!(same_https_origin(&original, &Url::parse(target).unwrap()));
        }
        for target in [
            "http://canvas.example.edu/new",
            "https://other.example.edu/new",
            "https://canvas.example.edu:8443/new",
            "https://user@canvas.example.edu/new",
        ] {
            assert!(!same_https_origin(&original, &Url::parse(target).unwrap()));
        }
    }
}
