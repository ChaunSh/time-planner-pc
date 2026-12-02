use serde::{Deserialize, Serialize};

/// A semester is the top-level ownership boundary for courses, sessions,
/// calendar events and Canvas deadlines. Historical semesters are never
/// overwritten when the active semester changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Semester {
    pub id: String,
    pub name: String,
    pub academic_year: String,
    pub start_date: String,
    pub end_date: String,
    pub is_archived: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSemesterInput {
    pub name: String,
    pub academic_year: String,
    pub start_date: String,
    pub end_date: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSemesterInput {
    pub id: String,
    pub name: String,
    pub academic_year: String,
    pub start_date: String,
    pub end_date: String,
}

/// Lightweight calendar entry returned by the dashboard query. The full
/// event model will grow in later migrations; keeping this shape stable now
/// lets the calendar shell render real database data.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub all_day: bool,
    pub event_type: String,
    pub completed: bool,
    pub location: Option<String>,
    pub description: Option<String>,
    pub repeat_pattern: Option<String>,
    pub repeat_until: Option<String>,
    pub course_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateEventInput {
    pub semester_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_at: String,
    pub end_at: String,
    pub all_day: bool,
    pub event_type: String,
    #[serde(default)]
    pub repeat_pattern: Option<String>,
    #[serde(default)]
    pub repeat_until: Option<String>,
    #[serde(default)]
    pub course_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEventInput {
    pub id: String,
    pub semester_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_at: String,
    pub end_at: String,
    pub all_day: bool,
    pub event_type: String,
    #[serde(default)]
    pub repeat_pattern: Option<String>,
    #[serde(default)]
    pub repeat_until: Option<String>,
    #[serde(default)]
    pub course_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityCounts {
    pub semesters: i64,
    pub courses: i64,
    pub class_sessions: i64,
    pub events: i64,
    pub deadlines: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardState {
    pub schema_version: i64,
    pub counts: EntityCounts,
    pub semesters: Vec<Semester>,
    pub upcoming_events: Vec<CalendarEvent>,
    pub active_semester_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassSession {
    pub id: String,
    pub course_id: String,
    pub weekday: i64,
    pub start_time: String,
    pub end_time: String,
    pub classroom: Option<String>,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    pub teaching_weeks: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: String,
    pub semester_id: String,
    pub code: Option<String>,
    pub name: String,
    pub section: Option<String>,
    pub component: Option<String>,
    pub credits: Option<f64>,
    pub grading_basis: Option<String>,
    pub instructor: Option<String>,
    pub color: Option<String>,
    pub notes: Option<String>,
    pub sessions: Vec<ClassSession>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseSessionInput {
    pub id: Option<String>,
    pub weekday: i64,
    pub start_time: String,
    pub end_time: String,
    pub classroom: Option<String>,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    pub teaching_weeks: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseWriteInput {
    pub code: Option<String>,
    pub name: String,
    pub section: Option<String>,
    pub component: Option<String>,
    pub credits: Option<f64>,
    pub grading_basis: Option<String>,
    pub instructor: Option<String>,
    pub color: Option<String>,
    pub notes: Option<String>,
    pub sessions: Vec<CourseSessionInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCourseInput {
    pub semester_id: String,
    #[serde(flatten)]
    pub course: CourseWriteInput,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCourseInput {
    pub id: String,
    #[serde(flatten)]
    pub course: CourseWriteInput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleException {
    pub id: String,
    pub class_session_id: String,
    pub course_id: String,
    pub original_date: String,
    pub exception_type: String,
    pub new_date: Option<String>,
    pub new_start_time: Option<String>,
    pub new_end_time: Option<String>,
    pub new_classroom: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateScheduleExceptionInput {
    pub class_session_id: String,
    pub original_date: String,
    pub exception_type: String,
    pub new_date: Option<String>,
    pub new_start_time: Option<String>,
    pub new_end_time: Option<String>,
    pub new_classroom: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemesterDate {
    pub id: String,
    pub semester_id: String,
    pub kind: String,
    pub start_date: String,
    pub end_date: String,
    pub title: String,
    pub notes: Option<String>,
    #[serde(default)]
    pub teaching_week: Option<i64>,
    #[serde(default)]
    pub weekday: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSemesterDateInput {
    pub semester_id: String,
    pub kind: String,
    pub start_date: String,
    pub end_date: String,
    pub title: String,
    pub notes: Option<String>,
    #[serde(default)]
    pub weekday: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSession {
    pub id: String,
    pub course_id: String,
    pub weekday: i64,
    pub start_time: String,
    pub end_time: String,
    pub classroom: Option<String>,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    pub recurrence_rule: Option<String>,
    pub teaching_weeks: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncCourse {
    pub id: String,
    pub semester_id: String,
    pub code: Option<String>,
    pub name: String,
    pub section: Option<String>,
    pub component: Option<String>,
    pub credits: Option<f64>,
    pub grading_basis: Option<String>,
    pub instructor: Option<String>,
    pub color: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub sessions: Vec<SyncSession>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncEvent {
    pub id: String,
    pub semester_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_at: String,
    pub end_at: String,
    pub all_day: bool,
    pub event_type: String,
    pub completed: bool,
    pub source: String,
    #[serde(default)]
    pub repeat_pattern: Option<String>,
    #[serde(default)]
    pub repeat_until: Option<String>,
    #[serde(default)]
    pub course_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDeadline {
    pub id: String,
    pub canvas_uid: String,
    pub title: String,
    pub course_name: Option<String>,
    pub due_at: Option<String>,
    pub description: Option<String>,
    pub submission_status: String,
    pub all_day: bool,
    pub cancelled: bool,
    pub timezone: Option<String>,
    #[serde(default)]
    pub due_override_at: Option<String>,
    #[serde(default)]
    pub planned_at: Option<String>,
    #[serde(default)]
    pub removed: bool,
    #[serde(default)]
    pub auto_completed: bool,
    #[serde(default)]
    pub auto_complete_suppressed: bool,
    #[serde(default)]
    pub source_url: Option<String>,
    pub last_synced_at: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDeletion {
    pub entity_type: String,
    pub entity_id: String,
    pub deleted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncBundle {
    pub schema_version: i64,
    pub generated_at: String,
    pub semesters: Vec<Semester>,
    pub courses: Vec<SyncCourse>,
    pub events: Vec<SyncEvent>,
    pub canvas_deadlines: Vec<SyncDeadline>,
    pub schedule_exceptions: Vec<ScheduleException>,
    pub semester_dates: Vec<SemesterDate>,
    pub deletions: Vec<SyncDeletion>,
    #[serde(default)]
    pub ai_results: Vec<SyncAiResult>,
}

/// Deliberately excludes source identifiers, email data and raw model input/output.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyncAiResult {
    pub id: String,
    pub kind: String,
    pub title_zh: String,
    pub title_en: String,
    pub description_zh: String,
    pub description_en: String,
    pub location_zh: String,
    pub location_en: String,
    pub importance: String,
    pub status: String,
    pub start_at: Option<String>,
    pub end_at: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncMergeSummary {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
    pub deleted: usize,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceIdentity {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct LanDiscovery {
    pub device_id: String,
    pub device_name: String,
    pub address: String,
    pub port: u16,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct LanServerInfo {
    pub device_id: String,
    pub device_name: String,
    pub port: u16,
    pub addresses: Vec<String>,
    pub fingerprint: String,
    pub pairing_code: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPeer {
    pub id: String,
    pub name: String,
    pub fingerprint: String,
    pub address: Option<String>,
    pub port: Option<i64>,
    pub paired_at: String,
    pub last_synced_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct PairLanInput {
    pub address: String,
    pub port: u16,
    pub code: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct LanSyncResult {
    pub peer_id: String,
    pub synced_at: String,
    pub summary: SyncMergeSummary,
    pub remote_summary: SyncMergeSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub base_url: String,
    pub model: String,
    pub has_api_key: bool,
    pub classification_rules: String,
    pub temperature: f64,
    pub timeout_seconds: u64,
    pub max_retries: u32,
    /// Opt-in background importance classification of newly cached mail.
    pub auto_classify_email: bool,
    /// Purpose value sent with every PDF upload to the Files API.
    pub file_purpose: String,
    /// Explicit confirmation that the selected model accepts file input.
    pub multimodal_model: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetAiConfigInput {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    #[serde(default)]
    pub classification_rules: Option<String>,
    #[serde(default)] pub temperature: Option<f64>,
    #[serde(default)] pub timeout_seconds: Option<u64>,
    #[serde(default)] pub max_retries: Option<u32>,
    #[serde(default)] pub auto_classify_email: Option<bool>,
    #[serde(default)] pub file_purpose: Option<String>,
    #[serde(default)] pub multimodal_model: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivitySuggestion {
    pub id: String,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_at: String,
    pub end_at: String,
    pub confidence: f64,
    pub status: String,
    pub created_at: String,
    pub reviewed_at: Option<String>,
    pub event_id: Option<String>,
    pub bilingual_json: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeTextInput {
    pub text: String,
    pub source_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiAnalysisResult {
    pub run_id: String,
    pub suggestions: Vec<ActivitySuggestion>,
    pub classification: AiClassification,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiClassification {
    pub id: String,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub importance: String,
    pub reason_zh: String,
    pub reason_en: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCleanupSummary {
    pub deleted_suggestions: usize,
    pub deleted_runs: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRun {
    pub id: String,
    pub provider: String,
    pub model: String,
    pub purpose: String,
    pub prompt_sha256: String,
    pub response_sha256: Option<String>,
    pub status: String,
    pub error_code: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct LanPeerRecord {    pub id: String,
    pub name: String,
    pub fingerprint: String,
    pub token_hash: Option<String>,
    pub address: Option<String>,
    pub port: Option<i64>,
    pub cert_pem: Option<String>,
    pub paired_at: String,
    pub last_synced_at: Option<String>,
    /// Cursor of the last remote snapshot merged locally (receive cursor).
    pub sync_cursor: Option<String>,
    /// Cursor asserted by the peer after it applied our last outgoing bundle.
    pub sent_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub imported_courses: usize,
    pub imported_sessions: usize,
    pub skipped_courses: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTodoInput {
    pub title: String,
    pub course_name: Option<String>,
    pub due_at: Option<String>,
    pub planned_at: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasDeadline {
    pub id: String,
    pub canvas_uid: String,
    pub title: String,
    pub course_name: Option<String>,
    pub due_at: Option<String>,
    pub description: Option<String>,
    pub submission_status: String,
    pub all_day: bool,
    pub cancelled: bool,
    pub timezone: Option<String>,
    /// User override for the real deadline. Takes precedence over the feed.
    pub due_override_at: Option<String>,
    /// When the user plans to work on it; calendars display this instead.
    pub planned_at: Option<String>,
    pub last_synced_at: String,
    pub removed: bool,
    pub auto_completed: bool,
    pub is_manual: bool,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasImportSummary {
    pub inserted: usize,
    pub updated: usize,
    pub cancelled: usize,
    pub warnings: Vec<String>,
}

/// The feed URL itself never leaves Rust. The frontend only receives the
/// non-secret host and synchronization metadata.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasFeedStatus {
    pub configured: bool,
    pub host: Option<String>,
    pub last_synced_at: Option<String>,
    pub auto_refresh_minutes: i64,
    pub secure_storage_available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasFeedSyncResult {
    pub summary: CanvasImportSummary,
    pub synced_at: String,
}

