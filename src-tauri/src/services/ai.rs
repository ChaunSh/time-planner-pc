use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::database::Database;
use crate::models::{
    ActivitySuggestion, AiAnalysisResult, AiConfig, AiRun, AnalyzeTextInput, CreateEventInput,
    SetAiConfigInput,
};
use crate::services::secure_store;

const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
const DEFAULT_MODEL: &str = "gpt-4o-mini";
const SYSTEM_PROMPT: &str = r#"You extract concrete calendar activities from email or message text.
Return ONLY a JSON object with this shape:
{"activities":[{"title":"...","description":"...","location":"...","startAt":"2026-09-01T09:00:00+08:00","endAt":"2026-09-01T10:00:00+08:00","confidence":0.9}]}
Rules:
- Only include activities with an explicit date or date range.
- Use ISO 8601 date-times with an offset. Never invent a date.
- title is short; description is optional; location is optional.
- confidence is between 0 and 1.
- If there are no activities, return {"activities":[]}.
- Do not include commentary outside the JSON object."#;

fn ensure_windows() -> Result<(), String> {
    if cfg!(target_os = "windows") {
        Ok(())
    } else {
        Err("AI is available on Windows only".to_string())
    }
}

fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn normalized_base_url(value: &str) -> Result<String, String> {
    let trimmed = value.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(trimmed).map_err(|_| "AI base URL is invalid".to_string())?;
    let local = matches!(url.host_str(), Some("localhost") | Some("127.0.0.1") | Some("::1"));
    if url.scheme() != "https" && !(url.scheme() == "http" && local) {
        return Err("AI base URL must use HTTPS (HTTP is allowed only for localhost)".to_string());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("AI base URL must not contain a query or fragment".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn get_config(db: &Database) -> Result<AiConfig, String> {
    ensure_windows()?;
    let base_url = db
        .get_setting("ai_base_url")?
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    let model = db
        .get_setting("ai_model")?
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_MODEL.to_string());
    Ok(AiConfig {
        base_url,
        model,
        has_api_key: secure_store::get_ai_api_key()?.is_some(),
    })
}

pub fn set_config(db: &Database, input: SetAiConfigInput) -> Result<AiConfig, String> {
    ensure_windows()?;
    let base_url = normalized_base_url(&input.base_url)?;
    let model = input.model.trim();
    if model.is_empty() || model.chars().count() > 120 {
        return Err("AI model must be between 1 and 120 characters".to_string());
    }
    db.set_setting("ai_base_url", &base_url)?;
    db.set_setting("ai_model", model)?;
    if let Some(key) = input.api_key {
        let key = key.trim();
        if key.is_empty() {
            secure_store::delete_ai_api_key()?;
        } else if key.len() > 4096 {
            return Err("AI API key is too long".to_string());
        } else {
            secure_store::set_ai_api_key(key)?;
        }
    }
    get_config(db)
}

pub async fn analyze_text(
    db: &Database,
    input: AnalyzeTextInput,
) -> Result<AiAnalysisResult, String> {
    analyze_text_with_source(db, &input.text, input.source_ref.as_deref(), "text").await
}

pub async fn analyze_email_text(
    db: &Database,
    text: &str,
    email_uid: &str,
) -> Result<AiAnalysisResult, String> {
    analyze_text_with_source(db, text, Some(email_uid), "email").await
}

async fn analyze_text_with_source(
    db: &Database,
    text: &str,
    source_ref: Option<&str>,
    source_kind: &str,
) -> Result<AiAnalysisResult, String> {
    ensure_windows()?;
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 20_000 {
        return Err("Analysis text must be between 1 and 20000 characters".to_string());
    }
    let key = secure_store::get_ai_api_key()?
        .ok_or_else(|| "AI API key is not configured".to_string())?;
    let config = get_config(db)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|_| "Cannot initialize AI client".to_string())?;
    let request_body = json!({
        "model": config.model,
        "temperature": 0.1,
        "messages": [
            { "role": "system", "content": SYSTEM_PROMPT },
            { "role": "user", "content": text }
        ]
    });
    let endpoint = format!("{}/chat/completions", config.base_url);
    let response = client
        .post(&endpoint)
        .bearer_auth(key)
        .json(&request_body)
        .send()
        .await;
    let run_id = Uuid::new_v4().to_string();
    let prompt_hash = hash(text);
    match response {
        Ok(response) if response.status().is_success() => {
            let value: Value = response
                .json()
                .await
                .map_err(|_| "AI provider returned invalid JSON".to_string())?;
            let content = value
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .ok_or_else(|| "AI provider response did not contain message content".to_string())?;
            let suggestions = parse_suggestions(content, source_ref, source_kind)?;
            let run = AiRun {
                id: run_id.clone(),
                provider: "openai-compatible".to_string(),
                model: config.model,
                purpose: "activity_extraction".to_string(),
                prompt_sha256: prompt_hash,
                response_sha256: Some(hash(content)),
                status: "success".to_string(),
                error_code: None,
                created_at: Utc::now().to_rfc3339(),
            };
            db.insert_ai_result(&run, &suggestions)?;
            Ok(AiAnalysisResult { run_id, suggestions })
        }
        Ok(response) => {
            let code = format!("http_{}", response.status().as_u16());
            record_failed_run(db, &run_id, &config.model, prompt_hash, &code)?;
            Err(format!("AI provider request failed ({code})"))
        }
        Err(_) => {
            record_failed_run(db, &run_id, &config.model, prompt_hash, "network_error")?;
            Err("Cannot reach the AI provider".to_string())
        }
    }
}

fn record_failed_run(
    db: &Database,
    run_id: &str,
    model: &str,
    prompt_hash: String,
    code: &str,
) -> Result<(), String> {
    db.insert_ai_result(
        &AiRun {
            id: run_id.to_string(),
            provider: "openai-compatible".to_string(),
            model: model.to_string(),
            purpose: "activity_extraction".to_string(),
            prompt_sha256: prompt_hash,
            response_sha256: None,
            status: "error".to_string(),
            error_code: Some(code.to_string()),
            created_at: Utc::now().to_rfc3339(),
        },
        &[],
    )
}

fn strip_code_fence(value: &str) -> &str {
    let trimmed = value.trim();
    if !trimmed.starts_with("```") {
        return trimmed;
    }
    trimmed
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim()
}

fn parse_suggestions(
    content: &str,
    source_ref: Option<&str>,
    source_kind: &str,
) -> Result<Vec<ActivitySuggestion>, String> {
    let value: Value = serde_json::from_str(strip_code_fence(content))
        .map_err(|_| "AI response was not valid activity JSON".to_string())?;
    let activities = value
        .get("activities")
        .and_then(Value::as_array)
        .ok_or_else(|| "AI response did not contain activities".to_string())?;
    let now = Utc::now().to_rfc3339();
    let mut suggestions = Vec::new();
    for activity in activities.iter().take(20) {
        let title = activity
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "AI activity is missing a title".to_string())?;
        let start_at = activity
            .get("startAt")
            .and_then(Value::as_str)
            .ok_or_else(|| "AI activity is missing a start time".to_string())?;
        let end_at = activity
            .get("endAt")
            .and_then(Value::as_str)
            .ok_or_else(|| "AI activity is missing an end time".to_string())?;
        let start = DateTime::parse_from_rfc3339(start_at)
            .map_err(|_| "AI activity start time is not ISO 8601".to_string())?;
        let end = DateTime::parse_from_rfc3339(end_at)
            .map_err(|_| "AI activity end time is not ISO 8601".to_string())?;
        if end <= start {
            return Err("AI activity end must be after start".to_string());
        }
        let confidence = activity
            .get("confidence")
            .and_then(Value::as_f64)
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        suggestions.push(ActivitySuggestion {
            id: Uuid::new_v4().to_string(),
            source_kind: source_kind.to_string(),
            source_ref: source_ref.map(str::to_string),
            title: title.chars().take(200).collect(),
            description: activity
                .get("description")
                .and_then(Value::as_str)
                .map(|value| value.chars().take(4000).collect()),
            location: activity
                .get("location")
                .and_then(Value::as_str)
                .map(|value| value.chars().take(300).collect()),
            start_at: start.to_rfc3339(),
            end_at: end.to_rfc3339(),
            confidence,
            status: "pending".to_string(),
            created_at: now.clone(),
            reviewed_at: None,
            event_id: None,
        });
    }
    Ok(suggestions)
}

