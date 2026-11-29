use serde::Deserialize;
use serde_json::Value;
use tauri::Manager;
use tauri::{AppHandle, State};

use crate::database::Database;
use crate::models::{
    AppInfo, CalendarEvent, CanvasDeadline, CanvasFeedStatus, CanvasFeedSyncResult,
    ActivitySuggestion, AiAnalysisResult, AiCleanupSummary, AiConfig, AiRun, AnalyzeTextInput,
    CanvasImportSummary, Course, CreateCourseInput, CreateEventInput, CreateScheduleExceptionInput,
    CreateSemesterDateInput, CreateSemesterInput, DashboardState, DeviceIdentity, ImportSummary,
    LanDiscovery, LanPeer, LanServerInfo, LanSyncResult, PairLanInput, ScheduleException, Semester,
    SemesterDate, SetAiConfigInput, SyncBundle, SyncMergeSummary, UpdateCourseInput, UpdateEventInput,
    UpdateSemesterInput,
};
use crate::services::canvas::{parse_canvas_ics, CanvasParseResult};
use crate::services::canvas_feed;
use crate::services::lan::LanRuntime;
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
    db: State<'_, Database>,
    input: CreateSemesterInput,
) -> Result<Semester, String> {
    db.create_semester(input)
}

#[tauri::command]
pub fn update_semester(
    db: State<'_, Database>,
    input: UpdateSemesterInput,
) -> Result<Semester, String> {
    db.update_semester(input)
}

#[tauri::command]
pub fn set_active_semester(
    db: State<'_, Database>,
    semester_id: Option<String>,
) -> Result<(), String> {
    db.set_active_semester(semester_id)
}

#[tauri::command]
pub fn set_semester_archived(
    db: State<'_, Database>,
    semester_id: String,
    archived: bool,
) -> Result<(), String> {
    db.set_semester_archived(&semester_id, archived)
}

#[tauri::command]
pub fn delete_semester(db: State<'_, Database>, semester_id: String) -> Result<(), String> {
    db.delete_semester(&semester_id)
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
    db: State<'_, Database>,
    input: CreateCourseInput,
) -> Result<Course, String> {
    db.create_course(input)
}

#[tauri::command]
pub fn update_course(
    db: State<'_, Database>,
    input: UpdateCourseInput,
) -> Result<Course, String> {
    db.update_course(input)
}

#[tauri::command]
pub fn delete_course(db: State<'_, Database>, course_id: String) -> Result<(), String> {
    db.delete_course(&course_id)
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
    db: State<'_, Database>,
    input: CreateScheduleExceptionInput,
) -> Result<ScheduleException, String> {
    db.create_schedule_exception(input)
}

#[tauri::command]
pub fn delete_schedule_exception(
    db: State<'_, Database>,
    exception_id: String,
) -> Result<(), String> {
    db.delete_schedule_exception(&exception_id)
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
    db: State<'_, Database>,
    input: CreateSemesterDateInput,
) -> Result<SemesterDate, String> {
    db.create_semester_date(input)
}

#[tauri::command]
pub fn delete_semester_date(
    db: State<'_, Database>,
    date_id: String,
) -> Result<(), String> {
    db.delete_semester_date(&date_id)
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

#[tauri::command]
pub async fn start_lan_server(
    app: AppHandle,
    runtime: State<'_, LanRuntime>,
) -> Result<LanServerInfo, String> {
    crate::services::lan::start_server(app, &runtime).await
}

#[tauri::command]
pub fn stop_lan_server(runtime: State<'_, LanRuntime>) {
    crate::services::lan::stop_server(&runtime);
}

#[tauri::command]
pub fn lan_server_status(
    runtime: State<'_, LanRuntime>,
) -> Result<Option<LanServerInfo>, String> {
    crate::services::lan::server_status(&runtime)
}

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

#[tauri::command]
pub async fn pair_lan_device(
    app: AppHandle,
    input: PairLanInput,
) -> Result<LanPeer, String> {
    crate::services::lan::pair_remote(&app, input).await
}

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

#[tauri::command]
pub async fn start_mail_service(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::start(&app, &runtime)
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

#[tauri::command]
pub async fn stop_mail_service(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::stop(&runtime)
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

#[tauri::command]
pub fn mail_service_status(app: AppHandle) -> Value {
    let runtime = app.state::<MailRuntime>();
    crate::services::mail::status(&runtime)
}

#[tauri::command]
pub async fn mail_service_call(
    app: AppHandle,
    method: String,
    params: Option<Value>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<MailRuntime>();
        crate::services::mail::call(&runtime, &method, params.unwrap_or_else(|| Value::Object(Default::default())))
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))?
}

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

#[tauri::command]
pub async fn analyze_cached_email(
    app: AppHandle,
    db: State<'_, Database>,
    uid: String,
) -> Result<AiAnalysisResult, String> {
    let email = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        let uid = uid.clone();
        move || {
            let runtime = app.state::<MailRuntime>();
            crate::services::mail::call(
                &runtime,
                "read_cached_email",
                serde_json::json!({ "uid": uid }),
            )
        }
    })
    .await
    .map_err(|error| format!("Mail service task failed: {error}"))??;
    let text = email
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| "Cached email has no body text".to_string())?;
    crate::services::ai::analyze_email_text(&db, text, &uid).await
}

