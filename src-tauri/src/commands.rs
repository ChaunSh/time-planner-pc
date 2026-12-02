use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::database::Database;
use crate::models::{
    AppInfo, CalendarEvent, CanvasDeadline, CanvasImportSummary, Course, CreateCourseInput,
    CreateEventInput, CreateScheduleExceptionInput, CreateSemesterDateInput, CreateSemesterInput,
    DashboardState, DeviceIdentity, ImportSummary, LanPeer, ScheduleException, Semester,
    SemesterDate, SyncBundle, SyncMergeSummary, UpdateCourseInput, UpdateEventInput,
    UpdateSemesterInput,
};
#[cfg(target_os = "android")]
use crate::models::{LanDiscovery, LanSyncResult, PairLanInput};
#[cfg(any(target_os = "windows", target_os = "android"))]
use crate::models::{CanvasFeedStatus, CanvasFeedSyncResult};
#[cfg(target_os = "windows")]
use crate::models::{
    ActivitySuggestion, AiAnalysisResult, AiCleanupSummary, AiConfig, AiRun, AnalyzeTextInput,
    LanServerInfo, SetAiConfigInput,
};
use crate::services::canvas::{parse_canvas_ics, CanvasParseResult};
#[cfg(any(target_os = "windows", target_os = "android"))]
use crate::services::canvas_feed;
#[cfg(target_os = "windows")]
use crate::services::lan::LanRuntime;
#[cfg(target_os = "windows")]
use crate::services::mail::MailRuntime;
use crate::services::secure_store;
use crate::services::sis::{parse_sis_text, SisCourse, SisParseResult};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSisInput {
    pub semester_id: String,
    pub courses: Vec<SisCourse>,
}

#[tauri::command]
pub fn app_info(app: AppHandle, db: State<'_, Database>) -> Result<AppInfo, String> {
    let package = app.package_info();
    Ok(AppInfo {
        name: package.name.clone(),
        version: package.version.to_string(),
        platform: std::env::consts::OS.to_string(),
        schema_version: db.schema_version()?,
    })
}

#[tauri::command]
pub fn get_dashboard(db: State<'_, Database>) -> Result<DashboardState, String> {
    db.dashboard()
}

#[tauri::command]
pub fn list_semesters(db: State<'_, Database>) -> Result<Vec<Semester>, String> {
    db.list_semesters()
}