pub fn accept_suggestion(db: &Database, suggestion_id: &str) -> Result<ActivitySuggestion, String> {
    ensure_windows()?;
    let suggestion = db.get_activity_suggestion(suggestion_id)?;
    if suggestion.status != "pending" {
        return Err("AI suggestion is already reviewed".to_string());
    }
    let event = db.create_event(CreateEventInput {
        semester_id: None,
        title: suggestion.title.clone(),
        description: suggestion.description.clone(),
        location: suggestion.location.clone(),
        start_at: suggestion.start_at.clone(),
        end_at: suggestion.end_at.clone(),
        all_day: false,
        event_type: "personal".to_string(),
    })?;
    if let Err(error) = db.mark_activity_suggestion(suggestion_id, "accepted", Some(&event.id)) {
        let _ = db.delete_event(&event.id);
        return Err(error);
    }
    db.get_activity_suggestion(suggestion_id)
}

pub fn reject_suggestion(db: &Database, suggestion_id: &str) -> Result<ActivitySuggestion, String> {
    ensure_windows()?;
    db.mark_activity_suggestion(suggestion_id, "rejected", None)?;
    db.get_activity_suggestion(suggestion_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_validates_activity_json() {
        let content = r#"{"activities":[{"title":"Project meeting","description":"Discuss milestones","location":"Room 3","startAt":"2026-09-01T09:00:00+08:00","endAt":"2026-09-01T10:00:00+08:00","confidence":0.92}]}"#;
        let suggestions = parse_suggestions(content, Some("test"), "text").expect("parse");
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].title, "Project meeting");
        assert_eq!(suggestions[0].status, "pending");
        assert_eq!(suggestions[0].source_ref.as_deref(), Some("test"));
    }

    #[test]
    fn accepts_fenced_json_and_rejects_invalid_ranges() {
        let fenced = "```json\n{\"activities\":[]}\n```";
        assert!(parse_suggestions(fenced, None, "text").expect("empty").is_empty());
        let invalid = r#"{"activities":[{"title":"Bad","startAt":"2026-09-01T10:00:00+08:00","endAt":"2026-09-01T09:00:00+08:00"}]}"#;
        assert!(parse_suggestions(invalid, None, "text").is_err());
    }

    #[test]
    fn normalizes_only_safe_ai_urls() {
        assert_eq!(
            normalized_base_url("https://api.example.com/v1/").expect("https"),
            "https://api.example.com/v1"
        );
        assert!(normalized_base_url("http://api.example.com/v1").is_err());
        assert!(normalized_base_url("http://127.0.0.1:8080/v1").is_ok());
    }
}