#[tauri::command]
pub fn get_ai_config(db: State<'_, Database>) -> Result<AiConfig, String> {
    crate::services::ai::get_config(&db)
}

#[tauri::command]
pub fn set_ai_config(
    db: State<'_, Database>,
    input: SetAiConfigInput,
) -> Result<AiConfig, String> {
    crate::services::ai::set_config(&db, input)
}

#[tauri::command]
pub async fn analyze_text(
    db: State<'_, Database>,
    input: AnalyzeTextInput,
) -> Result<AiAnalysisResult, String> {
    crate::services::ai::analyze_text(&db, input).await
}

#[tauri::command]
pub fn list_activity_suggestions(
    db: State<'_, Database>,
    status: Option<String>,
) -> Result<Vec<ActivitySuggestion>, String> {
    db.list_activity_suggestions(status.as_deref())
}

#[tauri::command]
pub fn accept_activity_suggestion(
    db: State<'_, Database>,
    suggestion_id: String,
) -> Result<ActivitySuggestion, String> {
    crate::services::ai::accept_suggestion(&db, &suggestion_id)
}

#[tauri::command]
pub fn reject_activity_suggestion(
    db: State<'_, Database>,
    suggestion_id: String,
) -> Result<ActivitySuggestion, String> {
    crate::services::ai::reject_suggestion(&db, &suggestion_id)
}

#[tauri::command]
pub fn list_ai_runs(db: State<'_, Database>, limit: Option<i64>) -> Result<Vec<AiRun>, String> {
    db.list_ai_runs(limit.unwrap_or(20).clamp(1, 100))
}

#[tauri::command]
pub fn cleanup_ai_data(
    db: State<'_, Database>,
    retention_days: i64,
) -> Result<AiCleanupSummary, String> {
    db.cleanup_ai_data(retention_days)
}

#[tauri::command]
pub async fn show_desktop_widget(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::show(&app)
}

#[tauri::command]
pub async fn hide_desktop_widget(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::hide(&app)
}

#[tauri::command]
pub async fn toggle_desktop_widget(app: AppHandle) -> Result<bool, String> {
    crate::services::widget::toggle(&app)
}

#[tauri::command]
pub async fn desktop_widget_visible(app: AppHandle) -> bool {
    crate::services::widget::is_visible(&app)
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), String> {
    crate::services::widget::open_main(&app)
}

#[tauri::command]
pub fn write_android_widget_snapshot(app: AppHandle, snapshot: Value) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let directory = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("Cannot resolve app data directory: {error}"))?;
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("Cannot create app data directory: {error}"))?;
        let serialized = serde_json::to_string(&snapshot)
            .map_err(|error| format!("Cannot encode widget snapshot: {error}"))?;
        std::fs::write(directory.join("widget.json"), serialized)
            .map_err(|error| format!("Cannot write widget snapshot: {error}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, snapshot);
        Ok(())
    }
}

#[tauri::command]
pub fn import_sis_courses(
    db: State<'_, Database>,
    input: ImportSisInput,
) -> Result<ImportSummary, String> {
    db.import_sis_courses(&input.semester_id, &input.courses)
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
    db: State<'_, Database>,
    input: CreateEventInput,
) -> Result<CalendarEvent, String> {
    db.create_event(input)
}

#[tauri::command]
pub fn update_event(
    db: State<'_, Database>,
    input: UpdateEventInput,
) -> Result<CalendarEvent, String> {
    db.update_event(input)
}

#[tauri::command]
pub fn set_event_completed(
    db: State<'_, Database>,
    event_id: String,
    completed: bool,
) -> Result<(), String> {
    db.set_event_completed(&event_id, completed)
}

#[tauri::command]
pub fn delete_event(db: State<'_, Database>, event_id: String) -> Result<(), String> {
    db.delete_event(&event_id)
}

#[tauri::command]
pub fn import_canvas_ics(
    db: State<'_, Database>,
    text: String,
) -> Result<CanvasImportSummary, String> {
    db.import_canvas_ics(&text)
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
pub fn set_canvas_submission(
    db: State<'_, Database>,
    deadline_id: String,
    submitted: bool,
) -> Result<(), String> {
    db.set_canvas_submission(&deadline_id, submitted)
}

#[tauri::command]
pub fn get_canvas_feed_status(db: State<'_, Database>) -> Result<CanvasFeedStatus, String> {
    canvas_feed::status(&db)
}

#[tauri::command]
pub fn save_canvas_feed_url(
    db: State<'_, Database>,
    url: String,
) -> Result<CanvasFeedStatus, String> {
    canvas_feed::save_url(&db, &url)
}

#[tauri::command]
pub fn clear_canvas_feed_url(db: State<'_, Database>) -> Result<CanvasFeedStatus, String> {
    canvas_feed::clear_url(&db)
}

#[tauri::command]
pub fn set_canvas_feed_refresh_minutes(
    db: State<'_, Database>,
    minutes: i64,
) -> Result<CanvasFeedStatus, String> {
    canvas_feed::set_refresh_minutes(&db, minutes)
}

#[tauri::command]
pub async fn sync_canvas_feed(
    db: State<'_, Database>,
) -> Result<CanvasFeedSyncResult, String> {
    canvas_feed::sync(db.inner()).await
}