#[tauri::command]
pub fn create_semester(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateSemesterInput,
) -> Result<Semester, String> {
    let created = db.create_semester(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(created)
}

#[tauri::command]
pub fn update_semester(
    app: AppHandle,
    db: State<'_, Database>,
    input: UpdateSemesterInput,
) -> Result<Semester, String> {
    let updated = db.update_semester(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(updated)
}

#[tauri::command]
pub fn set_active_semester(
    app: AppHandle,
    db: State<'_, Database>,
    semester_id: Option<String>,
) -> Result<(), String> {
    db.set_active_semester(semester_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn set_semester_archived(
    app: AppHandle,
    db: State<'_, Database>,
    semester_id: String,
    archived: bool,
) -> Result<(), String> {
    db.set_semester_archived(&semester_id, archived)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn delete_semester(
    app: AppHandle,
    db: State<'_, Database>,
    semester_id: String,
) -> Result<(), String> {
    db.delete_semester(&semester_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

/// Parse copied SIS text without writing anything to the database. The
/// frontend shows the structured preview and warnings before confirmation.
#[tauri::command]
pub fn parse_sis_text_command(text: String) -> SisParseResult {
    parse_sis_text(&text)
}

#[tauri::command]
pub fn list_courses(
    db: State<'_, Database>,
    semester_id: String,
) -> Result<Vec<Course>, String> {
    db.list_courses(&semester_id)
}

#[tauri::command]
pub fn create_course(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateCourseInput,
) -> Result<Course, String> {
    let created = db.create_course(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(created)
}

#[tauri::command]
pub fn update_course(
    app: AppHandle,
    db: State<'_, Database>,
    input: UpdateCourseInput,
) -> Result<Course, String> {
    let updated = db.update_course(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(updated)
}

#[tauri::command]
pub fn delete_course(
    app: AppHandle,
    db: State<'_, Database>,
    course_id: String,
) -> Result<(), String> {
    db.delete_course(&course_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn list_schedule_exceptions(
    db: State<'_, Database>,
    semester_id: Option<String>,
) -> Result<Vec<ScheduleException>, String> {
    db.list_schedule_exceptions(semester_id.as_deref())
}

#[tauri::command]
pub fn create_schedule_exception(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateScheduleExceptionInput,
) -> Result<ScheduleException, String> {
    let created = db.create_schedule_exception(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(created)
}

#[tauri::command]
pub fn delete_schedule_exception(
    app: AppHandle,
    db: State<'_, Database>,
    exception_id: String,
) -> Result<(), String> {
    db.delete_schedule_exception(&exception_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn list_semester_dates(
    db: State<'_, Database>,
    semester_id: String,
) -> Result<Vec<SemesterDate>, String> {
    db.list_semester_dates(&semester_id)
}

#[tauri::command]
pub fn create_semester_date(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateSemesterDateInput,
) -> Result<SemesterDate, String> {
    let created = db.create_semester_date(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(created)
}

#[tauri::command]
pub fn delete_semester_date(
    app: AppHandle,
    db: State<'_, Database>,
    date_id: String,
) -> Result<(), String> {
    db.delete_semester_date(&date_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn export_sync_bundle(db: State<'_, Database>) -> Result<SyncBundle, String> {
    db.export_sync_bundle()
}

#[tauri::command]
pub fn export_sync_bundle_since(
    db: State<'_, Database>,
    cursor: Option<String>,
) -> Result<SyncBundle, String> {
    db.export_sync_bundle_since(cursor.as_deref())
}

#[tauri::command]
pub fn merge_sync_bundle(
    db: State<'_, Database>,
    bundle: SyncBundle,
) -> Result<SyncMergeSummary, String> {
    db.merge_sync_bundle(bundle)
}

#[tauri::command]
pub fn list_sync_conflicts(db: State<'_, Database>) -> Result<Vec<String>, String> {
    match db.get_setting("sync_pending_conflicts")? {
        Some(raw) => serde_json::from_str(&raw).map_err(|_| "Stored sync conflicts are invalid".to_string()),
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
pub fn clear_sync_conflicts(db: State<'_, Database>, acknowledged: Vec<String>) -> Result<Vec<String>, String> {
    db.acknowledge_sync_conflicts(&acknowledged)
}

#[tauri::command]
pub fn device_identity(db: State<'_, Database>) -> Result<DeviceIdentity, String> {
    db.device_identity()
}

#[tauri::command]
pub fn set_device_name(
    db: State<'_, Database>,
    name: String,
) -> Result<DeviceIdentity, String> {
    db.set_device_name(&name)
}

#[tauri::command]
pub fn list_lan_peers(db: State<'_, Database>) -> Result<Vec<LanPeer>, String> {
    db.list_lan_peers()
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn android_lan_auto_status(db: State<'_, Database>) -> Result<Value, String> {
    let enabled = db.get_setting("android_lan_auto_sync")?.as_deref() == Some("true");
    let last = db.get_setting("android_lan_auto_last")?;
    let (at, result) = last.as_deref().and_then(|v| v.split_once('|')).unwrap_or(("", ""));
    Ok(serde_json::json!({ "enabled": enabled, "lastAttempt": at, "lastResult": result }))
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn set_android_lan_auto_sync(db: State<'_, Database>, enabled: bool) -> Result<(), String> {
    db.set_setting("android_lan_auto_sync", if enabled { "true" } else { "false" })
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn start_lan_server(
    app: AppHandle,
    runtime: State<'_, LanRuntime>,
) -> Result<LanServerInfo, String> {
    crate::services::lan::start_server(app, &runtime).await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn stop_lan_server(runtime: State<'_, LanRuntime>) {
    crate::services::lan::stop_server(&runtime);
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn lan_server_status(
    runtime: State<'_, LanRuntime>,
) -> Result<Option<LanServerInfo>, String> {
    crate::services::lan::server_status(&runtime)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn refresh_lan_pairing_code(
    runtime: State<'_, LanRuntime>,
) -> Result<LanServerInfo, String> {
    crate::services::lan::refresh_pairing_code(&runtime)
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn discover_lan_peers(
    app: AppHandle,
    timeout_ms: Option<u64>,
) -> Result<Vec<LanDiscovery>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::lan::discover(&app, timeout_ms.unwrap_or(2500))
    })
    .await
    .map_err(|error| format!("LAN discovery task failed: {error}"))?
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn pair_lan_device(
    app: AppHandle,
    input: PairLanInput,
) -> Result<LanPeer, String> {
    crate::services::lan::pair_remote(&app, input).await
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn sync_lan_peer(
    app: AppHandle,
    peer_id: String,
) -> Result<LanSyncResult, String> {
    crate::services::lan::sync_peer(&app, &peer_id).await
}

#[tauri::command]
pub fn remove_lan_peer(
    db: State<'_, Database>,
    peer_id: String,
) -> Result<(), String> {
    secure_store::delete_named_secret(&format!("peer-token-{peer_id}"))?;
    db.delete_lan_peer(&peer_id)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn open_external_url(db: State<'_, Database>, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| "Invalid external URL")?;
    if parsed.scheme() != "https" {
        return Err("External URL must use HTTPS".to_string());
    }
    let host = parsed.host_str().ok_or("External URL has no host")?;
    let allowlisted_host = [
        "login.microsoft.com",
        "login.microsoftonline.com",
        "microsoft.com",
        "login.live.com",
        "outlook.office.com",
        "outlook.office365.com",
        "outlook.live.com",
        "outlook.cloud.microsoft",
    ]
    .contains(&host);
    let stored_canvas_url = if allowlisted_host {
        false
    } else {
        db.has_canvas_deadline_url(trimmed)? || db.has_canvas_deadline_url(parsed.as_str())?
    };
    if !allowlisted_host && !stored_canvas_url {
        return Err("External URL host is not allowed".to_string());
    }
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", parsed.as_str()])
        .spawn()
        .map_err(|_| "Cannot open the system browser".to_string())?;
    Ok(())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn open_external_url(db: State<'_, Database>, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| "Invalid external URL")?;
    if parsed.scheme() != "https" {
        return Err("External URL must use HTTPS".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("External URL has no host".to_string());
    }
    let stored_canvas_url =
        db.has_canvas_deadline_url(trimmed)? || db.has_canvas_deadline_url(parsed.as_str())?;
    if !stored_canvas_url {
        return Err("External URL host is not allowed".to_string());
    }
    crate::services::android_widget::open_external_url(parsed.as_str())
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn start_mail_service(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::start(&app, &runtime)
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn stop_mail_service(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::stop(&runtime)
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn mail_autostart_status(app: AppHandle) -> Result<bool, String> {
    crate::services::mail::autostart_status(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_mail_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    crate::services::mail::set_autostart(&app, enabled)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn app_autostart_status() -> Result<bool, String> {
    crate::services::mail::app_autostart_status()
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_app_autostart(enabled: bool) -> Result<bool, String> {
    crate::services::mail::set_app_autostart(enabled)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn mail_service_status(app: AppHandle) -> Value {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::status(&runtime)
    })
    .await
    .unwrap_or_else(|_| serde_json::json!({ "running": false }))
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn mail_service_call(
    app: AppHandle,
    method: String,
    params: Option<Value>,
) -> Result<Value, String> {
    // Message bodies are supplied only to the native AI pipeline. Do not let
    // the generic WebView IPC endpoint retrieve them directly.
    if !mail_method_available_to_webview(&method) {
        return Err("Cached message bodies are not available through this endpoint".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::call(&runtime, &method, params.unwrap_or_else(|| Value::Object(Default::default())))
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

#[cfg(target_os = "windows")]
fn mail_method_available_to_webview(method: &str) -> bool {
    matches!(method, "health" | "get_config" | "set_config" | "auth_status" |
        "start_auth" | "sign_out" | "sync_now" | "get_retention" | "set_retention" |
        "get_sync_status" | "set_sync_interval" | "cleanup" | "clear_cache" |
        "cache_stats" | "list_cached_emails")
}

#[cfg(all(test, target_os = "windows"))]
mod mail_endpoint_tests {
    #[test]
    fn generic_webview_endpoint_never_returns_message_bodies() {
        assert!(!super::mail_method_available_to_webview("read_cached_email"));
        assert!(!super::mail_method_available_to_webview("read_cached_attachment"));
        assert!(!super::mail_method_available_to_webview("read_cached_pdf_attachment"));
        assert!(!super::mail_method_available_to_webview("list_cached_attachments"));
        assert!(super::mail_method_available_to_webview("cache_stats"));
    }
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn list_cached_mail(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::call(
            &runtime,
            "list_cached_emails",
            serde_json::json!({ "limit": 20 }),
        )
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn analyze_cached_email(
    app: AppHandle,
    db: State<'_, Database>,
    uid: String,
) -> Result<AiAnalysisResult, String> {
    if let Some(cached) = crate::services::ai::get_cached_email_analysis(&db, &uid)? {
        return Ok(cached);
    }
    let email = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        let uid = uid.clone();
        move || {
            let runtime = app.state::<MailRuntime>();
            crate::services::mail::call(
                &runtime,
                "render_email_pdf",
                serde_json::json!({ "uid": uid }),
            )
        }
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))??;
    let pdf = email
        .get("pdfBase64")
        .and_then(Value::as_str)
        .ok_or_else(|| "Mail service did not return an email PDF".to_string())?;
    crate::services::ai::analyze_email_pdf(&db, pdf, &uid).await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn list_analyzed_email_uids(db: State<'_, Database>) -> Result<Vec<String>, String> {
    crate::services::ai::ensure_windows()?;
    db.list_analyzed_email_uids()
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn get_ai_config(db: State<'_, Database>) -> Result<AiConfig, String> {
    crate::services::ai::get_config(&db)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_ai_config(
    db: State<'_, Database>,
    input: SetAiConfigInput,
) -> Result<AiConfig, String> {
    crate::services::ai::set_config(&db, input)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn analyze_academic_pdf(
    db: State<'_, Database>,
    file_name: String,
    file_base64: String,
) -> Result<crate::services::ai_types::AcademicPdfAnalysis, String> {
    crate::services::ai::analyze_academic_pdf(&db, file_name, file_base64).await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn save_pdf_drafts(db: State<'_, Database>, drafts: Vec<crate::services::ai::PdfDraft>) -> Result<(), String> {
    crate::services::ai::ensure_windows()?;
    db.save_pdf_drafts(&drafts)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn list_pdf_drafts(db: State<'_, Database>) -> Result<Vec<crate::services::ai::PdfDraft>, String> {
    crate::services::ai::ensure_windows()?;
    db.list_pdf_drafts()
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn review_pdf_draft(db: State<'_, Database>, draft: crate::services::ai::PdfDraft, semester_id: Option<String>, language: String) -> Result<(), String> {
    crate::services::ai::ensure_windows()?;
    db.review_pdf_draft(&draft, semester_id.as_deref(), &language)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn apply_pdf_semester_boundary(db: State<'_, Database>, draft: crate::services::ai::PdfDraft, semester_id: String, expected_updated_at: String) -> Result<(), String> {
    crate::services::ai::ensure_windows()?;
    db.apply_pdf_semester_boundary(&draft, &semester_id, &expected_updated_at)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn apply_pdf_teaching_week(db: State<'_, Database>, draft: crate::services::ai::PdfDraft, semester_id: String, expected_updated_at: String, language: String) -> Result<(), String> {
    crate::services::ai::ensure_windows()?;
    db.apply_pdf_teaching_week(&draft, &semester_id, &expected_updated_at, &language)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn analyze_text(
    db: State<'_, Database>,
    input: AnalyzeTextInput,
) -> Result<AiAnalysisResult, String> {
    crate::services::ai::analyze_text(&db, input).await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn list_activity_suggestions(
    db: State<'_, Database>,
    status: Option<String>,
) -> Result<Vec<ActivitySuggestion>, String> {
    db.list_activity_suggestions(status.as_deref())
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn accept_activity_suggestion(
    app: AppHandle,
    db: State<'_, Database>,
    suggestion_id: String,
) -> Result<ActivitySuggestion, String> {
    let result = crate::services::ai::accept_suggestion(&db, &suggestion_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(result)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn accept_activity_suggestion_edit(
    app: AppHandle,
    db: State<'_, Database>,
    suggestion_id: String,
    input: CreateEventInput,
) -> Result<ActivitySuggestion, String> {
    crate::services::ai::ensure_windows()?;
    db.accept_ai_suggestion(&suggestion_id, input)?;
    let _ = app.emit("workspace-data-updated", ());
    db.get_activity_suggestion(&suggestion_id)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn reject_activity_suggestion(
    db: State<'_, Database>,
    suggestion_id: String,
) -> Result<ActivitySuggestion, String> {
    crate::services::ai::reject_suggestion(&db, &suggestion_id)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn list_ai_runs(db: State<'_, Database>, limit: Option<i64>) -> Result<Vec<AiRun>, String> {
    db.list_ai_runs(limit.unwrap_or(20).clamp(1, 100))
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn list_ai_classifications(db: State<'_, Database>) -> Result<Vec<crate::models::AiClassification>, String> {
    crate::services::ai::ensure_windows()?;
    db.list_ai_classifications()
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn list_synced_ai_results(db: State<'_, Database>) -> Result<Vec<crate::models::SyncAiResult>, String> {
    db.list_synced_ai_results()
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn cleanup_ai_data(
    db: State<'_, Database>,
    retention_days: i64,
) -> Result<AiCleanupSummary, String> {
    db.cleanup_ai_data(retention_days)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn show_desktop_widget(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::show(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn hide_desktop_widget(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::hide(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn toggle_desktop_widget(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::toggle(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn desktop_widget_visible(app: AppHandle) -> bool {
    crate::services::widget::is_visible(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn get_desktop_widget_options(app: AppHandle) -> Result<crate::services::widget::WidgetOptions, String> {
    crate::services::widget::options(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_desktop_widget_options(app: AppHandle, options: crate::services::widget::WidgetOptions) -> Result<crate::services::widget::WidgetOptions, String> {
    crate::services::widget::set_options(&app, options)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn get_desktop_widget_todo_config(app: AppHandle) -> Result<crate::services::widget::WidgetTodoConfig, String> {
    crate::services::widget::todo_config(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_desktop_widget_todo_config(
    app: AppHandle,
    config: crate::services::widget::WidgetTodoConfig,
) -> Result<crate::services::widget::WidgetTodoConfig, String> {
    crate::services::widget::set_todo_config(&app, config)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn list_desktop_widget_monitors(
    app: AppHandle,
) -> Result<Vec<crate::services::widget::WidgetMonitorInfo>, String> {
    crate::services::widget::list_monitors(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn snap_desktop_widget_corner(
    app: AppHandle,
    corner: String,
    monitor_index: Option<usize>,
) -> Result<(), String> {
    crate::services::widget::snap_to_corner(&app, &corner, monitor_index)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn get_desktop_widget_click_through(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::click_through(&app)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn set_desktop_widget_click_through(app: AppHandle, enabled: bool) -> Result<bool, String> {
    crate::services::widget::set_click_through(&app, enabled)
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), String> {
    crate::services::widget::open_main(&app)
}

#[cfg(target_os = "android")]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidWidgetConfig {
    pub mode: String,
    pub auto_days: i64,
    pub pinned_ids: Vec<String>,
    pub sync_content: bool,
    pub compact: bool,
}

#[cfg(target_os = "android")]
impl Default for AndroidWidgetConfig {
    fn default() -> Self {
        Self {
            mode: "hybrid".to_string(),
            auto_days: 7,
            pinned_ids: Vec::new(),
            sync_content: true,
            compact: false,
        }
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn take_android_widget_destination() -> Result<Option<i64>, String> {
    crate::services::android_widget::take_destination()
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn take_android_widget_page() -> Result<Option<String>, String> {
    crate::services::android_widget::take_page_destination()
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn write_android_widget_snapshot(app: AppHandle, snapshot: Value) -> Result<(), String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Cannot resolve app data directory: {error}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Cannot create app data directory: {error}"))?;
    let serialized = serde_json::to_string(&snapshot)
        .map_err(|error| format!("Cannot encode widget snapshot: {error}"))?;
    let temporary = directory.join(format!("widget-{}.tmp", uuid::Uuid::new_v4()));
    std::fs::write(&temporary, serialized)
        .map_err(|error| format!("Cannot write widget snapshot: {error}"))?;
    if let Err(error) = std::fs::rename(&temporary, directory.join("widget.json")) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("Cannot publish widget snapshot: {error}"));
    }
    let _ = crate::services::android_widget::refresh_widgets();
    Ok(())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn get_android_widget_config(db: State<'_, Database>) -> Result<AndroidWidgetConfig, String> {
    match db.get_setting("android_widget_config")? {
        Some(raw) => Ok(serde_json::from_str(&raw).unwrap_or_default()),
        None => Ok(AndroidWidgetConfig::default()),
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn set_android_widget_config(
    app: AppHandle,
    db: State<'_, Database>,
    mut config: AndroidWidgetConfig,
) -> Result<AndroidWidgetConfig, String> {
    if !matches!(config.mode.as_str(), "auto" | "manual" | "hybrid") {
        config.mode = "hybrid".to_string();
    }
    config.auto_days = config.auto_days.clamp(1, 60);
    let serialized = serde_json::to_string(&config)
        .map_err(|error| format!("Cannot encode widget config: {error}"))?;
    db.set_setting("android_widget_config", &serialized)?;
    let _ = app.emit("android-widget-config-updated", &config);
    Ok(config)
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn android_widget_status() -> Result<Value, String> {
    let (count, can_pin) = crate::services::android_widget::widget_status()?;
    Ok(serde_json::json!({ "count": count, "canPin": can_pin }))
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn request_pin_android_widget() -> Result<bool, String> {
    crate::services::android_widget::request_pin_widget()
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn get_android_dynamic_palette() -> Result<Option<Value>, String> {
    match crate::services::android_widget::read_dynamic_palette()? {
        Some(raw) => serde_json::from_str(&raw)
            .map(Some)
            .map_err(|error| format!("Invalid Android dynamic palette: {error}")),
        None => Ok(None),
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn set_android_system_bars(surface_hex: String, is_dark: bool) -> Result<(), String> {
    let trimmed = surface_hex.trim();
    if trimmed.len() != 7
        || !trimmed.starts_with('#')
        || !trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Invalid surface color hex".to_string());
    }
    crate::services::android_widget::set_system_bars(trimmed, is_dark)
}

#[tauri::command]
pub fn import_sis_courses(
    app: AppHandle,
    db: State<'_, Database>,
    input: ImportSisInput,
) -> Result<ImportSummary, String> {
    let summary = db.import_sis_courses(&input.semester_id, &input.courses)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(summary)
}

#[tauri::command]
pub fn list_events(
    db: State<'_, Database>,
    semester_id: Option<String>,
) -> Result<Vec<CalendarEvent>, String> {
    db.list_events(semester_id.as_deref())
}

#[tauri::command]
pub fn create_event(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateEventInput,
) -> Result<CalendarEvent, String> {
    let created = db.create_event(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(created)
}

#[tauri::command]
pub fn update_event(
    app: AppHandle,
    db: State<'_, Database>,
    input: UpdateEventInput,
) -> Result<CalendarEvent, String> {
    let updated = db.update_event(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(updated)
}

#[tauri::command]
pub fn set_event_completed(
    app: AppHandle,
    db: State<'_, Database>,
    event_id: String,
    completed: bool,
) -> Result<(), String> {
    db.set_event_completed(&event_id, completed)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn delete_event(
    app: AppHandle,
    db: State<'_, Database>,
    event_id: String,
) -> Result<(), String> {
    db.delete_event(&event_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn import_canvas_ics(
    app: AppHandle,
    db: State<'_, Database>,
    text: String,
) -> Result<CanvasImportSummary, String> {
    let summary = db.import_canvas_ics(&text)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(summary)
}

#[tauri::command]
pub fn parse_canvas_ics_command(text: String) -> CanvasParseResult {
    parse_canvas_ics(&text)
}

#[tauri::command]
pub fn list_canvas_deadlines(
    db: State<'_, Database>,
    include_cancelled: Option<bool>,
) -> Result<Vec<CanvasDeadline>, String> {
    db.list_canvas_deadlines(include_cancelled.unwrap_or(false))
}

#[tauri::command]
pub fn set_canvas_deadline_times(
    app: AppHandle,
    db: State<'_, Database>,
    deadline_id: String,
    due_override_at: Option<String>,
    planned_at: Option<String>,
) -> Result<(), String> {
    db.set_canvas_deadline_times(&deadline_id, due_override_at, planned_at)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn set_canvas_submission(
    app: AppHandle,
    db: State<'_, Database>,
    deadline_id: String,
    submitted: bool,
) -> Result<(), String> {
    db.set_canvas_submission(&deadline_id, submitted)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn create_todo_item(
    app: AppHandle,
    db: State<'_, Database>,
    input: crate::models::CreateTodoInput,
) -> Result<CanvasDeadline, String> {
    let created = db.create_todo_item(input)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(created)
}

#[tauri::command]
pub fn set_todo_removed(
    app: AppHandle,
    db: State<'_, Database>,
    deadline_id: String,
    removed: bool,
) -> Result<(), String> {
    db.set_todo_removed(&deadline_id, removed)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn delete_todo_permanently(
    app: AppHandle,
    db: State<'_, Database>,
    deadline_id: String,
) -> Result<(), String> {
    db.delete_todo_permanently(&deadline_id)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(())
}

#[tauri::command]
pub fn get_canvas_auto_complete(db: State<'_, Database>) -> Result<bool, String> {
    db.get_canvas_auto_complete()
}

#[tauri::command]
pub fn set_canvas_auto_complete(
    app: AppHandle,
    db: State<'_, Database>,
    enabled: bool,
) -> Result<usize, String> {
    let count = db.set_canvas_auto_complete(enabled)?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(count)
}

#[cfg(any(target_os = "windows", target_os = "android"))]
#[tauri::command]
pub fn get_canvas_feed_status(db: State<'_, Database>) -> Result<CanvasFeedStatus, String> {
    canvas_feed::status(&db)
}

#[cfg(any(target_os = "windows", target_os = "android"))]
#[tauri::command]
pub fn save_canvas_feed_url(
    db: State<'_, Database>,
    url: String,
) -> Result<CanvasFeedStatus, String> {
    canvas_feed::save_url(&db, &url)
}

#[cfg(any(target_os = "windows", target_os = "android"))]
#[tauri::command]
pub fn clear_canvas_feed_url(db: State<'_, Database>) -> Result<CanvasFeedStatus, String> {
    canvas_feed::clear_url(&db)
}

#[cfg(any(target_os = "windows", target_os = "android"))]
#[tauri::command]
pub fn set_canvas_feed_refresh_minutes(
    db: State<'_, Database>,
    minutes: i64,
) -> Result<CanvasFeedStatus, String> {
    canvas_feed::set_refresh_minutes(&db, minutes)
}

#[cfg(any(target_os = "windows", target_os = "android"))]
#[tauri::command]
pub async fn sync_canvas_feed(app: AppHandle) -> Result<CanvasFeedSyncResult, String> {
    let result = canvas_feed::sync(&app).await?;
    let _ = app.emit("workspace-data-updated", ());
    Ok(result)
}

#[tauri::command]
pub fn get_reminder_settings(
    db: State<'_, Database>,
) -> Result<crate::services::notifications::ReminderSettings, String> {
    crate::services::notifications::get_settings(&db)
}

#[tauri::command]
pub fn set_reminder_settings(
    app: AppHandle,
    db: State<'_, Database>,
    settings: crate::services::notifications::ReminderSettings,
) -> Result<crate::services::notifications::ReminderSettings, String> {
    crate::services::notifications::set_settings(&app, &db, settings)
}

#[tauri::command]
pub fn sync_reminder_schedule(
    app: AppHandle,
    db: State<'_, Database>,
    events: Vec<crate::services::notifications::ReminderEvent>,
    language: Option<String>,
) -> Result<(), String> {
    crate::services::notifications::sync_schedule(
        &app,
        &db,
        events,
        language.unwrap_or_else(|| "zh".to_string()),
    )
}

#[tauri::command]
pub fn send_test_notification(language: Option<String>) -> Result<bool, String> {
    crate::services::notifications::send_test_notification(
        language.as_deref().unwrap_or("zh"),
    )
}

#[tauri::command]
pub fn notification_permission_status() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        crate::services::android_widget::has_notification_permission()
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(true)
    }
}

#[tauri::command]
pub async fn request_notification_permission() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        tauri::async_runtime::spawn_blocking(
            crate::services::android_widget::request_notification_permission,
        )
        .await
        .map_err(|error| format!("Notification permission request failed: {error}"))?
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(true)
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn scan_lan_pairing_qr() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(crate::services::android_widget::scan_qr_code)
        .await
        .map_err(|error| format!("QR scan task failed: {error}"))?
}
