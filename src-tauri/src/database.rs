use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::sync::Mutex;

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::models::{
    ActivitySuggestion, AiCleanupSummary, AiRun, CalendarEvent, CanvasDeadline, CanvasImportSummary,
    ClassSession, Course, CourseSessionInput, CourseWriteInput, CreateCourseInput,
    CreateEventInput, CreateScheduleExceptionInput, CreateSemesterDateInput, CreateSemesterInput,
    DashboardState, DeviceIdentity, EntityCounts, ImportSummary, LanPeer, LanPeerRecord,
    ScheduleException, Semester, SemesterDate, SyncBundle, SyncCourse, SyncDeadline, SyncDeletion,
    SyncAiResult, SyncEvent, SyncMergeSummary, SyncSession, UpdateCourseInput, UpdateEventInput,
    UpdateSemesterInput,
};
use crate::services::canvas::parse_canvas_ics;
use crate::services::sis::SisCourse;

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE semesters (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    academic_year TEXT NOT NULL,
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    is_archived INTEGER NOT NULL DEFAULT 0 CHECK (is_archived IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX idx_semesters_name_year ON semesters(name, academic_year);

CREATE TABLE courses (
    id TEXT PRIMARY KEY NOT NULL,
    semester_id TEXT NOT NULL REFERENCES semesters(id) ON DELETE CASCADE,
    code TEXT,
    name TEXT NOT NULL,
    section TEXT,
    component TEXT,
    credits REAL,
    grading_basis TEXT,
    instructor TEXT,
    color TEXT,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_courses_semester ON courses(semester_id);

CREATE TABLE class_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    course_id TEXT NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
    weekday INTEGER NOT NULL CHECK (weekday BETWEEN 1 AND 7),
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    classroom TEXT,
    first_date TEXT,
    last_date TEXT,
    recurrence_rule TEXT,
    teaching_weeks TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_class_sessions_course ON class_sessions(course_id);

CREATE TABLE calendar_events (
    id TEXT PRIMARY KEY NOT NULL,
    semester_id TEXT REFERENCES semesters(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    description TEXT,
    location TEXT,
    start_at TEXT NOT NULL,
    end_at TEXT NOT NULL,
    all_day INTEGER NOT NULL DEFAULT 0 CHECK (all_day IN (0, 1)),
    event_type TEXT NOT NULL DEFAULT 'personal',
    completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1)),
    source TEXT NOT NULL DEFAULT 'local',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_calendar_events_start ON calendar_events(start_at);
CREATE INDEX idx_calendar_events_semester ON calendar_events(semester_id);

CREATE TABLE canvas_deadlines (
    id TEXT PRIMARY KEY NOT NULL,
    canvas_uid TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    course_name TEXT,
    due_at TEXT,
    description TEXT,
    submission_status TEXT NOT NULL DEFAULT 'not_submitted'
        CHECK (submission_status IN ('not_submitted', 'submitted')),
    last_synced_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_canvas_deadlines_due ON canvas_deadlines(due_at);

CREATE TABLE app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
"#, r#"
ALTER TABLE canvas_deadlines ADD COLUMN all_day INTEGER NOT NULL DEFAULT 0;
ALTER TABLE canvas_deadlines ADD COLUMN is_cancelled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE canvas_deadlines ADD COLUMN timezone TEXT;
CREATE INDEX idx_canvas_deadlines_cancelled ON canvas_deadlines(is_cancelled);
"#, r#"
UPDATE class_sessions
SET teaching_weeks = 'all'
WHERE teaching_weeks IS NULL OR TRIM(teaching_weeks) = '' OR TRIM(teaching_weeks) = '[]';
"#, r#"
CREATE TABLE schedule_exceptions (
    id TEXT PRIMARY KEY NOT NULL,
    class_session_id TEXT NOT NULL REFERENCES class_sessions(id) ON DELETE CASCADE,
    original_date TEXT NOT NULL,
    exception_type TEXT NOT NULL
        CHECK (exception_type IN ('cancelled', 'moved', 'makeup')),
    new_date TEXT,
    new_start_time TEXT,
    new_end_time TEXT,
    new_classroom TEXT,
    note TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(class_session_id, original_date)
);
CREATE INDEX idx_schedule_exceptions_session ON schedule_exceptions(class_session_id);
CREATE INDEX idx_schedule_exceptions_original ON schedule_exceptions(original_date);
"#, r#"
CREATE TABLE semester_dates (
    id TEXT PRIMARY KEY NOT NULL,
    semester_id TEXT NOT NULL REFERENCES semesters(id) ON DELETE CASCADE,
    kind TEXT NOT NULL
        CHECK (kind IN ('holiday', 'special_teaching', 'exam', 'academic')),
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    title TEXT NOT NULL,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_semester_dates_semester ON semester_dates(semester_id);
CREATE INDEX idx_semester_dates_start ON semester_dates(start_date);
"#, r#"
CREATE TABLE sync_deletions (
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    deleted_at TEXT NOT NULL,
    PRIMARY KEY (entity_type, entity_id)
);
CREATE INDEX idx_sync_deletions_deleted ON sync_deletions(deleted_at);
"#, r#"
CREATE TABLE lan_peers (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    token_hash TEXT,
    address TEXT,
    port INTEGER,
    cert_pem TEXT,
    paired_at TEXT NOT NULL,
    last_synced_at TEXT
);
"#, r#"
ALTER TABLE lan_peers ADD COLUMN sync_cursor TEXT;
"#, r#"
CREATE TABLE ai_activity_suggestions (
    id TEXT PRIMARY KEY NOT NULL,
    source_kind TEXT NOT NULL,
    source_ref TEXT,
    title TEXT NOT NULL,
    description TEXT,
    location TEXT,
    start_at TEXT NOT NULL,
    end_at TEXT NOT NULL,
    confidence REAL NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT NOT NULL,
    reviewed_at TEXT,
    event_id TEXT
);
CREATE INDEX idx_ai_suggestions_status ON ai_activity_suggestions(status, created_at);
CREATE TABLE ai_runs (
    id TEXT PRIMARY KEY NOT NULL,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    purpose TEXT NOT NULL,
    prompt_sha256 TEXT NOT NULL,
    response_sha256 TEXT,
    status TEXT NOT NULL,
    error_code TEXT,
    created_at TEXT NOT NULL
);
"#, r#"
CREATE TABLE ai_pdf_drafts (
    id TEXT PRIMARY KEY NOT NULL,
    data_json TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'rejected')),
    created_at TEXT NOT NULL,
    reviewed_at TEXT,
    semester_date_id TEXT
);
CREATE INDEX idx_pdf_drafts_status ON ai_pdf_drafts(status, created_at);
"#, r#"
ALTER TABLE semester_dates ADD COLUMN teaching_week INTEGER CHECK (teaching_week BETWEEN 1 AND 60);
CREATE INDEX idx_semester_dates_teaching_week ON semester_dates(semester_id, teaching_week);
"#, r#"
ALTER TABLE ai_activity_suggestions ADD COLUMN bilingual_json TEXT;
"#, r#"
CREATE TABLE ai_classifications (
    id TEXT PRIMARY KEY NOT NULL,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('text','email')),
    importance TEXT NOT NULL CHECK (importance IN ('high','medium','low')),
    reason_zh TEXT NOT NULL,
    reason_en TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_ai_classifications_created ON ai_classifications(created_at);
"#, r#"
ALTER TABLE ai_classifications ADD COLUMN source_ref TEXT;
"#, r#"
CREATE TABLE synced_ai_results (id TEXT PRIMARY KEY NOT NULL, data_json TEXT NOT NULL, updated_at TEXT NOT NULL);
"#, r#"
ALTER TABLE lan_peers ADD COLUMN sent_cursor TEXT;
"#, r#"
CREATE TABLE sync_changes (
    revision INTEGER PRIMARY KEY AUTOINCREMENT,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    operation TEXT NOT NULL CHECK (operation IN ('upsert', 'delete')),
    changed_at TEXT NOT NULL,
    parent_id TEXT
);
CREATE INDEX idx_sync_changes_entity ON sync_changes(entity_type, entity_id, revision);
CREATE INDEX idx_sync_changes_revision ON sync_changes(revision);

CREATE TRIGGER trg_sync_semesters_insert AFTER INSERT ON semesters BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('semester', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_semesters_update AFTER UPDATE ON semesters BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('semester', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_semesters_delete AFTER DELETE ON semesters BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('semester', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_courses_insert AFTER INSERT ON courses BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('course', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_courses_update AFTER UPDATE ON courses BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('course', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_courses_delete AFTER DELETE ON courses BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('course', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_sessions_insert AFTER INSERT ON class_sessions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at, parent_id)
    VALUES ('course', NEW.course_id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), NEW.id);
END;
CREATE TRIGGER trg_sync_sessions_update AFTER UPDATE ON class_sessions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at, parent_id)
    VALUES ('course', NEW.course_id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), NEW.id);
END;
CREATE TRIGGER trg_sync_sessions_delete AFTER DELETE ON class_sessions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at, parent_id)
    VALUES ('course', OLD.course_id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), OLD.id);
END;

CREATE TRIGGER trg_sync_exceptions_insert AFTER INSERT ON schedule_exceptions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('schedule_exception', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_exceptions_update AFTER UPDATE ON schedule_exceptions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('schedule_exception', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_exceptions_delete AFTER DELETE ON schedule_exceptions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('schedule_exception', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_semester_dates_insert AFTER INSERT ON semester_dates BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('semester_date', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_semester_dates_update AFTER UPDATE ON semester_dates BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('semester_date', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_semester_dates_delete AFTER DELETE ON semester_dates BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('semester_date', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_events_insert AFTER INSERT ON calendar_events BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('event', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_events_update AFTER UPDATE ON calendar_events BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('event', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_events_delete AFTER DELETE ON calendar_events BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('event', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_deadlines_insert AFTER INSERT ON canvas_deadlines BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('deadline', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_deadlines_update AFTER UPDATE ON canvas_deadlines BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('deadline', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_deadlines_delete AFTER DELETE ON canvas_deadlines BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('deadline', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_ai_results_insert AFTER INSERT ON synced_ai_results BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('ai_result', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_ai_results_update AFTER UPDATE ON synced_ai_results BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('ai_result', NEW.id, 'upsert', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;
CREATE TRIGGER trg_sync_ai_results_delete AFTER DELETE ON synced_ai_results BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES ('ai_result', OLD.id, 'delete', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
END;

CREATE TRIGGER trg_sync_deletions_insert AFTER INSERT ON sync_deletions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES (NEW.entity_type, NEW.entity_id, 'delete', NEW.deleted_at);
END;
CREATE TRIGGER trg_sync_deletions_update AFTER UPDATE OF deleted_at ON sync_deletions BEGIN
    INSERT INTO sync_changes (entity_type, entity_id, operation, changed_at)
    VALUES (NEW.entity_type, NEW.entity_id, 'delete', NEW.deleted_at);
END;
"#, r#"
ALTER TABLE canvas_deadlines ADD COLUMN due_override_at TEXT;
ALTER TABLE canvas_deadlines ADD COLUMN planned_at TEXT;
"#];

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(app: &AppHandle) -> Result<Self, String> {
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("Cannot resolve application data directory: {error}"))?;
        fs::create_dir_all(&data_dir)
            .map_err(|error| format!("Cannot create application data directory: {error}"))?;

        let db_path = data_dir.join("course_planner.sqlite3");
        let mut conn = Connection::open(&db_path)
            .map_err(|error| format!("Cannot open local database: {error}"))?;

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|error| format!("Cannot configure local database: {error}"))?;

        migrate(&mut conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn schema_version(&self) -> Result<i64, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        current_schema_version(&conn)
    }

    #[cfg(target_os = "windows")]
    pub fn save_pdf_drafts(&self, drafts: &[crate::services::ai_types::PdfDraft]) -> Result<(), String> {
        if drafts.len() > 100 { return Err("Too many PDF drafts".into()); }
        for draft in drafts { crate::services::ai_types::validate_pdf_draft(draft)?; }
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let tx = conn.transaction().map_err(|e| format!("Cannot start PDF draft transaction: {e}"))?;
        for draft in drafts {
            let data = serde_json::to_string(draft).map_err(|_| "Cannot encode PDF draft")?;
            tx.execute("INSERT OR IGNORE INTO ai_pdf_drafts (id, data_json, status, created_at) VALUES (?1, ?2, 'pending', ?3)",
                params![draft.id, data, Utc::now().to_rfc3339()]).map_err(|e| format!("Cannot save PDF draft: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Cannot commit PDF drafts: {e}"))
    }

    #[cfg(target_os = "windows")]
    pub fn list_pdf_drafts(&self) -> Result<Vec<crate::services::ai_types::PdfDraft>, String> {
        let conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let mut stmt = conn.prepare("SELECT data_json FROM ai_pdf_drafts WHERE status='pending' ORDER BY created_at, id")
            .map_err(|e| format!("Cannot list PDF drafts: {e}"))?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).map_err(|e| format!("Cannot read PDF drafts: {e}"))?;
        rows.map(|row| {
            let raw = row.map_err(|e| format!("Cannot read PDF draft: {e}"))?;
            serde_json::from_str(&raw).map_err(|_| "Stored PDF draft is invalid".to_string())
        }).collect()
    }

    #[cfg(target_os = "windows")]
    pub fn review_pdf_draft(&self, draft: &crate::services::ai_types::PdfDraft, semester_id: Option<&str>, language: &str) -> Result<(), String> {
        if semester_id.is_some() { crate::services::ai_types::validate_pdf_draft(draft)?; }
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let tx = conn.transaction().map_err(|e| format!("Cannot start PDF review: {e}"))?;
        let stored: Option<(String, String)> = tx.query_row("SELECT status, data_json FROM ai_pdf_drafts WHERE id=?1", params![draft.id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional().map_err(|e| format!("Cannot read PDF review status: {e}"))?;
        let (status, stored_json) = stored.ok_or("PDF draft is missing or already reviewed")?;
        if status != "pending" { return Err("PDF draft is missing or already reviewed".into()); }
        let now = Utc::now().to_rfc3339();
        let result_id = if let Some(semester_id) = semester_id {
            let entry = &draft.data;
            if entry.kind == "semester_start" || entry.kind == "semester_end" || entry.kind == "teaching_week" { return Err("Semester boundaries and teaching weeks require explicit confirmation".into()); }
            let title = if language == "zh" { &entry.title.zh } else if language == "en" { &entry.title.en } else { return Err("Unsupported language".into()) };
            if title.trim().is_empty() || title.chars().count() > 120 { return Err("Academic date title must be between 1 and 120 characters".into()); }
            let kind = match entry.kind.as_str() { "holiday" | "special_teaching" | "exam" => entry.kind.as_str(), _ => "academic" };
            let notes = format!("PDF: {}, p.{}; type: {}\n中文: {} — {}\nEnglish: {} — {}", draft.source_name, entry.page, entry.kind, entry.title.zh, entry.description.zh, entry.title.en, entry.description.en);
            let notes: String = notes.chars().take(1000).collect();
            let id = Uuid::new_v4().to_string();
            tx.execute("INSERT INTO semester_dates (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
                params![id, semester_id, kind, entry.start_date, entry.end_date, title.trim(), notes, now])
                .map_err(|e| format!("Cannot create academic date: {e}"))?;
            Some(id)
        } else { None };
        let json = if result_id.is_some() { serde_json::to_string(draft).map_err(|_| "Cannot encode reviewed PDF draft")? } else { stored_json };
        tx.execute("UPDATE ai_pdf_drafts SET status=?2, reviewed_at=?3, semester_date_id=?4, data_json=?5 WHERE id=?1 AND status='pending'",
            params![draft.id, if result_id.is_some() {"accepted"} else {"rejected"}, now, result_id, json])
            .map_err(|e| format!("Cannot save PDF review: {e}"))?;
        tx.commit().map_err(|e| format!("Cannot commit PDF review: {e}"))
    }

    #[cfg(target_os = "windows")]
    pub fn apply_pdf_semester_boundary(&self, draft: &crate::services::ai_types::PdfDraft, semester_id: &str, expected_updated_at: &str) -> Result<(), String> {
        crate::services::ai_types::validate_pdf_draft(draft)?;
        let entry = &draft.data;
        if entry.start_date != entry.end_date { return Err("A semester boundary must be a single date".into()); }
        if entry.kind != "semester_start" && entry.kind != "semester_end" { return Err("This PDF result is not a semester boundary".into()); }
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let tx = conn.transaction().map_err(|e| format!("Cannot begin semester review: {e}"))?;
        let status: Option<String> = tx.query_row("SELECT status FROM ai_pdf_drafts WHERE id=?1", params![draft.id], |r| r.get(0)).optional().map_err(|e| format!("Cannot read PDF review status: {e}"))?;
        if status.as_deref() != Some("pending") { return Err("PDF draft is missing or already reviewed".into()); }
        let current: Option<(String, String, String)> = tx.query_row("SELECT start_date,end_date,updated_at FROM semesters WHERE id=?1", params![semester_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(|e| format!("Cannot read semester: {e}"))?;
        let (old_start, old_end, updated_at) = current.ok_or("The selected semester does not exist")?;
        if updated_at != expected_updated_at { return Err("Semester changed since review; refresh and review again".into()); }
        let (new_start, new_end) = if entry.kind == "semester_start" { (&entry.start_date, &old_end) } else { (&old_start, &entry.end_date) };
        if new_start > new_end { return Err("Semester start cannot be after its end".into()); }
        let outside: i64 = tx.query_row("SELECT COUNT(*) FROM semester_dates WHERE semester_id=?1 AND teaching_week IS NOT NULL AND (start_date<?2 OR end_date>?3)", params![semester_id,new_start,new_end], |r| r.get(0)).map_err(|e| format!("Cannot verify teaching weeks: {e}"))?;
        if outside != 0 { return Err("Semester boundary would exclude a configured teaching week".into()); }
        let now = Utc::now().to_rfc3339();
        let updated = tx.execute("UPDATE semesters SET start_date=?1, end_date=?2, updated_at=?3 WHERE id=?4 AND updated_at=?5", params![new_start, new_end, now, semester_id, expected_updated_at]).map_err(|e| format!("Cannot update semester boundary: {e}"))?;
        if updated != 1 { return Err("Semester changed since review; refresh and review again".into()); }
        let json = serde_json::to_string(draft).map_err(|_| "Cannot encode reviewed PDF draft")?;
        tx.execute("UPDATE ai_pdf_drafts SET status='accepted', reviewed_at=?2, data_json=?3 WHERE id=?1 AND status='pending'", params![draft.id, now, json]).map_err(|e| format!("Cannot save PDF review: {e}"))?;
        tx.commit().map_err(|e| format!("Cannot commit semester boundary: {e}"))
    }

    #[cfg(target_os = "windows")]
    pub fn apply_pdf_teaching_week(&self, draft: &crate::services::ai_types::PdfDraft, semester_id: &str, expected_updated_at: &str, language: &str) -> Result<(), String> {
        crate::services::ai_types::validate_pdf_draft(draft)?;
        let entry = &draft.data;
        if entry.kind != "teaching_week" { return Err("This PDF result is not a teaching week".into()); }
        let week = entry.week_number.ok_or("Teaching week number is required")?;
        let start = NaiveDate::parse_from_str(&entry.start_date, "%Y-%m-%d").map_err(|_| "Invalid teaching week start")?;
        let end = NaiveDate::parse_from_str(&entry.end_date, "%Y-%m-%d").map_err(|_| "Invalid teaching week end")?;
        if (end - start).num_days() > 6 { return Err("A teaching week must span no more than seven days".into()); }
        let title = match language { "zh" => &entry.title.zh, "en" => &entry.title.en, _ => return Err("Unsupported language".into()) };
        if title.trim().is_empty() || title.chars().count() > 120 { return Err("Academic date title must be between 1 and 120 characters".into()); }
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let tx = conn.transaction().map_err(|e| format!("Cannot start teaching-week review: {e}"))?;
        let status: Option<String> = tx.query_row("SELECT status FROM ai_pdf_drafts WHERE id=?1", params![draft.id], |r| r.get(0)).optional().map_err(|e| format!("Cannot read PDF review status: {e}"))?;
        if status.as_deref() != Some("pending") { return Err("PDF draft is missing or already reviewed".into()); }
        let semester: Option<(String,String,String)> = tx.query_row("SELECT start_date,end_date,updated_at FROM semesters WHERE id=?1", params![semester_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(|e| format!("Cannot read semester: {e}"))?;
        let (first,last,version) = semester.ok_or("The selected semester does not exist")?;
        if version != expected_updated_at { return Err("Semester changed since review; refresh and review again".into()); }
        if entry.start_date < first || entry.end_date > last { return Err("Teaching week must lie within the semester".into()); }
        let conflicts: i64 = tx.query_row("SELECT COUNT(*) FROM semester_dates WHERE semester_id=?1 AND teaching_week IS NOT NULL AND (teaching_week=?2 OR (start_date <= ?4 AND end_date >= ?3))", params![semester_id, week, entry.start_date, entry.end_date], |r| r.get(0)).map_err(|e| format!("Cannot check teaching weeks: {e}"))?;
        if conflicts != 0 { return Err("This week number or date range conflicts with an existing teaching week".into()); }
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4().to_string();
        let notes: String = format!("PDF: {}, p.{}\n中文: {} — {}\nEnglish: {} — {}", draft.source_name, entry.page, entry.title.zh, entry.description.zh, entry.title.en, entry.description.en).chars().take(1000).collect();
        tx.execute("INSERT INTO semester_dates (id,semester_id,kind,start_date,end_date,title,notes,created_at,updated_at,teaching_week) VALUES (?1,?2,'academic',?3,?4,?5,?6,?7,?7,?8)", params![id,semester_id,entry.start_date,entry.end_date,title.trim(),notes,now,week]).map_err(|e| format!("Cannot save teaching week: {e}"))?;
        let json = serde_json::to_string(draft).map_err(|_| "Cannot encode reviewed PDF draft")?;
        tx.execute("UPDATE ai_pdf_drafts SET status='accepted', reviewed_at=?2, semester_date_id=?3, data_json=?4 WHERE id=?1 AND status='pending'", params![draft.id,now,id,json]).map_err(|e| format!("Cannot save PDF review: {e}"))?;
        tx.commit().map_err(|e| format!("Cannot commit teaching week: {e}"))
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("Cannot read application setting: {error}"))
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, Utc::now().to_rfc3339()],
        )
        .map_err(|error| format!("Cannot store application setting: {error}"))?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])
            .map_err(|error| format!("Cannot remove application setting: {error}"))?;
        Ok(())
    }

    pub fn acknowledge_sync_conflicts(&self, acknowledged: &[String]) -> Result<Vec<String>, String> {
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable".to_string())?;
        let tx = conn.transaction().map_err(|error| format!("Cannot start sync acknowledgement: {error}"))?;
        let raw: Option<String> = tx.query_row("SELECT value FROM app_settings WHERE key='sync_pending_conflicts'", [], |row| row.get(0))
            .optional().map_err(|error| format!("Cannot read sync conflicts: {error}"))?;
        let mut remaining: BTreeSet<String> = match raw {
            Some(raw) => serde_json::from_str(&raw).map_err(|_| "Stored sync conflicts are invalid".to_string())?,
            None => BTreeSet::new(),
        };
        for issue in acknowledged { remaining.remove(issue); }
        let json = serde_json::to_string(&remaining).map_err(|_| "Cannot encode sync conflicts".to_string())?;
        tx.execute("INSERT INTO app_settings(key,value,updated_at) VALUES('sync_pending_conflicts',?1,?2)
            ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at", params![json, Utc::now().to_rfc3339()])
            .map_err(|error| format!("Cannot acknowledge sync conflicts: {error}"))?;
        tx.commit().map_err(|error| format!("Cannot commit sync acknowledgement: {error}"))?;
        Ok(remaining.into_iter().collect())
    }

    pub fn device_identity(&self) -> Result<DeviceIdentity, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut id = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'device_id'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read device identity: {error}"))?;
        let mut name = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'device_name'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read device name: {error}"))?;
        let now = Utc::now().to_rfc3339();
        if id.is_none() {
            let generated = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('device_id', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![&generated, &now],
            )
            .map_err(|error| format!("Cannot store device identity: {error}"))?;
            id = Some(generated);
        }
        if name.is_none() {
            let generated = std::env::var("COMPUTERNAME")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Course Planner".to_string());
            conn.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('device_name', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![&generated, &now],
            )
            .map_err(|error| format!("Cannot store device name: {error}"))?;
            name = Some(generated);
        }
        Ok(DeviceIdentity {
            id: id.unwrap_or_default(),
            name: name.unwrap_or_else(|| "Course Planner".to_string()),
        })
    }

    pub fn set_device_name(&self, name: &str) -> Result<DeviceIdentity, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err("Device name must be between 1 and 80 characters".to_string());
        }
        self.set_setting("device_name", name)?;
        self.device_identity()
    }

    pub fn list_lan_peers(&self) -> Result<Vec<LanPeer>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT id, name, fingerprint, address, port, paired_at, last_synced_at
                 FROM lan_peers ORDER BY paired_at DESC",
            )
            .map_err(|error| format!("Cannot prepare LAN peers: {error}"))?;
        statement
            .query_map([], |row| {
                Ok(LanPeer {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    fingerprint: row.get(2)?,
                    address: row.get(3)?,
                    port: row.get(4)?,
                    paired_at: row.get(5)?,
                    last_synced_at: row.get(6)?,
                })
            })
            .map_err(|error| format!("Cannot read LAN peers: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode LAN peers: {error}"))
    }

    pub fn lan_peer_record(&self, peer_id: &str) -> Result<Option<LanPeerRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.query_row(
            "SELECT id, name, fingerprint, token_hash, address, port, cert_pem, paired_at,
                    last_synced_at, sync_cursor, sent_cursor
             FROM lan_peers WHERE id = ?1",
            params![peer_id],
            |row| {
                Ok(LanPeerRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    fingerprint: row.get(2)?,
                    token_hash: row.get(3)?,
                    address: row.get(4)?,
                    port: row.get(5)?,
                    cert_pem: row.get(6)?,
                    paired_at: row.get(7)?,
                    last_synced_at: row.get(8)?,
                    sync_cursor: row.get(9)?,
                    sent_cursor: row.get(10)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("Cannot read LAN peer: {error}"))
    }

    pub fn peer_by_token_hash(&self, token_hash: &str) -> Result<Option<LanPeer>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.query_row(
            "SELECT id, name, fingerprint, address, port, paired_at, last_synced_at
             FROM lan_peers WHERE token_hash = ?1",
            params![token_hash],
            |row| {
                Ok(LanPeer {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    fingerprint: row.get(2)?,
                    address: row.get(3)?,
                    port: row.get(4)?,
                    paired_at: row.get(5)?,
                    last_synced_at: row.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("Cannot read paired peer: {error}"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_lan_peer(
        &self,
        peer_id: &str,
        name: &str,
        fingerprint: &str,
        token_hash: Option<&str>,
        address: Option<&str>,
        port: Option<i64>,
        cert_pem: Option<&str>,
    ) -> Result<LanPeer, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO lan_peers
                (id, name, fingerprint, token_hash, address, port, cert_pem, paired_at, last_synced_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                fingerprint = excluded.fingerprint,
                token_hash = COALESCE(excluded.token_hash, lan_peers.token_hash),
                address = COALESCE(excluded.address, lan_peers.address),
                port = COALESCE(excluded.port, lan_peers.port),
                cert_pem = COALESCE(excluded.cert_pem, lan_peers.cert_pem)",
            params![peer_id, name, fingerprint, token_hash, address, port, cert_pem, now],
        )
        .map_err(|error| format!("Cannot store LAN peer: {error}"))?;
        Ok(LanPeer {
            id: peer_id.to_string(),
            name: name.to_string(),
            fingerprint: fingerprint.to_string(),
            address: address.map(str::to_string),
            port,
            paired_at: now,
            last_synced_at: None,
        })
    }

    pub fn touch_lan_peer(&self, peer_id: &str, synced_at: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "UPDATE lan_peers SET last_synced_at = ?1 WHERE id = ?2",
            params![synced_at, peer_id],
        )
        .map_err(|error| format!("Cannot update LAN peer sync time: {error}"))?;
        Ok(())
    }

    pub fn set_lan_peer_cursor(&self, peer_id: &str, cursor: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "UPDATE lan_peers SET sync_cursor = ?1 WHERE id = ?2",
            params![cursor, peer_id],
        )
        .map_err(|error| format!("Cannot update LAN sync cursor: {error}"))?;
        Ok(())
    }

    pub fn set_lan_peer_sent_cursor(&self, peer_id: &str, cursor: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "UPDATE lan_peers SET sent_cursor = ?1 WHERE id = ?2",
            params![cursor, peer_id],
        )
        .map_err(|error| format!("Cannot update LAN sent cursor: {error}"))?;
        Ok(())
    }

    pub fn delete_lan_peer(&self, peer_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute("DELETE FROM lan_peers WHERE id = ?1", params![peer_id])
            .map_err(|error| format!("Cannot remove LAN peer: {error}"))?;
        Ok(())
    }

    pub fn list_semesters(&self) -> Result<Vec<Semester>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        read_semesters(&conn)
    }

    pub fn list_courses(&self, semester_id: &str) -> Result<Vec<Course>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        read_courses(&conn, semester_id)
    }

    pub fn create_course(&self, input: CreateCourseInput) -> Result<Course, String> {
        let course_input = validate_course_write(input.course)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let semester_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                params![input.semester_id],                |row| row.get(0),
            )
            .map_err(|error| format!("Cannot verify semester: {error}"))?;
        if semester_exists == 0 {
            return Err("The selected semester does not exist.".to_string());
        }

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let palette = ["#4F46E5", "#0F766E", "#B45309", "#7C3AED", "#0369A1", "#BE123C"];
        let color = course_input
            .color
            .clone()
            .unwrap_or_else(|| palette[0].to_string());
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start course creation: {error}"))?;
        transaction
            .execute(
                "INSERT INTO courses
                    (id, semester_id, code, name, section, component, credits, grading_basis,
                     instructor, color, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    &id,
                    &input.semester_id,
                    course_input.code.as_deref(),
                    &course_input.name,
                    course_input.section.as_deref(),
                    course_input.component.as_deref(),
                    course_input.credits,
                    course_input.grading_basis.as_deref(),
                    course_input.instructor.as_deref(),
                    &color,
                    course_input.notes.as_deref(),
                    &now,
                    &now
                ],
            )
            .map_err(|error| format!("Cannot create course: {error}"))?;
        let sessions = insert_course_sessions(&transaction, &id, &course_input.sessions, &now)?;
        transaction
            .commit()
            .map_err(|error| format!("Cannot commit course creation: {error}"))?;

        Ok(Course {
            id,
            semester_id: input.semester_id,
            code: course_input.code,
            name: course_input.name,
            section: course_input.section,
            component: course_input.component,
            credits: course_input.credits,
            grading_basis: course_input.grading_basis,
            instructor: course_input.instructor,
            color: Some(color),
            notes: course_input.notes,
            sessions,
        })
    }

    pub fn update_course(&self, input: UpdateCourseInput) -> Result<Course, String> {
        let course_input = validate_course_write(input.course)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let existing = conn
            .query_row(
                "SELECT semester_id, color, created_at FROM courses WHERE id = ?1",
                params![input.id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| format!("Cannot read course: {error}"))?
            .ok_or_else(|| "Course not found".to_string())?;

        let color = course_input.color.clone().or(existing.1);
        let now = Utc::now().to_rfc3339();
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start course update: {error}"))?;
        transaction
            .execute(
                "UPDATE courses
                 SET code = ?1, name = ?2, section = ?3, component = ?4, credits = ?5,
                     grading_basis = ?6, instructor = ?7, color = ?8, notes = ?9, updated_at = ?10
                 WHERE id = ?11",
                params![
                    course_input.code.as_deref(),
                    &course_input.name,
                    course_input.section.as_deref(),
                    course_input.component.as_deref(),
                    course_input.credits,
                    course_input.grading_basis.as_deref(),
                    course_input.instructor.as_deref(),
                    &color,
                    course_input.notes.as_deref(),
                    &now,
                    &input.id
                ],
            )
            .map_err(|error| format!("Cannot update course: {error}"))?;

        let existing_ids: HashSet<String> = {
            let mut statement = transaction
                .prepare("SELECT id FROM class_sessions WHERE course_id = ?1")
                .map_err(|error| format!("Cannot prepare class sessions: {error}"))?;
            statement
                .query_map(params![input.id], |row| row.get::<_, String>(0))
                .map_err(|error| format!("Cannot read class sessions: {error}"))?
                .collect::<Result<HashSet<_>, _>>()
                .map_err(|error| format!("Cannot decode class sessions: {error}"))?
        };
        let mut kept_ids = HashSet::new();
        let mut sessions = Vec::with_capacity(course_input.sessions.len());
        for session in &course_input.sessions {
            if let Some(session_id) = &session.id {
                if !existing_ids.contains(session_id) {
                    return Err("A class session does not belong to this course".to_string());
                }
                if !kept_ids.insert(session_id.clone()) {
                    return Err("Duplicate class session in course update".to_string());
                }
                transaction
                    .execute(
                        "UPDATE class_sessions
                         SET weekday = ?1, start_time = ?2, end_time = ?3, classroom = ?4,
                             first_date = ?5, last_date = ?6, teaching_weeks = ?7, updated_at = ?8
                         WHERE id = ?9 AND course_id = ?10",
                        params![
                            session.weekday,
                            &session.start_time,
                            &session.end_time,
                            session.classroom.as_deref(),
                            session.first_date.as_deref(),
                            session.last_date.as_deref(),
                            session.teaching_weeks.as_deref().unwrap_or("all"),
                            &now,
                            session_id,
                            &input.id
                        ],
                    )
                    .map_err(|error| format!("Cannot update class session: {error}"))?;
                sessions.push(ClassSession {
                    id: session_id.clone(),
                    course_id: input.id.clone(),
                    weekday: session.weekday,
                    start_time: session.start_time.clone(),
                    end_time: session.end_time.clone(),
                    classroom: session.classroom.clone(),
                    first_date: session.first_date.clone(),
                    last_date: session.last_date.clone(),
                    teaching_weeks: session
                        .teaching_weeks
                        .clone()
                        .unwrap_or_else(|| "all".to_string()),
                });
            } else {
                sessions.extend(insert_course_sessions(
                    &transaction,
                    &input.id,
                    std::slice::from_ref(session),
                    &now,
                )?);
            }
        }
        for stale_id in existing_ids.difference(&kept_ids) {
            let exception_ids: Vec<String> = {
                let mut statement = transaction.prepare("SELECT id FROM schedule_exceptions WHERE class_session_id = ?1")
                    .map_err(|error| format!("Cannot prepare session exceptions: {error}"))?;
                statement.query_map(params![stale_id], |row| row.get(0))
                    .map_err(|error| format!("Cannot read session exceptions: {error}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| format!("Cannot decode session exceptions: {error}"))?
            };
            for id in exception_ids {
                record_deletion(&transaction, "schedule_exception", &id, &now)?;
            }
            record_deletion(&transaction, "session", stale_id, &now)?;
            transaction
                .execute(
                    "DELETE FROM class_sessions WHERE id = ?1 AND course_id = ?2",
                    params![stale_id, &input.id],
                )
                .map_err(|error| format!("Cannot remove old class session: {error}"))?;
        }
        transaction
            .commit()
            .map_err(|error| format!("Cannot commit course update: {error}"))?;

        Ok(Course {
            id: input.id,
            semester_id: existing.0,
            code: course_input.code,
            name: course_input.name,
            section: course_input.section,
            component: course_input.component,
            credits: course_input.credits,
            grading_basis: course_input.grading_basis,
            instructor: course_input.instructor,
            color,
            notes: course_input.notes,
            sessions,
        })
    }

    pub fn delete_course(&self, course_id: &str) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn.transaction().map_err(|error| format!("Cannot start deletion: {error}"))?;
        let deleted = transaction
            .execute("DELETE FROM courses WHERE id = ?1", params![course_id])
            .map_err(|error| format!("Cannot delete course: {error}"))?;
        if deleted == 0 {
            return Err("Course not found".to_string());
        }
        record_deletion(&transaction, "course", course_id, &Utc::now().to_rfc3339())?;
        transaction.commit().map_err(|error| format!("Cannot commit deletion: {error}"))?;
        Ok(())
    }

    pub fn list_schedule_exceptions(
        &self,
        semester_id: Option<&str>,
    ) -> Result<Vec<ScheduleException>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT e.id, e.class_session_id, s.course_id, e.original_date, e.exception_type,
                        e.new_date, e.new_start_time, e.new_end_time, e.new_classroom, e.note,
                        e.created_at, e.updated_at
                 FROM schedule_exceptions e
                 JOIN class_sessions s ON s.id = e.class_session_id
                 JOIN courses c ON c.id = s.course_id
                 WHERE (?1 IS NULL OR c.semester_id = ?1)
                 ORDER BY e.original_date ASC, e.created_at ASC",
            )
            .map_err(|error| format!("Cannot prepare schedule exceptions: {error}"))?;
        statement
            .query_map(params![semester_id], |row| {
                Ok(ScheduleException {
                    id: row.get(0)?,
                    class_session_id: row.get(1)?,
                    course_id: row.get(2)?,
                    original_date: row.get(3)?,
                    exception_type: row.get(4)?,
                    new_date: row.get(5)?,
                    new_start_time: row.get(6)?,
                    new_end_time: row.get(7)?,
                    new_classroom: row.get(8)?,
                    note: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })
            .map_err(|error| format!("Cannot read schedule exceptions: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode schedule exceptions: {error}"))
    }

    pub fn create_schedule_exception(
        &self,
        input: CreateScheduleExceptionInput,
    ) -> Result<ScheduleException, String> {
        let values = validate_schedule_exception(&input)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let course_id = conn
            .query_row(
                "SELECT s.course_id FROM class_sessions s WHERE s.id = ?1",
                params![input.class_session_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read class session: {error}"))?
            .ok_or_else(|| "Class session not found".to_string())?;

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO schedule_exceptions
                (id, class_session_id, original_date, exception_type, new_date, new_start_time,
                 new_end_time, new_classroom, note, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                &id,
                &input.class_session_id,
                &values.original_date,
                &values.exception_type,
                values.new_date.as_deref(),
                values.new_start_time.as_deref(),
                values.new_end_time.as_deref(),
                values.new_classroom.as_deref(),
                values.note.as_deref(),
                &now,
                &now
            ],
        )
        .map_err(|error| {
            if error.to_string().contains("UNIQUE") {
                "An exception already exists for this class occurrence".to_string()
            } else {
                format!("Cannot create schedule exception: {error}")
            }
        })?;

        Ok(ScheduleException {
            id,
            class_session_id: input.class_session_id,
            course_id,
            original_date: values.original_date,
            exception_type: values.exception_type,
            new_date: values.new_date,
            new_start_time: values.new_start_time,
            new_end_time: values.new_end_time,
            new_classroom: values.new_classroom,
            note: values.note,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn delete_schedule_exception(&self, exception_id: &str) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn.transaction().map_err(|error| format!("Cannot start deletion: {error}"))?;
        let deleted = transaction
            .execute(
                "DELETE FROM schedule_exceptions WHERE id = ?1",
                params![exception_id],
            )
            .map_err(|error| format!("Cannot delete schedule exception: {error}"))?;
        if deleted == 0 {
            return Err("Schedule exception not found".to_string());
        }
        record_deletion(
            &transaction,
            "schedule_exception",
            exception_id,
            &Utc::now().to_rfc3339(),
        )?;
        transaction.commit().map_err(|error| format!("Cannot commit deletion: {error}"))?;
        Ok(())
    }

    pub fn list_semester_dates(&self, semester_id: &str) -> Result<Vec<SemesterDate>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week
                 FROM semester_dates
                 WHERE semester_id = ?1
                 ORDER BY start_date ASC, created_at ASC",
            )
            .map_err(|error| format!("Cannot prepare semester dates: {error}"))?;
        statement
            .query_map(params![semester_id], |row| {
                Ok(SemesterDate {
                    id: row.get(0)?,
                    semester_id: row.get(1)?,
                    kind: row.get(2)?,
                    start_date: row.get(3)?,
                    end_date: row.get(4)?,
                    title: row.get(5)?,
                    notes: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                    teaching_week: row.get(9)?,
                })
            })
            .map_err(|error| format!("Cannot read semester dates: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode semester dates: {error}"))
    }

    pub fn create_semester_date(
        &self,
        input: CreateSemesterDateInput,
    ) -> Result<SemesterDate, String> {
        let kind = match input.kind.as_str() {
            "holiday" | "special_teaching" | "exam" | "academic" => input.kind.clone(),
            _ => return Err("Unsupported academic date type".to_string()),
        };
        let start = NaiveDate::parse_from_str(input.start_date.trim(), "%Y-%m-%d")
            .map_err(|_| "Start date must use YYYY-MM-DD".to_string())?;
        let end = NaiveDate::parse_from_str(input.end_date.trim(), "%Y-%m-%d")
            .map_err(|_| "End date must use YYYY-MM-DD".to_string())?;
        if end < start {
            return Err("End date cannot be earlier than start date".to_string());
        }
        let title = input.title.trim().to_string();
        if title.is_empty() {
            return Err("Academic date title is required".to_string());
        }
        if title.chars().count() > 120 {
            return Err("Academic date title must be 120 characters or fewer".to_string());
        }
        let notes = input
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if notes.as_ref().is_some_and(|value| value.chars().count() > 1000) {
            return Err("Academic date note must be 1000 characters or fewer".to_string());
        }

        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                params![input.semester_id],
                |row| row.get(0),
            )
            .map_err(|error| format!("Cannot verify semester: {error}"))?;
        if exists == 0 {
            return Err("The selected semester does not exist.".to_string());
        }

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO semester_dates
                (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                &id,
                &input.semester_id,
                &kind,
                &start.format("%Y-%m-%d").to_string(),
                &end.format("%Y-%m-%d").to_string(),
                &title,
                notes.as_deref(),
                &now,
                &now
            ],
        )
        .map_err(|error| format!("Cannot create academic date: {error}"))?;

        Ok(SemesterDate {
            id,
            semester_id: input.semester_id,
            kind,
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: end.format("%Y-%m-%d").to_string(),
            title,
            notes,
            teaching_week: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn delete_semester_date(&self, date_id: &str) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn.transaction().map_err(|error| format!("Cannot start deletion: {error}"))?;
        let deleted = transaction
            .execute("DELETE FROM semester_dates WHERE id = ?1", params![date_id])
            .map_err(|error| format!("Cannot delete academic date: {error}"))?;
        if deleted == 0 {
            return Err("Academic date not found".to_string());
        }
        record_deletion(&transaction, "semester_date", date_id, &Utc::now().to_rfc3339())?;
        transaction.commit().map_err(|error| format!("Cannot commit deletion: {error}"))?;
        Ok(())
    }

    pub fn import_sis_courses(
        &self,
        semester_id: &str,
        courses: &[SisCourse],
    ) -> Result<ImportSummary, String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;

        let semester_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                [semester_id],
                |row| row.get(0),
            )
            .map_err(|error| format!("Cannot verify semester: {error}"))?;
        if semester_exists == 0 {
            return Err("The selected semester does not exist.".to_string());
        }

        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start SIS import: {error}"))?;
        let now = Utc::now().to_rfc3339();
        let palette = ["#4F46E5", "#0F766E", "#B45309", "#7C3AED", "#0369A1", "#BE123C"];
        let mut summary = ImportSummary {
            imported_courses: 0,
            imported_sessions: 0,
            skipped_courses: 0,
            warnings: Vec::new(),
        };

        for (course_index, course) in courses.iter().enumerate() {
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT id FROM courses WHERE semester_id = ?1 AND code = ?2 LIMIT 1",
                    params![semester_id, course.code],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("Cannot check existing course: {error}"))?;
            if existing.is_some() {
                summary.skipped_courses += 1;
                summary
                    .warnings
                    .push(format!("{} already exists in this semester; skipped.", course.code));
                continue;
            }

            let course_id = Uuid::new_v4().to_string();
            let section_label = join_unique(
                course
                    .sections
                    .iter()
                    .filter_map(|section| section.section.as_deref()),
            );
            let component = join_unique(
                course
                    .sections
                    .iter()
                    .filter_map(|section| section.component.as_deref()),
            );
            let instructor = join_unique(
                course
                    .sections
                    .iter()
                    .flat_map(|section| section.instructors.iter().map(String::as_str)),
            );
            let credits = course
                .units
                .as_deref()
                .and_then(|value| value.parse::<f64>().ok());
            let color = palette[course_index % palette.len()];

            transaction
                .execute(
                    "INSERT INTO courses
                        (id, semester_id, code, name, section, component, credits, grading_basis,
                         instructor, color, notes, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        &course_id,
                        semester_id,
                        &course.code,
                        &course.name,
                        section_label.as_deref(),
                        component.as_deref(),
                        credits,
                        course.grading_basis.as_deref(),
                        instructor.as_deref(),
                        color,
                        Option::<String>::None,
                        &now,
                        &now
                    ],
                )
                .map_err(|error| format!("Cannot insert course {}: {error}", course.code))?;
            summary.imported_courses += 1;

            for section in &course.sections {
                let Some(start_time) = section.start_time.clone() else {
                    summary.warnings.push(format!(
                        "{} {} has no usable meeting time; its sessions were skipped.",
                        course.code,
                        section.section.clone().unwrap_or_default()
                    ));
                    continue;
                };
                let Some(end_time) = section.end_time.clone() else {
                    summary.warnings.push(format!(
                        "{} {} has no end time; its sessions were skipped.",
                        course.code,
                        section.section.clone().unwrap_or_default()
                    ));
                    continue;
                };
                if section.days.is_empty() {
                    summary.warnings.push(format!(
                        "{} {} has no weekday; its sessions were skipped.",
                        course.code,
                        section.section.clone().unwrap_or_default()
                    ));
                    continue;
                }

                for day in &section.days {
                    let Some(weekday) = weekday_number(day) else {
                        summary
                            .warnings
                            .push(format!("Unknown weekday '{day}' for {}", course.code));
                        continue;
                    };
                    transaction
                        .execute(
                            "INSERT INTO class_sessions
                                (id, course_id, weekday, start_time, end_time, classroom,
                                 first_date, last_date, recurrence_rule, teaching_weeks,
                                 created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                            params![
                                Uuid::new_v4().to_string(),
                                &course_id,
                                weekday,
                                &start_time,
                                &end_time,
                                section.room.as_deref(),
                                section.start_date.as_deref(),
                                section.end_date.as_deref(),
                                Option::<String>::None,
                                "all",
                                &now,
                                &now
                            ],
                        )
                        .map_err(|error| format!("Cannot insert class session: {error}"))?;
                    summary.imported_sessions += 1;
                }
            }
        }

        transaction
            .commit()
            .map_err(|error| format!("Cannot commit SIS import: {error}"))?;
        Ok(summary)
    }

    pub fn create_semester(&self, input: CreateSemesterInput) -> Result<Semester, String> {
        let (name, academic_year, start_date, end_date) = validate_semester_fields(
            &input.name,
            &input.academic_year,
            &input.start_date,
            &input.end_date,
        )?;

        let now = Utc::now().to_rfc3339();
        let semester = Semester {
            id: Uuid::new_v4().to_string(),
            name,
            academic_year,
            start_date,
            end_date,
            is_archived: false,
            created_at: now.clone(),
            updated_at: now,
        };

        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "INSERT INTO semesters
                (id, name, academic_year, start_date, end_date, is_archived, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
            params![
                &semester.id,
                &semester.name,
                &semester.academic_year,
                &semester.start_date,
                &semester.end_date,
                &semester.created_at,
                &semester.updated_at
            ],
        )
        .map_err(|error| {
            if error.to_string().contains("UNIQUE") {
                "A semester with this name and academic year already exists".to_string()
            } else {
                format!("Cannot create semester: {error}")
            }
        })?;

        let has_active = conn
            .query_row(
                "SELECT 1 FROM app_settings WHERE key = 'active_semester_id'",
                [],
                |_| Ok(()),
            )
            .optional()
            .map_err(|error| format!("Cannot read active semester: {error}"))?
            .is_some();
        if !has_active {
            conn.execute(
                "INSERT INTO app_settings (key, value, updated_at)
                 VALUES ('active_semester_id', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![&semester.id, &semester.updated_at],
            )
            .map_err(|error| format!("Cannot set first active semester: {error}"))?;
        }

        Ok(semester)
    }

    pub fn update_semester(&self, input: UpdateSemesterInput) -> Result<Semester, String> {
        let (name, academic_year, start_date, end_date) = validate_semester_fields(
            &input.name,
            &input.academic_year,
            &input.start_date,
            &input.end_date,
        )?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;

        let existing = conn
            .query_row(
                "SELECT is_archived, created_at FROM semesters WHERE id = ?1",
                params![input.id],
                |row| Ok((row.get::<_, i64>(0)? != 0, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(|error| format!("Cannot read semester: {error}"))?
            .ok_or_else(|| "Semester not found".to_string())?;

        let outside: i64 = conn.query_row("SELECT COUNT(*) FROM semester_dates WHERE semester_id=?1 AND teaching_week IS NOT NULL AND (start_date<?2 OR end_date>?3)", params![input.id,start_date,end_date], |r| r.get(0)).map_err(|e| format!("Cannot verify teaching weeks: {e}"))?;
        if outside != 0 { return Err("Semester boundary would exclude a configured teaching week".into()); }

        let updated_at = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE semesters
             SET name = ?1, academic_year = ?2, start_date = ?3, end_date = ?4, updated_at = ?5
             WHERE id = ?6",
            params![
                &name,
                &academic_year,
                &start_date,
                &end_date,
                &updated_at,
                &input.id
            ],
        )
        .map_err(|error| {
            if error.to_string().contains("UNIQUE") {
                "A semester with this name and academic year already exists".to_string()
            } else {
                format!("Cannot update semester: {error}")
            }
        })?;

        Ok(Semester {
            id: input.id,
            name,
            academic_year,
            start_date,
            end_date,
            is_archived: existing.0,
            created_at: existing.1,
            updated_at,
        })
    }

    pub fn set_semester_archived(
        &self,
        semester_id: &str,
        archived: bool,
    ) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let changed = conn
            .execute(
                "UPDATE semesters SET is_archived = ?1, updated_at = ?2 WHERE id = ?3",
                params![
                    if archived { 1 } else { 0 },
                    Utc::now().to_rfc3339(),
                    semester_id
                ],
            )
            .map_err(|error| format!("Cannot update semester archive state: {error}"))?;
        if changed == 0 {
            return Err("Semester not found".to_string());
        }
        if archived {
            let active: Option<String> = conn
                .query_row(
                    "SELECT value FROM app_settings WHERE key = 'active_semester_id'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("Cannot read active semester: {error}"))?;
            if active.as_deref() == Some(semester_id) {
                conn.execute("DELETE FROM app_settings WHERE key = 'active_semester_id'", [])
                    .map_err(|error| format!("Cannot clear active semester: {error}"))?;
            }
        }
        Ok(())
    }

    pub fn set_active_semester(&self, semester_id: Option<String>) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let Some(semester_id) = semester_id.filter(|value| !value.trim().is_empty()) else {
            conn.execute("DELETE FROM app_settings WHERE key = 'active_semester_id'", [])
                .map_err(|error| format!("Cannot clear active semester: {error}"))?;
            return Ok(());
        };

        let archived: Option<i64> = conn
            .query_row(
                "SELECT is_archived FROM semesters WHERE id = ?1",
                params![semester_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read semester: {error}"))?;
        match archived {
            None => return Err("Semester not found".to_string()),
            Some(1) => return Err("An archived semester cannot be active".to_string()),
            Some(_) => {}
        }

        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('active_semester_id', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![semester_id, Utc::now().to_rfc3339()],
        )
        .map_err(|error| format!("Cannot set active semester: {error}"))?;
        Ok(())
    }

    pub fn delete_semester(&self, semester_id: &str) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start semester deletion: {error}"))?;
        transaction
            .execute(
                "DELETE FROM calendar_events WHERE semester_id = ?1",
                params![semester_id],
            )
            .map_err(|error| format!("Cannot delete semester events: {error}"))?;
        let deleted = transaction
            .execute("DELETE FROM semesters WHERE id = ?1", params![semester_id])
            .map_err(|error| format!("Cannot delete semester: {error}"))?;
        if deleted == 0 {
            return Err("Semester not found".to_string());
        }
        transaction
            .execute(
                "DELETE FROM app_settings
                 WHERE key = 'active_semester_id' AND value = ?1",
                params![semester_id],
            )
            .map_err(|error| format!("Cannot clear active semester: {error}"))?;
        record_deletion(
            &transaction,
            "semester",
            semester_id,
            &Utc::now().to_rfc3339(),
        )?;
        transaction
            .commit()
            .map_err(|error| format!("Cannot commit semester deletion: {error}"))?;
        Ok(())
    }

    pub fn list_events(&self, semester_id: Option<&str>) -> Result<Vec<CalendarEvent>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        read_events(&conn, semester_id)
    }

    pub fn create_event(&self, input: CreateEventInput) -> Result<CalendarEvent, String> {
        let values = validate_event_values(
            &input.title,
            &input.event_type,
            &input.start_at,
            &input.end_at,
            input.all_day,
            input.location.as_deref(),
            input.description.as_deref(),
        )?;

        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;

        if let Some(semester_id) = &input.semester_id {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                    [semester_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify semester: {error}"))?;
            if exists == 0 {
                return Err("The selected semester does not exist.".to_string());
            }
        }

        let event = CalendarEvent {
            id: Uuid::new_v4().to_string(),
            title: values.title,
            start_at: values.start_at,
            end_at: values.end_at,
            all_day: values.all_day,
            event_type: values.event_type,
            completed: false,
            location: values.location,
            description: values.description,
        };
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "INSERT INTO calendar_events
                (id, semester_id, title, description, location, start_at, end_at, all_day,
                 event_type, completed, source, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 'local', ?10, ?11)",
            params![
                &event.id,
                input.semester_id,
                &event.title,
                event.description.as_deref(),
                event.location.as_deref(),
                &event.start_at,
                &event.end_at,
                event.all_day as i64,
                &event.event_type,
                &now,
                &now
            ],
        )
        .map_err(|error| format!("Cannot create event: {error}"))?;

        Ok(event)
    }

    pub fn update_event(&self, input: UpdateEventInput) -> Result<CalendarEvent, String> {
        let values = validate_event_values(
            &input.title,
            &input.event_type,
            &input.start_at,
            &input.end_at,
            input.all_day,
            input.location.as_deref(),
            input.description.as_deref(),
        )?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let completed = conn
            .query_row(
                "SELECT completed FROM calendar_events WHERE id = ?1",
                params![input.id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read event: {error}"))?
            .ok_or_else(|| "Event not found".to_string())?;

        if let Some(semester_id) = &input.semester_id {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                    [semester_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify semester: {error}"))?;
            if exists == 0 {
                return Err("The selected semester does not exist.".to_string());
            }
        }

        conn.execute(
            "UPDATE calendar_events
             SET semester_id = ?1, title = ?2, description = ?3, location = ?4,
                 start_at = ?5, end_at = ?6, all_day = ?7, event_type = ?8, updated_at = ?9
             WHERE id = ?10",
            params![
                input.semester_id,
                &values.title,
                values.description.as_deref(),
                values.location.as_deref(),
                &values.start_at,
                &values.end_at,
                values.all_day as i64,
                &values.event_type,
                Utc::now().to_rfc3339(),
                &input.id
            ],
        )
        .map_err(|error| format!("Cannot update event: {error}"))?;

        Ok(CalendarEvent {
            id: input.id,
            title: values.title,
            start_at: values.start_at,
            end_at: values.end_at,
            all_day: values.all_day,
            event_type: values.event_type,
            completed: completed != 0,
            location: values.location,
            description: values.description,
        })
    }

    pub fn set_event_completed(&self, event_id: &str, completed: bool) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let changed = conn
            .execute(
                "UPDATE calendar_events SET completed = ?1, updated_at = ?2 WHERE id = ?3",
                params![completed as i64, Utc::now().to_rfc3339(), event_id],
            )
            .map_err(|error| format!("Cannot update event status: {error}"))?;
        if changed == 0 {
            return Err("Event not found".to_string());
        }
        Ok(())
    }

    pub fn delete_event(&self, event_id: &str) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn.transaction().map_err(|error| format!("Cannot start deletion: {error}"))?;
        let changed = transaction
            .execute("DELETE FROM calendar_events WHERE id = ?1", [event_id])
            .map_err(|error| format!("Cannot delete event: {error}"))?;
        if changed == 0 {
            return Err("Event not found".to_string());
        }
        record_deletion(&transaction, "event", event_id, &Utc::now().to_rfc3339())?;
        transaction.commit().map_err(|error| format!("Cannot commit deletion: {error}"))?;
        Ok(())
    }

    pub fn import_canvas_ics(&self, text: &str) -> Result<CanvasImportSummary, String> {
        let parsed = parse_canvas_ics(text);
        let mut summary = CanvasImportSummary {
            inserted: 0,
            updated: 0,
            cancelled: 0,
            warnings: parsed
                .warnings
                .iter()
                .map(|warning| warning.message.clone())
                .collect(),
        };
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start Canvas import: {error}"))?;
        let now = Utc::now().to_rfc3339();

        for event in parsed.events {
            if event.cancelled {
                summary.cancelled += 1;
            }
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT id FROM canvas_deadlines WHERE canvas_uid = ?1",
                    [&event.uid],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("Cannot check Canvas deadline: {error}"))?;

            if let Some(id) = existing {
                // Submission status is intentionally not part of this update.
                transaction
                    .execute(
                        "UPDATE canvas_deadlines
                         SET title = ?1, course_name = ?2, due_at = ?3, description = ?4,
                             all_day = ?5, is_cancelled = ?6, timezone = ?7,
                             last_synced_at = ?8, updated_at = ?9
                         WHERE id = ?10",
                        params![
                            &event.title,
                            event.course_name.as_deref(),
                            event.due_at.as_deref(),
                            event.description.as_deref(),
                            event.all_day as i64,
                            event.cancelled as i64,
                            event.timezone.as_deref(),
                            &now,
                            &now,
                            &id
                        ],
                    )
                    .map_err(|error| format!("Cannot update Canvas deadline: {error}"))?;
                summary.updated += 1;
            } else {
                transaction
                    .execute(
                        "INSERT INTO canvas_deadlines
                            (id, canvas_uid, title, course_name, due_at, description,
                             submission_status, last_synced_at, created_at, updated_at,
                             all_day, is_cancelled, timezone)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'not_submitted', ?7, ?8, ?9, ?10, ?11, ?12)",
                        params![
                            Uuid::new_v4().to_string(),
                            &event.uid,
                            &event.title,
                            event.course_name.as_deref(),
                            event.due_at.as_deref(),
                            event.description.as_deref(),
                            &now,
                            &now,
                            &now,
                            event.all_day as i64,
                            event.cancelled as i64,
                            event.timezone.as_deref()
                        ],
                    )
                    .map_err(|error| format!("Cannot insert Canvas deadline: {error}"))?;
                summary.inserted += 1;
            }
        }

        transaction
            .commit()
            .map_err(|error| format!("Cannot commit Canvas import: {error}"))?;
        Ok(summary)
    }

    pub fn list_canvas_deadlines(&self, include_cancelled: bool) -> Result<Vec<CanvasDeadline>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT id, canvas_uid, title, course_name, due_at, description,
                        submission_status, all_day, is_cancelled, timezone, last_synced_at,
                        due_override_at, planned_at
                 FROM canvas_deadlines
                 WHERE (?1 = 1 OR is_cancelled = 0)
                 ORDER BY COALESCE(due_override_at, due_at) IS NULL,
                          COALESCE(due_override_at, due_at) ASC, title ASC",
            )
            .map_err(|error| format!("Cannot prepare Canvas deadline list: {error}"))?;
        statement
            .query_map(params![include_cancelled as i64], |row| {
                Ok(CanvasDeadline {
                    id: row.get(0)?,
                    canvas_uid: row.get(1)?,
                    title: row.get(2)?,
                    course_name: row.get(3)?,
                    due_at: row.get(4)?,
                    description: row.get(5)?,
                    submission_status: row.get(6)?,
                    all_day: row.get::<_, i64>(7)? != 0,
                    cancelled: row.get::<_, i64>(8)? != 0,
                    timezone: row.get(9)?,
                    last_synced_at: row.get(10)?,
                    due_override_at: row.get(11)?,
                    planned_at: row.get(12)?,
                })
            })
            .map_err(|error| format!("Cannot read Canvas deadlines: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode Canvas deadlines: {error}"))
    }

    pub fn set_canvas_submission(&self, deadline_id: &str, submitted: bool) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let status = if submitted { "submitted" } else { "not_submitted" };
        let changed = conn
            .execute(
                "UPDATE canvas_deadlines SET submission_status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status, Utc::now().to_rfc3339(), deadline_id],
            )
            .map_err(|error| format!("Cannot update submission status: {error}"))?;
        if changed == 0 {
            return Err("Canvas deadline not found".to_string());
        }
        Ok(())
    }

    /// Set the user's real-deadline override and optional planning time. The
    /// feed's `due_at` is never overwritten, so `due_override_at` keeps priority
    /// across Canvas refreshes.
    pub fn set_canvas_deadline_times(
        &self,
        deadline_id: &str,
        due_override_at: Option<String>,
        planned_at: Option<String>,
    ) -> Result<(), String> {
        let due_override = due_override_at
            .as_deref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(parse_canvas_instant)
            .transpose()?;
        let planned = planned_at
            .as_deref()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(parse_canvas_instant)
            .transpose()?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let feed_due: Option<String> = conn
            .query_row(
                "SELECT due_at FROM canvas_deadlines WHERE id = ?1",
                params![deadline_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read Canvas deadline: {error}"))?
            .flatten();
        let effective_due = match &due_override {
            Some(value) => Some(*value),
            None => feed_due.as_deref().map(parse_canvas_instant).transpose()?,
        };
        if let Some(planned) = planned {
            let due = effective_due.ok_or_else(|| {
                "Set a real deadline time before adding a planning time".to_string()
            })?;
            if planned >= due {
                return Err("Planning time must be earlier than the real deadline".to_string());
            }
        }
        let changed = conn
            .execute(
                "UPDATE canvas_deadlines
                 SET due_override_at = ?1, planned_at = ?2, updated_at = ?3
                 WHERE id = ?4",
                params![
                    due_override.map(|value| value.to_rfc3339()),
                    planned.map(|value| value.to_rfc3339()),
                    Utc::now().to_rfc3339(),
                    deadline_id
                ],
            )
            .map_err(|error| format!("Cannot update Canvas deadline times: {error}"))?;
        if changed == 0 {
            return Err("Canvas deadline not found".to_string());
        }
        Ok(())
    }

    pub fn export_sync_bundle(&self) -> Result<SyncBundle, String> {
        self.export_sync_bundle_since(None)
    }

    pub fn export_sync_bundle_since(&self, since: Option<&str>) -> Result<SyncBundle, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let since = since
            .map(|value| {
                DateTime::parse_from_rfc3339(value)
                    .map(|value| value.with_timezone(&Utc))
                    .map_err(|_| "Sync cursor must be an RFC 3339 date-time".to_string())
            })
            .transpose()?;
        let generated_at = Utc::now().to_rfc3339();
        let mut semesters = read_semesters(&conn)?;
        let mut courses = read_sync_courses(&conn)?;
        let mut events = read_sync_events(&conn)?;
        let mut canvas_deadlines = read_sync_deadlines(&conn)?;
        let mut schedule_exceptions = read_sync_schedule_exceptions(&conn)?;
        let mut semester_dates = read_sync_semester_dates(&conn)?;
        let mut deletions = read_sync_deletions(&conn)?;
        let mut ai_results = if cfg!(target_os = "windows") {
            read_local_ai_results(&conn)?
        } else {
            Vec::new()
        };
        if let Some(since) = since {
            semesters.retain(|item| timestamp_after(&item.updated_at, since));
            courses.retain(|item| timestamp_after(&item.updated_at, since));
            events.retain(|item| timestamp_after(&item.updated_at, since));
            canvas_deadlines.retain(|item| timestamp_after(&item.updated_at, since));
            schedule_exceptions.retain(|item| timestamp_after(&item.updated_at, since));
            semester_dates.retain(|item| timestamp_after(&item.updated_at, since));
            deletions.retain(|item| timestamp_after(&item.deleted_at, since));
            ai_results.retain(|item| timestamp_after(&item.updated_at, since));
        }
        Ok(SyncBundle {
            schema_version: current_schema_version(&conn)?,
            generated_at,
            semesters,
            courses,
            events,
            canvas_deadlines,
            schedule_exceptions,
            semester_dates,
            deletions,
            ai_results,
        })
    }

    /// Current authority revision. Changes are allocated by the `sync_changes`
    /// triggers, so this is monotonic for the lifetime of the database.
    pub fn sync_revision(&self) -> Result<i64, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        current_sync_revision(&conn)
    }

    /// Export the Windows authority's canonical state. `since = None` returns a
    /// full snapshot (initial client sync); `Some(revision)` returns only
    /// entities whose latest change is newer than that revision.
    pub fn export_authoritative_bundle(
        &self,
        since: Option<i64>,
    ) -> Result<(i64, SyncBundle), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let revision = current_sync_revision(&conn)?;
        let generated_at = Utc::now().to_rfc3339();
        let mut semesters = read_semesters(&conn)?;
        let mut courses = read_sync_courses(&conn)?;
        let mut events = read_sync_events(&conn)?;
        let mut canvas_deadlines = read_sync_deadlines(&conn)?;
        let mut schedule_exceptions = read_sync_schedule_exceptions(&conn)?;
        let mut semester_dates = read_sync_semester_dates(&conn)?;
        let mut ai_results = if cfg!(target_os = "windows") {
            read_local_ai_results(&conn)?
        } else {
            Vec::new()
        };
        let mut deletions = if since.is_some() {
            Vec::new()
        } else {
            read_sync_deletions(&conn)?
        };

        if let Some(since) = since {
            let changes = read_latest_sync_changes(&conn, since)?;
            let mut keep: HashMap<String, HashSet<String>> = HashMap::new();
            for change in changes {
                if change.operation == "delete" {
                    deletions.push(SyncDeletion {
                        entity_type: change.entity_type,
                        entity_id: change.entity_id,
                        deleted_at: change.changed_at,
                    });
                } else {
                    keep.entry(change.entity_type)
                        .or_default()
                        .insert(change.entity_id);
                }
            }
            let keep_ids = |entity_type: &str| {
                keep.get(entity_type).cloned().unwrap_or_default()
            };
            let semester_ids = keep_ids("semester");
            let course_ids = keep_ids("course");
            let event_ids = keep_ids("event");
            let deadline_ids = keep_ids("deadline");
            let exception_ids = keep_ids("schedule_exception");
            let date_ids = keep_ids("semester_date");
            let ai_ids = keep_ids("ai_result");
            semesters.retain(|item| semester_ids.contains(&item.id));
            courses.retain(|item| course_ids.contains(&item.id));
            events.retain(|item| event_ids.contains(&item.id));
            canvas_deadlines.retain(|item| deadline_ids.contains(&item.id));
            schedule_exceptions.retain(|item| exception_ids.contains(&item.id));
            semester_dates.retain(|item| date_ids.contains(&item.id));
            ai_results.retain(|item| ai_ids.contains(&item.id));
        }

        let mut seen_deletions = HashSet::new();
        deletions.retain(|item| {
            seen_deletions.insert((item.entity_type.clone(), item.entity_id.clone()))
        });

        Ok((
            revision,
            SyncBundle {
                schema_version: current_schema_version(&conn)?,
                generated_at,
                semesters,
                courses,
                events,
                canvas_deadlines,
                schedule_exceptions,
                semester_dates,
                deletions,
                ai_results,
            },
        ))
    }

    /// Return current canonical rows for the exact entities a client uploaded,
    /// plus a deletion for any uploaded entity the authority does not have. This
    /// is appended to a delta response so a rejected upload is reverted on the
    /// client instead of silently diverging.
    pub fn export_sync_rows_for_ids(&self, ids: &SyncEchoIds) -> Result<SyncBundle, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let now = Utc::now().to_rfc3339();
        let mut deletions = Vec::new();

        let mut semesters = read_semesters(&conn)?;
        semesters.retain(|item| ids.semesters.contains(&item.id));
        for id in ids.semesters.iter() {
            if !semesters.iter().any(|item| &item.id == id) {
                deletions.push(SyncDeletion {
                    entity_type: "semester".to_string(),
                    entity_id: id.clone(),
                    deleted_at: now.clone(),
                });
            }
        }

        let mut courses = read_sync_courses(&conn)?;
        courses.retain(|item| ids.courses.contains(&item.id));
        for id in ids.courses.iter() {
            if !courses.iter().any(|item| &item.id == id) {
                deletions.push(SyncDeletion {
                    entity_type: "course".to_string(),
                    entity_id: id.clone(),
                    deleted_at: now.clone(),
                });
            }
        }

        let mut events = read_sync_events(&conn)?;
        events.retain(|item| ids.events.contains(&item.id));
        for id in ids.events.iter() {
            if !events.iter().any(|item| &item.id == id) {
                deletions.push(SyncDeletion {
                    entity_type: "event".to_string(),
                    entity_id: id.clone(),
                    deleted_at: now.clone(),
                });
            }
        }

        let mut canvas_deadlines = read_sync_deadlines(&conn)?;
        canvas_deadlines.retain(|item| {
            ids.deadlines.contains(&item.id) || ids.deadline_uids.contains(&item.canvas_uid)
        });

        let mut schedule_exceptions = read_sync_schedule_exceptions(&conn)?;
        schedule_exceptions.retain(|item| ids.exceptions.contains(&item.id));
        for id in ids.exceptions.iter() {
            if !schedule_exceptions.iter().any(|item| &item.id == id) {
                deletions.push(SyncDeletion {
                    entity_type: "schedule_exception".to_string(),
                    entity_id: id.clone(),
                    deleted_at: now.clone(),
                });
            }
        }

        let mut semester_dates = read_sync_semester_dates(&conn)?;
        semester_dates.retain(|item| ids.semester_dates.contains(&item.id));
        for id in ids.semester_dates.iter() {
            if !semester_dates.iter().any(|item| &item.id == id) {
                deletions.push(SyncDeletion {
                    entity_type: "semester_date".to_string(),
                    entity_id: id.clone(),
                    deleted_at: now.clone(),
                });
            }
        }

        let mut ai_results = read_local_ai_results(&conn)?;
        ai_results.retain(|item| ids.ai_results.contains(&item.id));
        for id in ids.ai_results.iter() {
            if !ai_results.iter().any(|item| &item.id == id) {
                deletions.push(SyncDeletion {
                    entity_type: "ai_result".to_string(),
                    entity_id: id.clone(),
                    deleted_at: now.clone(),
                });
            }
        }

        Ok(SyncBundle {
            schema_version: current_schema_version(&conn)?,
            generated_at: now,
            semesters,
            courses,
            events,
            canvas_deadlines,
            schedule_exceptions,
            semester_dates,
            deletions,
            ai_results,
        })
    }

    /// Apply a Windows-authority bundle on a client. Unlike `merge_sync_bundle`,
    /// this does not use last-write-wins: the authority's values replace local
    /// values even when the local timestamp is newer. `replace_all` is used for
    /// the initial snapshot; deletions are applied before upserts.
    pub fn apply_authoritative_bundle(
        &self,
        bundle: SyncBundle,
        replace_all: bool,
    ) -> Result<SyncMergeSummary, String> {
        let mut summary = SyncMergeSummary::default();
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        if bundle.schema_version > current_schema_version(&conn)? {
            return Err("The authority database schema is newer than this application".to_string());
        }
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start authoritative apply: {error}"))?;
        if replace_all {
            transaction
                .execute_batch(
                    "DELETE FROM calendar_events;
                     DELETE FROM schedule_exceptions;
                     DELETE FROM semester_dates;
                     DELETE FROM class_sessions;
                     DELETE FROM courses;
                     DELETE FROM semesters;
                     DELETE FROM canvas_deadlines;
                     DELETE FROM synced_ai_results;",
                )
                .map_err(|error| format!("Cannot clear local schedule for initial sync: {error}"))?;
        }

        for deletion in &bundle.deletions {
            apply_authoritative_deletion(&transaction, deletion, &mut summary)?;
        }

        for semester in bundle.semesters {
            let existed = exists_in(&transaction, "semesters", &semester.id)?;
            transaction
                .execute(
                    "INSERT INTO semesters
                        (id, name, academic_year, start_date, end_date, is_archived, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(id) DO UPDATE SET
                        name = excluded.name,
                        academic_year = excluded.academic_year,
                        start_date = excluded.start_date,
                        end_date = excluded.end_date,
                        is_archived = excluded.is_archived,
                        updated_at = excluded.updated_at",
                    params![
                        semester.id,
                        semester.name,
                        semester.academic_year,
                        semester.start_date,
                        semester.end_date,
                        semester.is_archived as i64,
                        semester.created_at,
                        semester.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot apply authoritative semester: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for course in bundle.courses {
            let kept_sessions: HashSet<String> =
                course.sessions.iter().map(|session| session.id.clone()).collect();
            let existed = exists_in(&transaction, "courses", &course.id)?;
            transaction
                .execute(
                    "INSERT INTO courses
                        (id, semester_id, code, name, section, component, credits, grading_basis,
                         instructor, color, notes, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        code = excluded.code,
                        name = excluded.name,
                        section = excluded.section,
                        component = excluded.component,
                        credits = excluded.credits,
                        grading_basis = excluded.grading_basis,
                        instructor = excluded.instructor,
                        color = excluded.color,
                        notes = excluded.notes,
                        updated_at = excluded.updated_at",
                    params![
                        course.id,
                        course.semester_id,
                        course.code,
                        course.name,
                        course.section,
                        course.component,
                        course.credits,
                        course.grading_basis,
                        course.instructor,
                        course.color,
                        course.notes,
                        course.created_at,
                        course.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot apply authoritative course: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
            for session in course.sessions {
                let existed = exists_in(&transaction, "class_sessions", &session.id)?;
                transaction
                    .execute(
                        "INSERT INTO class_sessions
                            (id, course_id, weekday, start_time, end_time, classroom, first_date,
                             last_date, recurrence_rule, teaching_weeks, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                         ON CONFLICT(id) DO UPDATE SET
                            course_id = excluded.course_id,
                            weekday = excluded.weekday,
                            start_time = excluded.start_time,
                            end_time = excluded.end_time,
                            classroom = excluded.classroom,
                            first_date = excluded.first_date,
                            last_date = excluded.last_date,
                            recurrence_rule = excluded.recurrence_rule,
                            teaching_weeks = excluded.teaching_weeks,
                            updated_at = excluded.updated_at",
                        params![
                            session.id,
                            course.id,
                            session.weekday,
                            session.start_time,
                            session.end_time,
                            session.classroom,
                            session.first_date,
                            session.last_date,
                            session.recurrence_rule,
                            session.teaching_weeks,
                            session.created_at,
                            session.updated_at
                        ],
                    )
                    .map_err(|error| format!("Cannot apply authoritative class session: {error}"))?;
                if existed { summary.updated += 1 } else { summary.inserted += 1 }
            }
            // The authority's course aggregate is complete. Remove local
            // sessions the authority no longer has so a rejected offline
            // addition cannot survive on the client.
            let mut statement = transaction
                .prepare("SELECT id FROM class_sessions WHERE course_id = ?1")
                .map_err(|error| format!("Cannot read authoritative sessions: {error}"))?;
            let local_sessions: Vec<String> = statement
                .query_map(params![course.id], |row| row.get(0))
                .map_err(|error| format!("Cannot read authoritative sessions: {error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("Cannot decode authoritative sessions: {error}"))?;
            drop(statement);
            for session_id in local_sessions {
                if !kept_sessions.contains(&session_id) {
                    let changed = transaction
                        .execute(
                            "DELETE FROM class_sessions WHERE id = ?1",
                            params![session_id],
                        )
                        .map_err(|error| format!("Cannot remove stale authoritative session: {error}"))?;
                    if changed > 0 { summary.deleted += 1; }
                }
            }
        }

        for event in bundle.events {
            let existed = exists_in(&transaction, "calendar_events", &event.id)?;
            transaction
                .execute(
                    "INSERT INTO calendar_events
                        (id, semester_id, title, description, location, start_at, end_at, all_day,
                         event_type, completed, source, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        title = excluded.title,
                        description = excluded.description,
                        location = excluded.location,
                        start_at = excluded.start_at,
                        end_at = excluded.end_at,
                        all_day = excluded.all_day,
                        event_type = excluded.event_type,
                        completed = excluded.completed,
                        source = excluded.source,
                        updated_at = excluded.updated_at",
                    params![
                        event.id,
                        event.semester_id,
                        event.title,
                        event.description,
                        event.location,
                        event.start_at,
                        event.end_at,
                        event.all_day as i64,
                        event.event_type,
                        event.completed as i64,
                        event.source,
                        event.created_at,
                        event.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot apply authoritative event: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for deadline in bundle.canvas_deadlines {
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT id FROM canvas_deadlines WHERE canvas_uid = ?1",
                    params![deadline.canvas_uid],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("Cannot find authoritative Canvas deadline: {error}"))?;
            let existed = existing.is_some();
            let id = existing.unwrap_or(deadline.id);
            transaction
                .execute(
                    "INSERT INTO canvas_deadlines
                        (id, canvas_uid, title, course_name, due_at, description, submission_status,
                         last_synced_at, created_at, updated_at, all_day, is_cancelled, timezone,
                         due_override_at, planned_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT(id) DO UPDATE SET
                        canvas_uid = excluded.canvas_uid,
                        title = excluded.title,
                        course_name = excluded.course_name,
                        due_at = excluded.due_at,
                        description = excluded.description,
                        submission_status = excluded.submission_status,
                        last_synced_at = excluded.last_synced_at,
                        all_day = excluded.all_day,
                        is_cancelled = excluded.is_cancelled,
                        timezone = excluded.timezone,
                        due_override_at = excluded.due_override_at,
                        planned_at = excluded.planned_at,
                        updated_at = excluded.updated_at",
                    params![
                        id,
                        deadline.canvas_uid,
                        deadline.title,
                        deadline.course_name,
                        deadline.due_at,
                        deadline.description,
                        deadline.submission_status,
                        deadline.last_synced_at,
                        deadline.created_at,
                        deadline.updated_at,
                        deadline.all_day as i64,
                        deadline.cancelled as i64,
                        deadline.timezone,
                        deadline.due_override_at,
                        deadline.planned_at
                    ],
                )
                .map_err(|error| format!("Cannot apply authoritative Canvas deadline: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for exception in bundle.schedule_exceptions {
            let existed = exists_in(&transaction, "schedule_exceptions", &exception.id)?;
            transaction
                .execute(
                    "INSERT INTO schedule_exceptions
                        (id, class_session_id, original_date, exception_type, new_date, new_start_time,
                         new_end_time, new_classroom, note, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(id) DO UPDATE SET
                        class_session_id = excluded.class_session_id,
                        original_date = excluded.original_date,
                        exception_type = excluded.exception_type,
                        new_date = excluded.new_date,
                        new_start_time = excluded.new_start_time,
                        new_end_time = excluded.new_end_time,
                        new_classroom = excluded.new_classroom,
                        note = excluded.note,
                        updated_at = excluded.updated_at",
                    params![
                        exception.id,
                        exception.class_session_id,
                        exception.original_date,
                        exception.exception_type,
                        exception.new_date,
                        exception.new_start_time,
                        exception.new_end_time,
                        exception.new_classroom,
                        exception.note,
                        exception.created_at,
                        exception.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot apply authoritative schedule exception: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for entry in bundle.semester_dates {
            let existed = exists_in(&transaction, "semester_dates", &entry.id)?;
            transaction
                .execute(
                    "INSERT INTO semester_dates
                        (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        kind = excluded.kind,
                        start_date = excluded.start_date,
                        end_date = excluded.end_date,
                        title = excluded.title,
                        notes = excluded.notes,
                        teaching_week = excluded.teaching_week,
                        updated_at = excluded.updated_at",
                    params![
                        entry.id,
                        entry.semester_id,
                        entry.kind,
                        entry.start_date,
                        entry.end_date,
                        entry.title,
                        entry.notes,
                        entry.created_at,
                        entry.updated_at,
                        entry.teaching_week
                    ],
                )
                .map_err(|error| format!("Cannot apply authoritative academic date: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        if bundle.ai_results.len() > 5000 {
            return Err("Too many structured AI results".into());
        }
        for item in bundle.ai_results {
            validate_sync_ai_result(&item)?;
            let existed = exists_in(&transaction, "synced_ai_results", &item.id)?;
            let json = serde_json::to_string(&item)
                .map_err(|_| "Cannot encode structured AI result")?;
            transaction
                .execute(
                    "INSERT INTO synced_ai_results (id, data_json, updated_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET data_json = excluded.data_json, updated_at = excluded.updated_at",
                    params![item.id, json, item.updated_at],
                )
                .map_err(|_| "Cannot store structured AI result")?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        transaction
            .commit()
            .map_err(|error| format!("Cannot commit authoritative apply: {error}"))?;
        Ok(summary)
    }

    pub fn merge_sync_bundle(&self, bundle: SyncBundle) -> Result<SyncMergeSummary, String> {
        let mut summary = SyncMergeSummary::default();
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let current = current_schema_version(&conn)?;
        if bundle.schema_version > current {
            return Err("Remote database schema is newer than this application".to_string());
        }
        let incoming_schema_version = bundle.schema_version;
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start sync merge: {error}"))?;
        let session_deletions: HashSet<String> = bundle.deletions.iter()
            .filter(|item| item.entity_type == "session")
            .map(|item| item.entity_id.clone()).collect();

        for semester in bundle.semesters {
            if deletion_blocks_record(&transaction, "semester", &semester.id, &semester.updated_at)? {
                summary.skipped += 1;
                continue;
            }
            match local_updated_at(&transaction, "semesters", &semester.id)? {
                Some(local) if !incoming_is_newer(&semester.updated_at, &local) => {
                    summary.skipped += 1;
                    if local != semester.updated_at {
                        summary
                            .conflicts
                            .push(format!("semester {} kept local version", semester.id));
                    }
                }
                local => {
                    let existed = local.is_some();
                    let outside: i64 = transaction.query_row("SELECT COUNT(*) FROM semester_dates WHERE semester_id=?1 AND teaching_week IS NOT NULL AND (start_date<?2 OR end_date>?3)", params![semester.id,semester.start_date,semester.end_date], |r| r.get(0)).map_err(|e| format!("Cannot verify synced teaching weeks: {e}"))?;
                    if outside != 0 {
                        summary.skipped += 1;
                        summary.conflicts.push(format!("semester {} boundary conflicts with a local teaching week", semester.id));
                        continue;
                    }
                    let result = transaction.execute(
                        "INSERT INTO semesters
                            (id, name, academic_year, start_date, end_date, is_archived, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(id) DO UPDATE SET
                            name = excluded.name,
                            academic_year = excluded.academic_year,
                            start_date = excluded.start_date,
                            end_date = excluded.end_date,
                            is_archived = excluded.is_archived,
                            updated_at = excluded.updated_at",
                        params![
                            &semester.id,
                            &semester.name,
                            &semester.academic_year,
                            &semester.start_date,
                            &semester.end_date,
                            semester.is_archived as i64,
                            &semester.created_at,
                            &semester.updated_at
                        ],
                    );
                    match result {
                        Ok(_) if existed => {
                            summary.updated += 1;
                            summary.conflicts.push(format!("semester {} replaced by newer incoming version", semester.id));
                        },
                        Ok(_) => summary.inserted += 1,
                        Err(error) => summary.conflicts.push(format!(
                            "semester {} skipped: {}",
                            semester.id, error
                        )),
                    }
                }
            }
        }

        for course in bundle.courses {
            if deletion_blocks_record(&transaction, "course", &course.id, &course.updated_at)? {
                summary.skipped += 1;
                continue;
            }
            let semester_exists: i64 = transaction
                .query_row(
                    "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                    params![course.semester_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify synced semester: {error}"))?;
            if semester_exists == 0 {
                summary.skipped += 1;
                summary.conflicts.push(format!(
                    "course {} skipped because semester {} is missing",
                    course.id, course.semester_id
                ));
                continue;
            }
            let local = local_updated_at(&transaction, "courses", &course.id)?;
            let update_course = !local.as_ref().is_some_and(|local| !incoming_is_newer(&course.updated_at, local));
            if !update_course {
                summary.skipped += 1;
                if local.as_ref().is_some_and(|value| incoming_is_newer(value, &course.updated_at)) {
                    summary.conflicts.push(format!("course {} kept local version", course.id));
                }
            }
            let existed = local.is_some();
            if update_course {
            if existed { summary.conflicts.push(format!("course {} replaced by newer incoming version", course.id)); }
            transaction
                .execute(
                    "INSERT INTO courses
                        (id, semester_id, code, name, section, component, credits, grading_basis,
                         instructor, color, notes, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        code = excluded.code,
                        name = excluded.name,
                        section = excluded.section,
                        component = excluded.component,
                        credits = excluded.credits,
                        grading_basis = excluded.grading_basis,
                        instructor = excluded.instructor,
                        color = excluded.color,
                        notes = excluded.notes,
                        updated_at = excluded.updated_at",
                    params![
                        &course.id,
                        &course.semester_id,
                        course.code.as_deref(),
                        &course.name,
                        course.section.as_deref(),
                        course.component.as_deref(),
                        course.credits,
                        course.grading_basis.as_deref(),
                        course.instructor.as_deref(),
                        course.color.as_deref(),
                        course.notes.as_deref(),
                        &course.created_at,
                        &course.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot merge synced course: {error}"))?;
            if existed { summary.updated += 1; } else { summary.inserted += 1; }
            }
            let mut kept_sessions = HashSet::new();
            for session in course.sessions {
                kept_sessions.insert(session.id.clone());
                if deletion_blocks_record(&transaction, "session", &session.id, &session.updated_at)? {
                    summary.skipped += 1;
                    continue;
                }
                let local_session: Option<String> = transaction
                    .query_row("SELECT updated_at FROM class_sessions WHERE id = ?1", params![session.id], |row| row.get(0))
                    .optional().map_err(|error| format!("Cannot read synced session: {error}"))?;
                if local_session.as_ref().is_some_and(|updated| !incoming_is_newer(&session.updated_at, updated)) {
                    if local_session.as_ref().is_some_and(|updated| incoming_is_newer(updated, &session.updated_at)) {
                        summary.conflicts.push(format!("session {} kept local version", session.id));
                    }
                    continue;
                }
                if local_session.is_some() { summary.conflicts.push(format!("session {} replaced by newer incoming version", session.id)); }
                transaction
                    .execute(
                        "INSERT INTO class_sessions
                            (id, course_id, weekday, start_time, end_time, classroom, first_date,
                             last_date, recurrence_rule, teaching_weeks, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                         ON CONFLICT(id) DO UPDATE SET
                            course_id = excluded.course_id,
                            weekday = excluded.weekday,
                            start_time = excluded.start_time,
                            end_time = excluded.end_time,
                            classroom = excluded.classroom,
                            first_date = excluded.first_date,
                            last_date = excluded.last_date,
                            recurrence_rule = excluded.recurrence_rule,
                            teaching_weeks = excluded.teaching_weeks,
                            updated_at = excluded.updated_at",
                        params![
                            &session.id,
                            &course.id,
                            session.weekday,
                            &session.start_time,
                            &session.end_time,
                            session.classroom.as_deref(),
                            session.first_date.as_deref(),
                            session.last_date.as_deref(),
                            session.recurrence_rule.as_deref(),
                            &session.teaching_weeks,
                            &session.created_at,
                            &session.updated_at
                        ],
                    )
                    .map_err(|error| format!("Cannot merge synced class session: {error}"))?;
            }
            let existing_sessions: Vec<String> = {
                let mut statement = transaction
                    .prepare("SELECT id FROM class_sessions WHERE course_id = ?1")
                    .map_err(|error| format!("Cannot prepare synced sessions: {error}"))?;
                statement
                    .query_map(params![course.id], |row| row.get::<_, String>(0))
                    .map_err(|error| format!("Cannot read synced sessions: {error}"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| format!("Cannot decode synced sessions: {error}"))?
            };
            for stale in existing_sessions {
                if !kept_sessions.contains(&stale) && !session_deletions.contains(&stale) {
                    // Absence in an aggregate is not proof of deletion; another
                    // device may have added this session concurrently.
                    summary.conflicts.push(format!("session {} retained: absent from incoming course", stale));
                }
            }
        }

        for event in bundle.events {
            if deletion_blocks_record(&transaction, "event", &event.id, &event.updated_at)? {
                summary.skipped += 1;
                continue;
            }
            let local = local_updated_at(&transaction, "calendar_events", &event.id)?;
            if local.as_ref().is_some_and(|local| !incoming_is_newer(&event.updated_at, local)) {
                summary.skipped += 1;
                if local.as_ref().is_some_and(|value| incoming_is_newer(value, &event.updated_at)) {
                    summary.conflicts.push(format!("event {} kept local version", event.id));
                }
                continue;
            }
            let semester_id = match event.semester_id {
                Some(id) => {
                    let exists: i64 = transaction
                        .query_row(
                            "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                            params![id],
                            |row| row.get(0),
                        )
                        .map_err(|error| format!("Cannot verify event semester: {error}"))?;
                    if exists > 0 { Some(id) } else {
                        summary.skipped += 1;
                        summary.conflicts.push(format!("event {} skipped because semester {} is missing", event.id, id));
                        continue;
                    }
                }
                None => None,
            };
            let existed = local.is_some();
            if existed { summary.conflicts.push(format!("event {} replaced by newer incoming version", event.id)); }
            transaction
                .execute(
                    "INSERT INTO calendar_events
                        (id, semester_id, title, description, location, start_at, end_at, all_day,
                         event_type, completed, source, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        title = excluded.title,
                        description = excluded.description,
                        location = excluded.location,
                        start_at = excluded.start_at,
                        end_at = excluded.end_at,
                        all_day = excluded.all_day,
                        event_type = excluded.event_type,
                        completed = excluded.completed,
                        source = excluded.source,
                        updated_at = excluded.updated_at",
                    params![
                        &event.id,
                        semester_id,
                        &event.title,
                        event.description.as_deref(),
                        event.location.as_deref(),
                        &event.start_at,
                        &event.end_at,
                        event.all_day as i64,
                        &event.event_type,
                        event.completed as i64,
                        &event.source,
                        &event.created_at,
                        &event.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot merge synced event: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for deadline in bundle.canvas_deadlines {
            let existing: Option<(String, String)> = transaction
                .query_row(
                    "SELECT id, updated_at FROM canvas_deadlines WHERE canvas_uid = ?1",
                    params![deadline.canvas_uid],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|error| format!("Cannot read synced Canvas deadline: {error}"))?;
            if existing
                .as_ref()
                .is_some_and(|(_, local)| !incoming_is_newer(&deadline.updated_at, local))
            {
                summary.skipped += 1;
                if existing.as_ref().is_some_and(|(_, value)| incoming_is_newer(value, &deadline.updated_at)) {
                    summary.conflicts.push(format!("deadline {} kept local version", deadline.id));
                }
                continue;
            }
            let existed = existing.is_some();
            if existed { summary.conflicts.push(format!("deadline {} replaced by newer incoming version", deadline.id)); }
            let id = existing.as_ref().map(|(id, _)| id.clone()).unwrap_or(deadline.id);
            transaction
                .execute(
                    "INSERT INTO canvas_deadlines
                        (id, canvas_uid, title, course_name, due_at, description, submission_status,
                         last_synced_at, created_at, updated_at, all_day, is_cancelled, timezone,
                         due_override_at, planned_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT(id) DO UPDATE SET
                        canvas_uid = excluded.canvas_uid,
                        title = excluded.title,
                        course_name = excluded.course_name,
                        due_at = excluded.due_at,
                        description = excluded.description,
                        submission_status = excluded.submission_status,
                        last_synced_at = excluded.last_synced_at,
                        all_day = excluded.all_day,
                        is_cancelled = excluded.is_cancelled,
                        timezone = excluded.timezone,
                        due_override_at = excluded.due_override_at,
                        planned_at = excluded.planned_at,
                        updated_at = excluded.updated_at",
                    params![
                        id,
                        &deadline.canvas_uid,
                        &deadline.title,
                        deadline.course_name.as_deref(),
                        deadline.due_at.as_deref(),
                        deadline.description.as_deref(),
                        &deadline.submission_status,
                        &deadline.last_synced_at,
                        &deadline.created_at,
                        &deadline.updated_at,
                        deadline.all_day as i64,
                        deadline.cancelled as i64,
                        deadline.timezone.as_deref(),
                        deadline.due_override_at.as_deref(),
                        deadline.planned_at.as_deref()
                    ],
                )
                .map_err(|error| format!("Cannot merge synced Canvas deadline: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for exception in bundle.schedule_exceptions {
            if deletion_blocks_record(&transaction, "schedule_exception", &exception.id, &exception.updated_at)? {
                summary.skipped += 1;
                continue;
            }
            let session_exists: i64 = transaction
                .query_row(
                    "SELECT COUNT(*) FROM class_sessions WHERE id = ?1",
                    params![exception.class_session_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify synced session: {error}"))?;
            if session_exists == 0 {
                summary.skipped += 1;
                continue;
            }
            let local = local_updated_at(&transaction, "schedule_exceptions", &exception.id)?;
            if local.as_ref().is_some_and(|local| !incoming_is_newer(&exception.updated_at, local)) {
                summary.skipped += 1;
                if local.as_ref().is_some_and(|value| incoming_is_newer(value, &exception.updated_at)) {
                    summary.conflicts.push(format!("exception {} kept local version", exception.id));
                }
                continue;
            }
            let existed = local.is_some();
            if existed { summary.conflicts.push(format!("exception {} replaced by newer incoming version", exception.id)); }
            transaction
                .execute(
                    "INSERT INTO schedule_exceptions
                        (id, class_session_id, original_date, exception_type, new_date, new_start_time,
                         new_end_time, new_classroom, note, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(id) DO UPDATE SET
                        class_session_id = excluded.class_session_id,
                        original_date = excluded.original_date,
                        exception_type = excluded.exception_type,
                        new_date = excluded.new_date,
                        new_start_time = excluded.new_start_time,
                        new_end_time = excluded.new_end_time,
                        new_classroom = excluded.new_classroom,
                        note = excluded.note,
                        updated_at = excluded.updated_at",
                    params![
                        &exception.id,
                        &exception.class_session_id,
                        &exception.original_date,
                        &exception.exception_type,
                        exception.new_date.as_deref(),
                        exception.new_start_time.as_deref(),
                        exception.new_end_time.as_deref(),
                        exception.new_classroom.as_deref(),
                        exception.note.as_deref(),
                        &exception.created_at,
                        &exception.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot merge synced exception: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for entry in bundle.semester_dates {
            if deletion_blocks_record(&transaction, "semester_date", &entry.id, &entry.updated_at)? {
                summary.skipped += 1;
                continue;
            }
            let semester_exists: i64 = transaction
                .query_row(
                    "SELECT COUNT(*) FROM semesters WHERE id = ?1",
                    params![entry.semester_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify academic date semester: {error}"))?;
            if semester_exists == 0 {
                summary.skipped += 1;
                continue;
            }
            let local = local_updated_at(&transaction, "semester_dates", &entry.id)?;
            if incoming_schema_version < 11 {
                let existing_week: Option<i64> = transaction.query_row("SELECT teaching_week FROM semester_dates WHERE id=?1", params![entry.id], |r| r.get(0)).optional().map_err(|e| format!("Cannot read local teaching week: {e}"))?.flatten();
                if existing_week.is_some() {
                    summary.skipped += 1;
                    summary.conflicts.push(format!("academic date {} uses teaching weeks unsupported by the other device", entry.id));
                    continue;
                }
            }
            if local.as_ref().is_some_and(|local| !incoming_is_newer(&entry.updated_at, local)) {
                summary.skipped += 1;
                if local.as_ref().is_some_and(|value| incoming_is_newer(value, &entry.updated_at)) {
                    summary.conflicts.push(format!("academic date {} kept local version", entry.id));
                }
                continue;
            }
            let existed = local.is_some();
            if let Some(week) = entry.teaching_week {
                let bounds: (String,String) = transaction.query_row("SELECT start_date,end_date FROM semesters WHERE id=?1", params![entry.semester_id], |r| Ok((r.get(0)?,r.get(1)?))).map_err(|e| format!("Cannot read semester bounds: {e}"))?;
                let valid = (1..=60).contains(&week) && entry.kind == "academic" && entry.start_date >= bounds.0 && entry.end_date <= bounds.1 &&
                    NaiveDate::parse_from_str(&entry.start_date, "%Y-%m-%d").ok().zip(NaiveDate::parse_from_str(&entry.end_date, "%Y-%m-%d").ok())
                        .is_some_and(|(start,end)| start.format("%Y-%m-%d").to_string() == entry.start_date && end.format("%Y-%m-%d").to_string() == entry.end_date && end >= start && (end - start).num_days() <= 6);
                let conflicts: i64 = transaction.query_row("SELECT COUNT(*) FROM semester_dates WHERE semester_id=?1 AND id<>?2 AND teaching_week IS NOT NULL AND (teaching_week=?3 OR (start_date<=?5 AND end_date>=?4))", params![entry.semester_id,entry.id,week,entry.start_date,entry.end_date], |r| r.get(0)).map_err(|e| format!("Cannot check synced teaching week: {e}"))?;
                if !valid || conflicts > 0 { summary.skipped += 1; summary.conflicts.push(format!("teaching week {} conflicts or is invalid",entry.id)); continue; }
            }
            if existed { summary.conflicts.push(format!("academic date {} replaced by newer incoming version", entry.id)); }
            transaction
                .execute(
                    "INSERT INTO semester_dates
                        (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        kind = excluded.kind,
                        start_date = excluded.start_date,
                        end_date = excluded.end_date,
                        title = excluded.title,
                        notes = excluded.notes,
                        teaching_week = excluded.teaching_week,
                        updated_at = excluded.updated_at",
                    params![
                        &entry.id,
                        &entry.semester_id,
                        &entry.kind,
                        &entry.start_date,
                        &entry.end_date,
                        &entry.title,
                        entry.notes.as_deref(),
                        &entry.created_at,
                        &entry.updated_at,
                        entry.teaching_week
                    ],
                )
                .map_err(|error| format!("Cannot merge synced academic date: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for deletion in bundle.deletions {
            apply_sync_deletion(&transaction, &deletion, &mut summary)?;
        }

        if bundle.ai_results.len() > 5000 { return Err("Too many structured AI results".into()); }
        for item in bundle.ai_results {
            validate_sync_ai_result(&item)?;
            let local: Option<String> = transaction.query_row("SELECT updated_at FROM synced_ai_results WHERE id=?1", params![item.id], |r| r.get(0)).optional().map_err(|_| "Cannot read synced AI result")?;
            if local.as_ref().is_some_and(|value| !incoming_is_newer(&item.updated_at, value)) { continue; }
            let json = serde_json::to_string(&item).map_err(|_| "Cannot encode structured AI result")?;
            transaction.execute("INSERT INTO synced_ai_results (id,data_json,updated_at) VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data_json=excluded.data_json,updated_at=excluded.updated_at", params![item.id,json,item.updated_at]).map_err(|_| "Cannot store structured AI result")?;
        }

        if !summary.conflicts.is_empty() {
            let existing: Option<String> = transaction.query_row(
                "SELECT value FROM app_settings WHERE key='sync_pending_conflicts'", [], |row| row.get(0)
            ).optional().map_err(|error| format!("Cannot read sync conflicts: {error}"))?;
            let mut issues: BTreeSet<String> = match existing {
                Some(raw) => serde_json::from_str(&raw).map_err(|_| "Stored sync conflicts are invalid".to_string())?,
                None => BTreeSet::new(),
            };
            issues.extend(summary.conflicts.iter().cloned());
            let json = serde_json::to_string(&issues).map_err(|_| "Cannot encode sync conflicts".to_string())?;
            transaction.execute("INSERT INTO app_settings(key,value,updated_at) VALUES('sync_pending_conflicts',?1,?2)
                ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                params![json, Utc::now().to_rfc3339()]).map_err(|error| format!("Cannot store sync conflicts: {error}"))?;
        }

        transaction
            .commit()
            .map_err(|error| format!("Cannot commit sync merge: {error}"))?;
        Ok(summary)
    }

    #[cfg(any(target_os = "android", test))]
    pub fn list_synced_ai_results(&self) -> Result<Vec<SyncAiResult>, String> {
        let conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let mut statement = conn.prepare("SELECT data_json FROM synced_ai_results ORDER BY updated_at DESC LIMIT 500").map_err(|_| "Cannot read structured AI results")?;
        let rows = statement.query_map([], |r| r.get::<_, String>(0)).map_err(|_| "Cannot read structured AI results")?;
        rows.map(|row| serde_json::from_str(&row.map_err(|_| "Cannot read structured AI result")?).map_err(|_| "Invalid stored structured AI result".to_string())).collect()
    }

    pub fn insert_ai_result(
        &self,
        run: &AiRun,
        suggestions: &[ActivitySuggestion],
    ) -> Result<(), String> {
        self.insert_ai_result_with_classification(run, suggestions, None)
    }

    pub fn insert_ai_result_with_classification(
        &self, run: &AiRun, suggestions: &[ActivitySuggestion], classification: Option<&crate::models::AiClassification>,
    ) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start AI result transaction: {error}"))?;
        transaction
            .execute(
                "INSERT INTO ai_runs
                    (id, provider, model, purpose, prompt_sha256, response_sha256, status,
                     error_code, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    run.id,
                    run.provider,
                    run.model,
                    run.purpose,
                    run.prompt_sha256,
                    run.response_sha256,
                    run.status,
                    run.error_code,
                    run.created_at
                ],
            )
            .map_err(|error| format!("Cannot store AI run: {error}"))?;
        for suggestion in suggestions {
            transaction
                .execute(
                    "INSERT INTO ai_activity_suggestions
                        (id, source_kind, source_ref, title, description, location, start_at,
                         end_at, confidence, status, created_at, bilingual_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11)",
                    params![
                        suggestion.id,
                        suggestion.source_kind,
                        suggestion.source_ref,
                        suggestion.title,
                        suggestion.description,
                        suggestion.location,
                        suggestion.start_at,
                        suggestion.end_at,
                        suggestion.confidence,
                        suggestion.created_at,
                        suggestion.bilingual_json
                    ],
                )
                .map_err(|error| format!("Cannot store AI suggestion: {error}"))?;
        }
        if let Some(item) = classification {
            transaction.execute("INSERT INTO ai_classifications (id,source_kind,importance,reason_zh,reason_en,created_at,source_ref) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![item.id,item.source_kind,item.importance,item.reason_zh,item.reason_en,item.created_at,item.source_ref]).map_err(|e| format!("Cannot store AI classification: {e}"))?;
        }
        transaction
            .commit()
            .map_err(|error| format!("Cannot commit AI result: {error}"))
    }

    pub fn has_ai_classification(&self, source_kind: &str, source_ref: &str) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM ai_classifications WHERE source_kind = ?1 AND source_ref = ?2",
                params![source_kind, source_ref],
                |row| row.get(0),
            )
            .map_err(|error| format!("Cannot check AI classification: {error}"))?;
        Ok(count > 0)
    }

    pub fn list_ai_classifications(&self) -> Result<Vec<crate::models::AiClassification>, String> {
        let conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let mut stmt = conn.prepare("SELECT id,source_kind,importance,reason_zh,reason_en,created_at,source_ref FROM ai_classifications ORDER BY created_at DESC LIMIT 100").map_err(|e| format!("Cannot list classifications: {e}"))?;
        let rows = stmt.query_map([], |r| Ok(crate::models::AiClassification { id:r.get(0)?,source_kind:r.get(1)?,importance:r.get(2)?,reason_zh:r.get(3)?,reason_en:r.get(4)?,created_at:r.get(5)?,source_ref:r.get(6)? })).map_err(|e| format!("Cannot read classifications: {e}"))?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e| format!("Cannot decode classifications: {e}"))
    }

    pub fn list_activity_suggestions(
        &self,
        status: Option<&str>,
    ) -> Result<Vec<ActivitySuggestion>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let sql = if status.is_some() {
            "SELECT id, source_kind, source_ref, title, description, location, start_at, end_at,
                    confidence, status, created_at, reviewed_at, event_id, bilingual_json
             FROM ai_activity_suggestions WHERE status = ?1
             ORDER BY created_at DESC"
        } else {
            "SELECT id, source_kind, source_ref, title, description, location, start_at, end_at,
                    confidence, status, created_at, reviewed_at, event_id, bilingual_json
             FROM ai_activity_suggestions
             ORDER BY CASE status WHEN 'pending' THEN 0 ELSE 1 END, created_at DESC"
        };
        let mut statement = conn
            .prepare(sql)
            .map_err(|error| format!("Cannot prepare AI suggestions: {error}"))?;
        if let Some(status) = status {
            statement
                .query_map(params![status], map_activity_suggestion)
                .map_err(|error| format!("Cannot read AI suggestions: {error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("Cannot decode AI suggestions: {error}"))
        } else {
            statement
                .query_map([], map_activity_suggestion)
                .map_err(|error| format!("Cannot read AI suggestions: {error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("Cannot decode AI suggestions: {error}"))
        }
    }

    pub fn get_activity_suggestion(&self, suggestion_id: &str) -> Result<ActivitySuggestion, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.query_row(
            "SELECT id, source_kind, source_ref, title, description, location, start_at, end_at,
                    confidence, status, created_at, reviewed_at, event_id, bilingual_json
             FROM ai_activity_suggestions WHERE id = ?1",
            params![suggestion_id],
            map_activity_suggestion,
        )
        .optional()
        .map_err(|error| format!("Cannot read AI suggestion: {error}"))?
        .ok_or_else(|| "AI suggestion not found".to_string())
    }

    pub fn mark_activity_suggestion(
        &self,
        suggestion_id: &str,
        status: &str,
        event_id: Option<&str>,
    ) -> Result<(), String> {
        if status != "accepted" && status != "rejected" {
            return Err("AI suggestion status must be accepted or rejected".to_string());
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let changed = conn
            .execute(
                "UPDATE ai_activity_suggestions
                 SET status = ?1, reviewed_at = ?2, event_id = ?3
                 WHERE id = ?4 AND status = 'pending'",
                params![status, Utc::now().to_rfc3339(), event_id, suggestion_id],
            )
            .map_err(|error| format!("Cannot review AI suggestion: {error}"))?;
        if changed == 0 {
            return Err("AI suggestion is missing or already reviewed".to_string());
        }
        Ok(())
    }

    pub fn accept_ai_suggestion(&self, suggestion_id: &str, input: CreateEventInput) -> Result<(), String> {
        if input.semester_id.is_some() { return Err("AI event cannot set a semester here".into()); }
        let values = validate_event_values(&input.title, "personal", &input.start_at, &input.end_at, false, input.location.as_deref(), input.description.as_deref())?;
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let tx = conn.transaction().map_err(|e| format!("Cannot start AI review: {e}"))?;
        let status: Option<String> = tx.query_row("SELECT status FROM ai_activity_suggestions WHERE id=?1", params![suggestion_id], |r| r.get(0)).optional().map_err(|e| format!("Cannot read AI review: {e}"))?;
        if status.as_deref() != Some("pending") { return Err("AI suggestion is missing or already reviewed".into()); }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        tx.execute("INSERT INTO calendar_events (id,semester_id,title,description,location,start_at,end_at,all_day,event_type,completed,source,created_at,updated_at) VALUES (?1,NULL,?2,?3,?4,?5,?6,0,'personal',0,'local',?7,?7)", params![id,values.title,values.description,values.location,values.start_at,values.end_at,now]).map_err(|e| format!("Cannot create AI event: {e}"))?;
        let changed = tx.execute("UPDATE ai_activity_suggestions SET status='accepted',reviewed_at=?2,event_id=?3 WHERE id=?1 AND status='pending'", params![suggestion_id,now,id]).map_err(|e| format!("Cannot save AI review: {e}"))?;
        if changed != 1 { return Err("AI suggestion was already reviewed".into()); }
        tx.commit().map_err(|e| format!("Cannot commit AI review: {e}"))
    }

    pub fn list_ai_runs(&self, limit: i64) -> Result<Vec<AiRun>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT id, provider, model, purpose, prompt_sha256, response_sha256, status,
                        error_code, created_at
                 FROM ai_runs ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|error| format!("Cannot prepare AI runs: {error}"))?;
        statement
            .query_map(params![limit], |row| {
                Ok(AiRun {
                    id: row.get(0)?,
                    provider: row.get(1)?,
                    model: row.get(2)?,
                    purpose: row.get(3)?,
                    prompt_sha256: row.get(4)?,
                    response_sha256: row.get(5)?,
                    status: row.get(6)?,
                    error_code: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })
            .map_err(|error| format!("Cannot read AI runs: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode AI runs: {error}"))
    }

    pub fn cleanup_ai_data(&self, retention_days: i64) -> Result<AiCleanupSummary, String> {
        if !(1..=3650).contains(&retention_days) {
            return Err("AI retention days must be between 1 and 3650".to_string());
        }
        let cutoff = (Utc::now() - chrono::Duration::days(retention_days)).to_rfc3339();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        // Structured results, including reviewed/rejected ones, are not raw AI data.
        let deleted_suggestions = 0;
        let deleted_runs = conn
            .execute(
                "DELETE FROM ai_runs WHERE created_at < ?1",
                params![cutoff],
            )
            .map_err(|error| format!("Cannot clean AI runs: {error}"))?;
        Ok(AiCleanupSummary {
            deleted_suggestions,
            deleted_runs,
        })
    }

    pub fn dashboard(&self) -> Result<DashboardState, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;

        let schema_version = current_schema_version(&conn)?;
        let counts = conn
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM semesters),
                    (SELECT COUNT(*) FROM courses),
                    (SELECT COUNT(*) FROM class_sessions),
                    (SELECT COUNT(*) FROM calendar_events),
                    (SELECT COUNT(*) FROM canvas_deadlines WHERE is_cancelled = 0)",
                [],
                |row| {
                    Ok(EntityCounts {
                        semesters: row.get(0)?,
                        courses: row.get(1)?,
                        class_sessions: row.get(2)?,
                        events: row.get(3)?,
                        deadlines: row.get(4)?,
                    })
                },
            )
            .map_err(|error| format!("Cannot read dashboard counts: {error}"))?;

        let semesters = read_semesters(&conn)?;
        let active_semester_id = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'active_semester_id'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read active semester: {error}"))?;

        let now = Utc::now().to_rfc3339();
        let mut statement = conn
            .prepare(
                "SELECT id, title, start_at, end_at, all_day, event_type, completed, location, description
                 FROM calendar_events
                 WHERE end_at >= ?1
                 ORDER BY start_at ASC
                 LIMIT 8",
            )
            .map_err(|error| format!("Cannot prepare upcoming events: {error}"))?;

        let upcoming_events = statement
            .query_map(params![now], |row| {
                Ok(CalendarEvent {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    start_at: row.get(2)?,
                    end_at: row.get(3)?,
                    all_day: row.get::<_, i64>(4)? != 0,
                    event_type: row.get(5)?,
                    completed: row.get::<_, i64>(6)? != 0,
                    location: row.get(7)?,
                    description: row.get(8)?,
                })
            })
            .map_err(|error| format!("Cannot read upcoming events: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode upcoming events: {error}"))?;

        Ok(DashboardState {
            schema_version,
            counts,
            semesters,
            upcoming_events,
            active_semester_id,
        })
    }
}

fn migrate(conn: &mut Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(|error| format!("Cannot initialize migration table: {error}"))?;

    let applied = current_schema_version(conn)?;
    for (index, sql) in MIGRATIONS.iter().enumerate() {
        let version = (index + 1) as i64;
        if version <= applied {
            continue;
        }

        let transaction = conn
            .transaction()
            .map_err(|error| format!("Cannot start migration {version}: {error}"))?;
        transaction
            .execute_batch(sql)
            .map_err(|error| format!("Migration {version} failed: {error}"))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![version, Utc::now().to_rfc3339()],
            )
            .map_err(|error| format!("Cannot record migration {version}: {error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("Cannot commit migration {version}: {error}"))?;
    }

    Ok(())
}

fn current_schema_version(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )
    .map_err(|error| format!("Cannot read schema version: {error}"))
}

struct ScheduleExceptionValues {
    original_date: String,
    exception_type: String,
    new_date: Option<String>,
    new_start_time: Option<String>,
    new_end_time: Option<String>,
    new_classroom: Option<String>,
    note: Option<String>,
}

fn validate_schedule_exception(
    input: &CreateScheduleExceptionInput,
) -> Result<ScheduleExceptionValues, String> {
    let original = NaiveDate::parse_from_str(input.original_date.trim(), "%Y-%m-%d")
        .map_err(|_| "Original class date must use YYYY-MM-DD".to_string())?;
    let exception_type = match input.exception_type.as_str() {
        "cancelled" | "moved" | "makeup" => input.exception_type.clone(),
        _ => return Err("Unsupported schedule exception type".to_string()),
    };
    let note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if note.as_ref().is_some_and(|value| value.chars().count() > 1000) {
        return Err("Schedule exception note must be 1000 characters or fewer".to_string());
    }

    if exception_type == "cancelled" {
        return Ok(ScheduleExceptionValues {
            original_date: original.format("%Y-%m-%d").to_string(),
            exception_type,
            new_date: None,
            new_start_time: None,
            new_end_time: None,
            new_classroom: None,
            note,
        });
    }

    let new_date = NaiveDate::parse_from_str(
        input
            .new_date
            .as_deref()
            .ok_or_else(|| "A new date is required for moved or make-up classes".to_string())?
            .trim(),
        "%Y-%m-%d",
    )
    .map_err(|_| "New class date must use YYYY-MM-DD".to_string())?;
    let start = NaiveTime::parse_from_str(
        input
            .new_start_time
            .as_deref()
            .ok_or_else(|| "A new start time is required".to_string())?
            .trim(),
        "%H:%M",
    )
    .map_err(|_| "New class start time must use HH:MM".to_string())?;
    let end = NaiveTime::parse_from_str(
        input
            .new_end_time
            .as_deref()
            .ok_or_else(|| "A new end time is required".to_string())?
            .trim(),
        "%H:%M",
    )
    .map_err(|_| "New class end time must use HH:MM".to_string())?;
    if end <= start {
        return Err("New class end time must be later than its start time".to_string());
    }
    let new_classroom = input
        .new_classroom
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if new_classroom
        .as_ref()
        .is_some_and(|value| value.chars().count() > 120)
    {
        return Err("New classroom must be 120 characters or fewer".to_string());
    }

    Ok(ScheduleExceptionValues {
        original_date: original.format("%Y-%m-%d").to_string(),
        exception_type,
        new_date: Some(new_date.format("%Y-%m-%d").to_string()),
        new_start_time: Some(start.format("%H:%M").to_string()),
        new_end_time: Some(end.format("%H:%M").to_string()),
        new_classroom,
        note,
    })
}

fn record_deletion(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    deleted_at: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO sync_deletions (entity_type, entity_id, deleted_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(entity_type, entity_id)
         DO UPDATE SET deleted_at = excluded.deleted_at
         WHERE julianday(excluded.deleted_at) > julianday(sync_deletions.deleted_at)",
        params![entity_type, entity_id, deleted_at],
    )
    .map_err(|error| format!("Cannot record deletion tombstone: {error}"))?;
    Ok(())
}

fn deletion_blocks_record(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    updated_at: &str,
) -> Result<bool, String> {
    let deleted_at: Option<String> = conn.query_row(
        "SELECT deleted_at FROM sync_deletions WHERE entity_type = ?1 AND entity_id = ?2",
        params![entity_type, entity_id], |row| row.get(0),
    ).optional().map_err(|error| format!("Cannot read sync tombstone: {error}"))?;
    Ok(deleted_at.as_ref().is_some_and(|deleted| !incoming_is_newer(updated_at, deleted)))
}

fn local_updated_at(
    conn: &Connection,
    table: &str,
    entity_id: &str,
) -> Result<Option<String>, String> {
    let sql = match table {
        "semesters" | "courses" | "class_sessions" | "calendar_events" | "schedule_exceptions" | "semester_dates" => {
            format!("SELECT updated_at FROM {table} WHERE id = ?1")
        }
        _ => return Err("Unsupported sync entity table".to_string()),
    };
    conn.query_row(&sql, params![entity_id], |row| row.get(0))
        .optional()
        .map_err(|error| format!("Cannot read local sync version: {error}"))
}

fn incoming_is_newer(incoming: &str, local: &str) -> bool {
    match (
        DateTime::parse_from_rfc3339(incoming),
        DateTime::parse_from_rfc3339(local),
    ) {
        (Ok(incoming), Ok(local)) => incoming > local,
        _ => incoming > local,
    }
}

fn map_activity_suggestion(row: &rusqlite::Row<'_>) -> rusqlite::Result<ActivitySuggestion> {
    Ok(ActivitySuggestion {
        id: row.get(0)?,
        source_kind: row.get(1)?,
        source_ref: row.get(2)?,
        title: row.get(3)?,
        description: row.get(4)?,
        location: row.get(5)?,
        start_at: row.get(6)?,
        end_at: row.get(7)?,
        confidence: row.get(8)?,
        status: row.get(9)?,
        created_at: row.get(10)?,
        reviewed_at: row.get(11)?,
        event_id: row.get(12)?,
        bilingual_json: row.get(13)?,
    })
}

fn parse_canvas_instant(value: &str) -> Result<DateTime<Utc>, String> {
    if let Ok(parsed) = DateTime::parse_from_rfc3339(value) {
        return Ok(parsed.with_timezone(&Utc));
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(date
            .and_hms_opt(23, 59, 59)
            .expect("valid end of day")
            .and_utc());
    }
    Err("Canvas deadline times must be RFC 3339 or YYYY-MM-DD".to_string())
}

fn timestamp_after(value: &str, since: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(value)
        .map(|value| value.with_timezone(&Utc) > since)
        .unwrap_or(false)
}

fn apply_sync_deletion(
    transaction: &rusqlite::Transaction<'_>,
    deletion: &SyncDeletion,
    summary: &mut SyncMergeSummary,
) -> Result<(), String> {
    let (table, delete_sql) = match deletion.entity_type.as_str() {
        "semester" => ("semesters", "DELETE FROM semesters WHERE id = ?1"),
        "course" => ("courses", "DELETE FROM courses WHERE id = ?1"),
        "session" => ("class_sessions", "DELETE FROM class_sessions WHERE id = ?1"),
        "event" => ("calendar_events", "DELETE FROM calendar_events WHERE id = ?1"),
        "schedule_exception" => (
            "schedule_exceptions",
            "DELETE FROM schedule_exceptions WHERE id = ?1",
        ),
        "semester_date" => ("semester_dates", "DELETE FROM semester_dates WHERE id = ?1"),
        _ => return Ok(()),
    };
    let local = local_updated_at(transaction, table, &deletion.entity_id)?;
    if local
        .as_ref()
        .is_some_and(|local| !incoming_is_newer(&deletion.deleted_at, local))
    {
        summary.skipped += 1;
        summary.conflicts.push(format!(
            "{} {} kept local version over deletion",
            deletion.entity_type, deletion.entity_id
        ));
        return Ok(());
    }
    // Parent deletion must not cascade over edits made later on this device.
    let descendants_sql = match deletion.entity_type.as_str() {
        "semester" => Some("SELECT EXISTS(
            SELECT 1 FROM courses WHERE semester_id = ?1 AND (julianday(updated_at) IS NULL OR julianday(updated_at) > julianday(?2))
            UNION ALL SELECT 1 FROM calendar_events WHERE semester_id = ?1 AND (julianday(updated_at) IS NULL OR julianday(updated_at) > julianday(?2))
            UNION ALL SELECT 1 FROM semester_dates WHERE semester_id = ?1 AND (julianday(updated_at) IS NULL OR julianday(updated_at) > julianday(?2))
            UNION ALL SELECT 1 FROM class_sessions s JOIN courses c ON c.id = s.course_id WHERE c.semester_id = ?1 AND (julianday(s.updated_at) IS NULL OR julianday(s.updated_at) > julianday(?2))
            UNION ALL SELECT 1 FROM schedule_exceptions e JOIN class_sessions s ON s.id = e.class_session_id JOIN courses c ON c.id = s.course_id WHERE c.semester_id = ?1 AND (julianday(e.updated_at) IS NULL OR julianday(e.updated_at) > julianday(?2)))"),
        "course" => Some("SELECT EXISTS(
            SELECT 1 FROM class_sessions WHERE course_id = ?1 AND (julianday(updated_at) IS NULL OR julianday(updated_at) > julianday(?2))
            UNION ALL SELECT 1 FROM schedule_exceptions e JOIN class_sessions s ON s.id = e.class_session_id WHERE s.course_id = ?1 AND (julianday(e.updated_at) IS NULL OR julianday(e.updated_at) > julianday(?2)))"),
        "session" => Some("SELECT EXISTS(SELECT 1 FROM schedule_exceptions WHERE class_session_id = ?1 AND (julianday(updated_at) IS NULL OR julianday(updated_at) > julianday(?2)))"),
        _ => None,
    };
    if let Some(sql) = descendants_sql {
        let newer: bool = transaction.query_row(sql, params![deletion.entity_id, deletion.deleted_at], |row| row.get(0))
            .map_err(|error| format!("Cannot verify deletion descendants: {error}"))?;
        if newer {
            summary.skipped += 1;
            summary.conflicts.push(format!("{} {} deletion blocked by newer dependent data", deletion.entity_type, deletion.entity_id));
            return Ok(());
        }
    }
    if deletion.entity_type == "semester" {
        transaction
            .execute(
                "DELETE FROM calendar_events WHERE semester_id = ?1",
                params![deletion.entity_id],
            )
            .map_err(|error| format!("Cannot delete synced semester events: {error}"))?;
    }
    transaction
        .execute(delete_sql, params![deletion.entity_id])
        .map_err(|error| format!("Cannot apply synced deletion: {error}"))?;
    record_deletion(
        transaction,
        &deletion.entity_type,
        &deletion.entity_id,
        &deletion.deleted_at,
    )?;
    summary.deleted += 1;
    Ok(())
}

struct SyncChangeRow {
    entity_type: String,
    entity_id: String,
    operation: String,
    changed_at: String,
}

/// Entity IDs a client uploaded in a delta. The authority echoes their current
/// canonical rows (or a deletion when absent) so a rejected upload can never
/// leave the client diverged.
#[derive(Default, Debug, Clone)]
pub struct SyncEchoIds {
    semesters: HashSet<String>,
    courses: HashSet<String>,
    events: HashSet<String>,
    deadlines: HashSet<String>,
    deadline_uids: HashSet<String>,
    exceptions: HashSet<String>,
    semester_dates: HashSet<String>,
    ai_results: HashSet<String>,
}

impl SyncEchoIds {
    pub fn from_bundle(bundle: &SyncBundle) -> Self {
        let mut ids = Self::default();
        for item in &bundle.semesters {
            ids.semesters.insert(item.id.clone());
        }
        for item in &bundle.courses {
            ids.courses.insert(item.id.clone());
        }
        for item in &bundle.events {
            ids.events.insert(item.id.clone());
        }
        for item in &bundle.canvas_deadlines {
            ids.deadlines.insert(item.id.clone());
            ids.deadline_uids.insert(item.canvas_uid.clone());
        }
        for item in &bundle.schedule_exceptions {
            ids.exceptions.insert(item.id.clone());
        }
        for item in &bundle.semester_dates {
            ids.semester_dates.insert(item.id.clone());
        }
        for item in &bundle.ai_results {
            ids.ai_results.insert(item.id.clone());
        }
        for deletion in &bundle.deletions {
            match deletion.entity_type.as_str() {
                "semester" => { ids.semesters.insert(deletion.entity_id.clone()); }
                "course" => { ids.courses.insert(deletion.entity_id.clone()); }
                "event" => { ids.events.insert(deletion.entity_id.clone()); }
                "deadline" => { ids.deadlines.insert(deletion.entity_id.clone()); }
                "schedule_exception" => { ids.exceptions.insert(deletion.entity_id.clone()); }
                "semester_date" => { ids.semester_dates.insert(deletion.entity_id.clone()); }
                "ai_result" => { ids.ai_results.insert(deletion.entity_id.clone()); }
                _ => {}
            }
        }
        ids
    }

    pub fn is_empty(&self) -> bool {
        self.semesters.is_empty()
            && self.courses.is_empty()
            && self.events.is_empty()
            && self.deadlines.is_empty()
            && self.exceptions.is_empty()
            && self.semester_dates.is_empty()
            && self.ai_results.is_empty()
    }
}

fn current_sync_revision(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(MAX(revision), 0) FROM sync_changes",
        [],
        |row| row.get(0),
    )
    .map_err(|error| format!("Cannot read sync revision: {error}"))
}

fn read_latest_sync_changes(
    conn: &Connection,
    since_revision: i64,
) -> Result<Vec<SyncChangeRow>, String> {
    let mut statement = conn
        .prepare(
            "SELECT c.entity_type, c.entity_id, c.operation, c.changed_at
             FROM sync_changes c
             WHERE c.revision > ?1
               AND c.revision = (
                   SELECT MAX(c2.revision) FROM sync_changes c2
                   WHERE c2.entity_type = c.entity_type AND c2.entity_id = c.entity_id
               )
             ORDER BY c.revision ASC",
        )
        .map_err(|error| format!("Cannot prepare sync changes: {error}"))?;
    statement
        .query_map(params![since_revision], |row| {
            Ok(SyncChangeRow {
                entity_type: row.get(0)?,
                entity_id: row.get(1)?,
                operation: row.get(2)?,
                changed_at: row.get(3)?,
            })
        })
        .map_err(|error| format!("Cannot read sync changes: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync changes: {error}"))
}

fn exists_in(
    transaction: &rusqlite::Transaction<'_>,
    table: &str,
    id: &str,
) -> Result<bool, String> {
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)");
    let exists: i64 = transaction
        .query_row(&sql, params![id], |row| row.get(0))
        .map_err(|error| format!("Cannot check {table}: {error}"))?;
    Ok(exists != 0)
}

/// Authoritative deletions are unconditional: the Windows authority has already
/// decided that the entity no longer exists. Descendant protection belongs only
/// to the accepting merge on the authority, not to client application.
fn apply_authoritative_deletion(
    transaction: &rusqlite::Transaction<'_>,
    deletion: &SyncDeletion,
    summary: &mut SyncMergeSummary,
) -> Result<(), String> {
    match deletion.entity_type.as_str() {
        "semester" => {
            transaction
                .execute(
                    "DELETE FROM calendar_events WHERE semester_id = ?1",
                    params![deletion.entity_id],
                )
                .map_err(|error| format!("Cannot delete authoritative semester events: {error}"))?;
            transaction
                .execute("DELETE FROM semesters WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative semester: {error}"))?;
        }
        "course" => {
            transaction
                .execute("DELETE FROM courses WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative course: {error}"))?;
        }
        "session" => {
            transaction
                .execute("DELETE FROM class_sessions WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative session: {error}"))?;
        }
        "event" => {
            transaction
                .execute("DELETE FROM calendar_events WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative event: {error}"))?;
        }
        "schedule_exception" => {
            transaction
                .execute("DELETE FROM schedule_exceptions WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative exception: {error}"))?;
        }
        "semester_date" => {
            transaction
                .execute("DELETE FROM semester_dates WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative academic date: {error}"))?;
        }
        "deadline" => {
            transaction
                .execute("DELETE FROM canvas_deadlines WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative deadline: {error}"))?;
        }
        "ai_result" => {
            transaction
                .execute("DELETE FROM synced_ai_results WHERE id = ?1", params![deletion.entity_id])
                .map_err(|error| format!("Cannot delete authoritative AI result: {error}"))?;
        }
        _ => return Ok(()),
    }
    record_deletion(
        transaction,
        &deletion.entity_type,
        &deletion.entity_id,
        &deletion.deleted_at,
    )?;
    summary.deleted += 1;
    Ok(())
}

fn validate_teaching_weeks(value: Option<&str>) -> Result<String, String> {
    let raw = value.unwrap_or("all").trim().to_ascii_lowercase();
    if raw.is_empty() || raw == "all" {
        return Ok("all".to_string());
    }
    if raw == "odd" || raw == "even" {
        return Ok(raw);
    }

    let mut weeks = BTreeSet::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("Teaching weeks contain an empty range".to_string());
        }
        if let Some((start, end)) = part.split_once('-') {
            let start: u8 = start
                .trim()
                .parse()
                .map_err(|_| "Teaching weeks must be numbers between 1 and 60".to_string())?;
            let end: u8 = end
                .trim()
                .parse()
                .map_err(|_| "Teaching weeks must be numbers between 1 and 60".to_string())?;
            if start == 0 || end == 0 || start > end || end > 60 {
                return Err("Teaching weeks must be between 1 and 60".to_string());
            }
            weeks.extend(start..=end);
        } else {
            let week: u8 = part
                .parse()
                .map_err(|_| "Teaching weeks must be numbers between 1 and 60".to_string())?;
            if week == 0 || week > 60 {
                return Err("Teaching weeks must be between 1 and 60".to_string());
            }
            weeks.insert(week);
        }
    }
    if weeks.is_empty() {
        return Err("At least one teaching week is required".to_string());
    }

    let mut ranges: Vec<String> = Vec::new();
    let mut iter = weeks.into_iter();
    let Some(mut first) = iter.next() else {
        return Err("At least one teaching week is required".to_string());
    };
    let mut last = first;
    for week in iter {
        if week == last + 1 {
            last = week;
        } else {
            ranges.push(if first == last {
                first.to_string()
            } else {
                format!("{first}-{last}")
            });
            first = week;
            last = week;
        }
    }
    ranges.push(if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    });
    Ok(ranges.join(","))
}

fn validate_course_write(mut input: CourseWriteInput) -> Result<CourseWriteInput, String> {
    let normalize = |value: Option<String>| -> Option<String> {
        value.and_then(|value| {
            let value = value.trim().to_string();
            if value.is_empty() {
                None
            } else {
                Some(value)
            }
        })
    };

    input.name = input.name.trim().to_string();
    if input.name.is_empty() {
        return Err("Course name is required".to_string());
    }
    if input.name.chars().count() > 200 {
        return Err("Course name must be 200 characters or fewer".to_string());
    }
    input.code = normalize(input.code);
    if input.code.as_ref().is_some_and(|code| code.chars().count() > 30) {
        return Err("Course code must be 30 characters or fewer".to_string());
    }
    input.section = normalize(input.section);
    input.component = normalize(input.component);
    input.grading_basis = normalize(input.grading_basis);
    input.instructor = normalize(input.instructor);
    input.notes = normalize(input.notes);
    input.color = normalize(input.color);
    if let Some(color) = &input.color {
        let valid = (color.len() == 4 || color.len() == 7)
            && color.starts_with('#')
            && color[1..].chars().all(|character| character.is_ascii_hexdigit());
        if !valid {
            return Err("Course color must be a hex color such as #4F46E5".to_string());
        }
    }
    if let Some(credits) = input.credits {
        if !credits.is_finite() || !(0.0..=30.0).contains(&credits) {
            return Err("Credits must be between 0 and 30".to_string());
        }
    }
    if input.sessions.len() > 30 {
        return Err("A course cannot have more than 30 class sessions".to_string());
    }

    for session in &mut input.sessions {
        if !(1..=7).contains(&session.weekday) {
            return Err("Class weekday must be between 1 (Monday) and 7 (Sunday)".to_string());
        }
        let start = NaiveTime::parse_from_str(session.start_time.trim(), "%H:%M")
            .map_err(|_| "Class start time must use HH:MM".to_string())?;
        let end = NaiveTime::parse_from_str(session.end_time.trim(), "%H:%M")
            .map_err(|_| "Class end time must use HH:MM".to_string())?;
        if end <= start {
            return Err("Class end time must be later than its start time".to_string());
        }
        session.start_time = start.format("%H:%M").to_string();
        session.end_time = end.format("%H:%M").to_string();
        session.classroom = normalize(session.classroom.take());
        session.first_date = normalize(session.first_date.take());
        session.last_date = normalize(session.last_date.take());
        let first = session
            .first_date
            .as_deref()
            .map(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d"))
            .transpose()
            .map_err(|_| "Class first date must use YYYY-MM-DD".to_string())?;
        let last = session
            .last_date
            .as_deref()
            .map(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d"))
            .transpose()
            .map_err(|_| "Class last date must use YYYY-MM-DD".to_string())?;
        if let (Some(first), Some(last)) = (first, last) {
            if last < first {
                return Err("Class last date cannot be earlier than its first date".to_string());
            }
        }
        let raw_weeks = session.teaching_weeks.take();
        session.teaching_weeks = Some(validate_teaching_weeks(raw_weeks.as_deref())?);
    }

    Ok(input)
}

fn validate_semester_fields(
    name: &str,
    academic_year: &str,
    start_date: &str,
    end_date: &str,
) -> Result<(String, String, String, String), String> {
    let name = name.trim().to_string();
    let academic_year = academic_year.trim().to_string();
    let start_date = start_date.trim().to_string();
    let end_date = end_date.trim().to_string();

    if name.is_empty() {
        return Err("Semester name is required".to_string());
    }
    if name.chars().count() > 120 {
        return Err("Semester name must be 120 characters or fewer".to_string());
    }
    if academic_year.is_empty() {
        return Err("Academic year is required".to_string());
    }
    if academic_year.chars().count() > 20 {
        return Err("Academic year must be 20 characters or fewer".to_string());
    }

    let start = NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .map_err(|_| "Start date must use YYYY-MM-DD".to_string())?;
    let end = NaiveDate::parse_from_str(&end_date, "%Y-%m-%d")
        .map_err(|_| "End date must use YYYY-MM-DD".to_string())?;
    if end < start {
        return Err("End date cannot be earlier than start date".to_string());
    }

    Ok((name, academic_year, start_date, end_date))
}

fn validate_sync_ai_result(item: &SyncAiResult) -> Result<(), String> {
    if item.id.is_empty() || item.id.len() > 128 || !["activity", "classification"].contains(&item.kind.as_str()) ||
       !["high", "medium", "low"].contains(&item.importance.as_str()) ||
       !["pending", "accepted", "rejected", "classified"].contains(&item.status.as_str()) ||
       item.title_zh.trim().is_empty() || item.title_en.trim().is_empty() ||
       [&item.title_zh,&item.title_en,&item.description_zh,&item.description_en,&item.location_zh,&item.location_en].iter().any(|s| s.len() > 4000) ||
       DateTime::parse_from_rfc3339(&item.updated_at).is_err() { return Err("Invalid structured AI result".into()); }
    if item.kind == "activity" {
        let start = item.start_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).ok_or("Invalid AI result start")?;
        let end = item.end_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).ok_or("Invalid AI result end")?;
        if end <= start || item.status == "classified" { return Err("Invalid AI result range or status".into()); }
    } else if item.start_at.is_some() || item.end_at.is_some() || item.status != "classified" { return Err("Invalid AI classification".into()); }
    Ok(())
}

fn read_local_ai_results(conn: &Connection) -> Result<Vec<SyncAiResult>, String> {
    let mut items = Vec::new();
    let mut stmt = conn.prepare("SELECT id,bilingual_json,status,start_at,end_at,COALESCE(reviewed_at,created_at) FROM ai_activity_suggestions WHERE bilingual_json IS NOT NULL").map_err(|_| "Cannot prepare AI sync")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?))).map_err(|_| "Cannot read AI sync")?;
    for row in rows {
        let (id,raw,status,start,end,updated) = row.map_err(|_| "Cannot decode AI sync")?;
        let json: serde_json::Value = serde_json::from_str(&raw).map_err(|_| "Invalid structured AI result")?;
        let field = |name: &str, lang: &str| json.get(name).and_then(|v| v.get(lang)).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let item = SyncAiResult { id, kind:"activity".into(), title_zh:field("title","zh"), title_en:field("title","en"), description_zh:field("description","zh"), description_en:field("description","en"), location_zh:field("location","zh"), location_en:field("location","en"), importance:json.get("importance").and_then(|x| x.as_str()).unwrap_or("medium").into(), status, start_at:Some(start),end_at:Some(end), updated_at:updated };
        validate_sync_ai_result(&item)?; items.push(item);
    }
    let mut stmt = conn.prepare("SELECT id,importance,reason_zh,reason_en,created_at FROM ai_classifications").map_err(|_| "Cannot prepare classification sync")?;
    let rows = stmt.query_map([], |r| Ok(SyncAiResult { id:r.get(0)?,kind:"classification".into(), importance:r.get(1)?,title_zh:r.get(2)?,title_en:r.get(3)?,updated_at:r.get(4)?, description_zh:String::new(),description_en:String::new(),location_zh:String::new(),location_en:String::new(),status:"classified".into(), start_at:None,end_at:None })).map_err(|_| "Cannot read classification sync")?;
    for item in rows { let item = item.map_err(|_| "Cannot decode classification sync")?; validate_sync_ai_result(&item)?; items.push(item); }
    Ok(items)
}

fn read_semesters(conn: &Connection) -> Result<Vec<Semester>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name, academic_year, start_date, end_date, is_archived, created_at, updated_at
             FROM semesters
             ORDER BY start_date DESC, created_at DESC",
        )
        .map_err(|error| format!("Cannot prepare semester list: {error}"))?;

    statement
        .query_map([], |row| {
            Ok(Semester {
                id: row.get(0)?,
                name: row.get(1)?,
                academic_year: row.get(2)?,
                start_date: row.get(3)?,
                end_date: row.get(4)?,
                is_archived: row.get::<_, i64>(5)? != 0,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })
        .map_err(|error| format!("Cannot read semesters: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode semesters: {error}"))
}

fn insert_course_sessions(
    transaction: &rusqlite::Transaction<'_>,
    course_id: &str,
    sessions: &[CourseSessionInput],
    now: &str,
) -> Result<Vec<ClassSession>, String> {
    let mut created = Vec::with_capacity(sessions.len());
    for session in sessions {
        let id = Uuid::new_v4().to_string();
        transaction
            .execute(
                "INSERT INTO class_sessions
                    (id, course_id, weekday, start_time, end_time, classroom,
                     first_date, last_date, recurrence_rule, teaching_weeks, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9, ?10, ?11)",
                params![
                    &id,
                    course_id,
                    session.weekday,
                    &session.start_time,
                    &session.end_time,
                    session.classroom.as_deref(),
                    session.first_date.as_deref(),
                    session.last_date.as_deref(),
                    session.teaching_weeks.as_deref().unwrap_or("all"),
                    now,
                    now
                ],
            )
            .map_err(|error| format!("Cannot create class session: {error}"))?;
        created.push(ClassSession {
            id,
            course_id: course_id.to_string(),
            weekday: session.weekday,
            start_time: session.start_time.clone(),
            end_time: session.end_time.clone(),
            classroom: session.classroom.clone(),
            first_date: session.first_date.clone(),
            last_date: session.last_date.clone(),
            teaching_weeks: session
                .teaching_weeks
                .clone()
                .unwrap_or_else(|| "all".to_string()),
        });
    }
    Ok(created)
}

fn read_courses(conn: &Connection, semester_id: &str) -> Result<Vec<Course>, String> {
    let mut course_statement = conn
        .prepare(
            "SELECT id, semester_id, code, name, section, component, credits, grading_basis,
                    instructor, color, notes
             FROM courses
             WHERE semester_id = ?1
             ORDER BY code ASC, name ASC",
        )
        .map_err(|error| format!("Cannot prepare course list: {error}"))?;

    let mut courses = course_statement
        .query_map([semester_id], |row| {
            Ok(Course {
                id: row.get(0)?,
                semester_id: row.get(1)?,
                code: row.get(2)?,
                name: row.get(3)?,
                section: row.get(4)?,
                component: row.get(5)?,
                credits: row.get(6)?,
                grading_basis: row.get(7)?,
                instructor: row.get(8)?,
                color: row.get(9)?,
                notes: row.get(10)?,
                sessions: Vec::new(),
            })
        })
        .map_err(|error| format!("Cannot read courses: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode courses: {error}"))?;

    let mut session_statement = conn
        .prepare(
            "SELECT id, course_id, weekday, start_time, end_time, classroom, first_date, last_date,
                    teaching_weeks
             FROM class_sessions
             WHERE course_id = ?1
             ORDER BY weekday ASC, start_time ASC",
        )
        .map_err(|error| format!("Cannot prepare class session list: {error}"))?;

    for course in &mut courses {
        course.sessions = session_statement
            .query_map([&course.id], |row| {
                Ok(ClassSession {
                    id: row.get(0)?,
                    course_id: row.get(1)?,
                    weekday: row.get(2)?,
                    start_time: row.get(3)?,
                    end_time: row.get(4)?,
                    classroom: row.get(5)?,
                    first_date: row.get(6)?,
                    last_date: row.get(7)?,
                    teaching_weeks: row.get(8)?,
                })
            })
            .map_err(|error| format!("Cannot read class sessions: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode class sessions: {error}"))?;
    }

    Ok(courses)
}

fn read_sync_courses(conn: &Connection) -> Result<Vec<SyncCourse>, String> {
    let mut courses = {
        let mut statement = conn
            .prepare(
                "SELECT id, semester_id, code, name, section, component, credits, grading_basis,
                        instructor, color, notes, created_at, updated_at
                 FROM courses
                 ORDER BY semester_id ASC, code ASC, name ASC",
            )
            .map_err(|error| format!("Cannot prepare sync courses: {error}"))?;
        statement
            .query_map([], |row| {
                Ok(SyncCourse {
                    id: row.get(0)?,
                    semester_id: row.get(1)?,
                    code: row.get(2)?,
                    name: row.get(3)?,
                    section: row.get(4)?,
                    component: row.get(5)?,
                    credits: row.get(6)?,
                    grading_basis: row.get(7)?,
                    instructor: row.get(8)?,
                    color: row.get(9)?,
                    notes: row.get(10)?,
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                    sessions: Vec::new(),
                })
            })
            .map_err(|error| format!("Cannot read sync courses: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode sync courses: {error}"))?
    };
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for (index, course) in courses.iter().enumerate() {
        by_id.insert(course.id.clone(), index);
    }
    let mut statement = conn
        .prepare(
            "SELECT id, course_id, weekday, start_time, end_time, classroom, first_date, last_date,
                    recurrence_rule, teaching_weeks, created_at, updated_at
             FROM class_sessions
             ORDER BY course_id ASC, weekday ASC, start_time ASC",
        )
        .map_err(|error| format!("Cannot prepare sync sessions: {error}"))?;
    let sessions = statement
        .query_map([], |row| {
            Ok(SyncSession {
                id: row.get(0)?,
                course_id: row.get(1)?,
                weekday: row.get(2)?,
                start_time: row.get(3)?,
                end_time: row.get(4)?,
                classroom: row.get(5)?,
                first_date: row.get(6)?,
                last_date: row.get(7)?,
                recurrence_rule: row.get(8)?,
                teaching_weeks: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })
        .map_err(|error| format!("Cannot read sync sessions: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync sessions: {error}"))?;
    for session in sessions {
        if let Some(index) = by_id.get(&session.course_id) {
            courses[*index].sessions.push(session);
        }
    }
    Ok(courses)
}

fn read_sync_events(conn: &Connection) -> Result<Vec<SyncEvent>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, semester_id, title, description, location, start_at, end_at, all_day,
                    event_type, completed, source, created_at, updated_at
             FROM calendar_events
             ORDER BY start_at ASC",
        )
        .map_err(|error| format!("Cannot prepare sync events: {error}"))?;
    statement
        .query_map([], |row| {
            Ok(SyncEvent {
                id: row.get(0)?,
                semester_id: row.get(1)?,
                title: row.get(2)?,
                description: row.get(3)?,
                location: row.get(4)?,
                start_at: row.get(5)?,
                end_at: row.get(6)?,
                all_day: row.get::<_, i64>(7)? != 0,
                event_type: row.get(8)?,
                completed: row.get::<_, i64>(9)? != 0,
                source: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
            })
        })
        .map_err(|error| format!("Cannot read sync events: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync events: {error}"))
}

fn read_sync_deadlines(conn: &Connection) -> Result<Vec<SyncDeadline>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, canvas_uid, title, course_name, due_at, description, submission_status,
                    last_synced_at, created_at, updated_at, all_day, is_cancelled, timezone,
                    due_override_at, planned_at
             FROM canvas_deadlines
             ORDER BY due_at ASC",
        )
        .map_err(|error| format!("Cannot prepare sync deadlines: {error}"))?;
    statement
        .query_map([], |row| {
            Ok(SyncDeadline {
                id: row.get(0)?,
                canvas_uid: row.get(1)?,
                title: row.get(2)?,
                course_name: row.get(3)?,
                due_at: row.get(4)?,
                description: row.get(5)?,
                submission_status: row.get(6)?,
                last_synced_at: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
                all_day: row.get::<_, i64>(10)? != 0,
                cancelled: row.get::<_, i64>(11)? != 0,
                timezone: row.get(12)?,
                due_override_at: row.get(13)?,
                planned_at: row.get(14)?,
            })
        })
        .map_err(|error| format!("Cannot read sync deadlines: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync deadlines: {error}"))
}

fn read_sync_schedule_exceptions(conn: &Connection) -> Result<Vec<ScheduleException>, String> {
    let mut statement = conn
        .prepare(
            "SELECT e.id, e.class_session_id, s.course_id, e.original_date, e.exception_type,
                    e.new_date, e.new_start_time, e.new_end_time, e.new_classroom, e.note,
                    e.created_at, e.updated_at
             FROM schedule_exceptions e
             JOIN class_sessions s ON s.id = e.class_session_id
             ORDER BY e.original_date ASC",
        )
        .map_err(|error| format!("Cannot prepare sync exceptions: {error}"))?;
    statement
        .query_map([], |row| {
            Ok(ScheduleException {
                id: row.get(0)?,
                class_session_id: row.get(1)?,
                course_id: row.get(2)?,
                original_date: row.get(3)?,
                exception_type: row.get(4)?,
                new_date: row.get(5)?,
                new_start_time: row.get(6)?,
                new_end_time: row.get(7)?,
                new_classroom: row.get(8)?,
                note: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })
        .map_err(|error| format!("Cannot read sync exceptions: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync exceptions: {error}"))
}

fn read_sync_semester_dates(conn: &Connection) -> Result<Vec<SemesterDate>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week
             FROM semester_dates
             ORDER BY start_date ASC",
        )
        .map_err(|error| format!("Cannot prepare sync academic dates: {error}"))?;
    statement
        .query_map([], |row| {
            Ok(SemesterDate {
                id: row.get(0)?,
                semester_id: row.get(1)?,
                kind: row.get(2)?,
                start_date: row.get(3)?,
                end_date: row.get(4)?,
                title: row.get(5)?,
                notes: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
                teaching_week: row.get(9)?,
            })
        })
        .map_err(|error| format!("Cannot read sync academic dates: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync academic dates: {error}"))
}

fn read_sync_deletions(conn: &Connection) -> Result<Vec<SyncDeletion>, String> {
    let mut statement = conn
        .prepare(
            "SELECT entity_type, entity_id, deleted_at
             FROM sync_deletions
             ORDER BY deleted_at ASC",
        )
        .map_err(|error| format!("Cannot prepare sync deletions: {error}"))?;
    statement
        .query_map([], |row| {
            Ok(SyncDeletion {
                entity_type: row.get(0)?,
                entity_id: row.get(1)?,
                deleted_at: row.get(2)?,
            })
        })
        .map_err(|error| format!("Cannot read sync deletions: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync deletions: {error}"))
}

fn read_events(conn: &Connection, semester_id: Option<&str>) -> Result<Vec<CalendarEvent>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, title, start_at, end_at, all_day, event_type, completed, location, description
             FROM calendar_events
             WHERE (?1 IS NULL OR semester_id = ?1)
             ORDER BY start_at ASC",
        )
        .map_err(|error| format!("Cannot prepare event list: {error}"))?;

    statement
        .query_map(params![semester_id], |row| {
            Ok(CalendarEvent {
                id: row.get(0)?,
                title: row.get(1)?,
                start_at: row.get(2)?,
                end_at: row.get(3)?,
                all_day: row.get::<_, i64>(4)? != 0,
                event_type: row.get(5)?,
                completed: row.get::<_, i64>(6)? != 0,
                location: row.get(7)?,
                description: row.get(8)?,
            })
        })
        .map_err(|error| format!("Cannot read events: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode events: {error}"))
}

struct EventValues {
    title: String,
    event_type: String,
    start_at: String,
    end_at: String,
    all_day: bool,
    location: Option<String>,
    description: Option<String>,
}

fn validate_event_values(
    title: &str,
    event_type: &str,
    start_at: &str,
    end_at: &str,
    all_day: bool,
    location: Option<&str>,
    description: Option<&str>,
) -> Result<EventValues, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Event title is required".to_string());
    }
    if title.chars().count() > 200 {
        return Err("Event title must be 200 characters or fewer".to_string());
    }
    let event_type = match event_type {
        "course" | "personal" | "deadline" | "exam" => event_type.to_string(),
        _ => return Err("Unsupported event type".to_string()),
    };
    let start = DateTime::parse_from_rfc3339(start_at.trim())
        .map_err(|_| "Start time must be an RFC 3339 date-time".to_string())?;
    let end = DateTime::parse_from_rfc3339(end_at.trim())
        .map_err(|_| "End time must be an RFC 3339 date-time".to_string())?;
    if end <= start {
        return Err("End time must be later than start time".to_string());
    }
    let location = location
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if location.as_ref().is_some_and(|value| value.chars().count() > 200) {
        return Err("Event location must be 200 characters or fewer".to_string());
    }
    let description = description
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if description.as_ref().is_some_and(|value| value.chars().count() > 2000) {
        return Err("Event description must be 2000 characters or fewer".to_string());
    }
    Ok(EventValues {
        title,
        event_type,
        start_at: start.to_rfc3339(),
        end_at: end.to_rfc3339(),
        all_day,
        location,
        description,
    })
}

fn join_unique<'a>(values: impl IntoIterator<Item = &'a str>) -> Option<String> {    let mut seen = HashSet::new();
    let mut output = Vec::new();
    for value in values {
        let value = value.trim();
        if !value.is_empty() && seen.insert(value.to_string()) {
            output.push(value.to_string());
        }
    }
    if output.is_empty() {
        None
    } else {
        Some(output.join(" · "))
    }
}

fn weekday_number(day: &str) -> Option<i64> {
    match day {
        "Mo" => Some(1),
        "Tu" => Some(2),
        "We" => Some(3),
        "Th" => Some(4),
        "Fr" => Some(5),
        "Sa" => Some(6),
        "Su" => Some(7),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_database() -> Database {
        let mut conn = Connection::open_in_memory().expect("open in-memory database");
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .expect("configure in-memory database");
        migrate(&mut conn).expect("run migrations");
        Database {
            conn: Mutex::new(conn),
        }
    }

    #[test]
    fn pdf_review_is_durable_and_exactly_once() {
        use crate::services::ai_types::{BilingualText, PdfAcademicDate, PdfDraft};
        let db = test_database();
        let semester = db.create_semester(CreateSemesterInput { name: "Fall".into(), academic_year: "2026".into(), start_date: "2026-09-01".into(), end_date: "2026-12-31".into() }).unwrap();
        let draft = PdfDraft { id: "draft-one".into(), source_name: "calendar.pdf".into(), data: PdfAcademicDate {
            kind: "holiday".into(), start_date: "2026-10-01".into(), end_date: "2026-10-02".into(), page: 2, week_number: None,
            title: BilingualText { zh: "假期".into(), en: "Holiday".into() },
            description: BilingualText { zh: "休息".into(), en: "Break".into() },
        }};
        db.save_pdf_drafts(&[draft.clone()]).unwrap();
        db.save_pdf_drafts(&[draft.clone()]).unwrap();
        assert_eq!(db.list_pdf_drafts().unwrap().len(), 1);
        assert!(db.review_pdf_draft(&draft, Some("missing-semester"), "en").is_err());
        assert_eq!(db.list_pdf_drafts().unwrap().len(), 1);
        db.review_pdf_draft(&draft, Some(&semester.id), "en").unwrap();
        assert!(db.review_pdf_draft(&draft, Some(&semester.id), "en").is_err());
        db.save_pdf_drafts(&[draft.clone()]).unwrap();
        assert!(db.list_pdf_drafts().unwrap().is_empty());
        assert_eq!(db.list_semester_dates(&semester.id).unwrap().len(), 1);
        let exported = db.export_sync_bundle().unwrap();
        assert_eq!(exported.semester_dates.len(), 1);
        assert_eq!(exported.semester_dates[0].title, "Holiday");
        let notes = exported.semester_dates[0].notes.as_deref().unwrap();
        assert!(notes.contains("假期") && notes.contains("Holiday"));
        let mut rejected = draft.clone(); rejected.id = "draft-two".into();
        db.save_pdf_drafts(&[rejected.clone()]).unwrap();
        db.review_pdf_draft(&rejected, None, "en").unwrap();
        assert!(db.list_pdf_drafts().unwrap().is_empty());
        assert_eq!(db.list_semester_dates(&semester.id).unwrap().len(), 1);
    }

    #[test]
    fn pdf_boundary_confirmation_checks_version_and_updates_atomically() {
        use crate::services::ai_types::{BilingualText, PdfAcademicDate, PdfDraft};
        let db = test_database();
        let semester = db.create_semester(CreateSemesterInput { name: "Fall".into(), academic_year: "2026".into(), start_date: "2026-09-01".into(), end_date: "2026-12-31".into() }).unwrap();
        let mut draft = PdfDraft { id: "start".into(), source_name: "calendar.pdf".into(), data: PdfAcademicDate {
            kind: "semester_start".into(), start_date: "2026-09-08".into(), end_date: "2026-09-08".into(), page: 1, week_number: None,
            title: BilingualText { zh: "开学".into(), en: "Start".into() }, description: BilingualText { zh: "开学".into(), en: "Start".into() },
        }};
        db.save_pdf_drafts(&[draft.clone()]).unwrap();
        assert!(db.review_pdf_draft(&draft, Some(&semester.id), "en").is_err());
        assert!(db.apply_pdf_semester_boundary(&draft, &semester.id, "stale").is_err());
        assert_eq!(db.list_pdf_drafts().unwrap().len(), 1);
        db.apply_pdf_semester_boundary(&draft, &semester.id, &semester.updated_at).unwrap();
        assert!(db.apply_pdf_semester_boundary(&draft, &semester.id, &semester.updated_at).is_err());
        let current = db.export_sync_bundle().unwrap().semesters.into_iter().find(|s| s.id == semester.id).unwrap();
        assert_eq!(current.start_date, "2026-09-08");
        assert_eq!(current.end_date, "2026-12-31");
        draft.id = "end".into(); draft.data.kind = "semester_end".into();
        draft.data.start_date = "2026-09-01".into(); draft.data.end_date = "2026-09-01".into();
        db.save_pdf_drafts(&[draft.clone()]).unwrap();
        assert!(db.apply_pdf_semester_boundary(&draft, &semester.id, &current.updated_at).is_err());
        assert_eq!(db.list_pdf_drafts().unwrap().len(), 1);
        draft.data.start_date = "2026-12-20".into(); draft.data.end_date = "2026-12-20".into();
        db.apply_pdf_semester_boundary(&draft, &semester.id, &current.updated_at).unwrap();
        let updated = db.export_sync_bundle().unwrap().semesters.into_iter().find(|s| s.id == semester.id).unwrap();
        assert_eq!(updated.end_date, "2026-12-20");
        assert!(db.list_pdf_drafts().unwrap().is_empty());
    }

    #[test]
    fn teaching_week_review_sync_conflicts_and_legacy_preservation() {
        use crate::services::ai_types::{BilingualText, PdfAcademicDate, PdfDraft};
        let a = test_database(); let b = test_database();
        let semester = a.create_semester(CreateSemesterInput { name: "Fall".into(), academic_year: "2026".into(), start_date: "2026-09-01".into(), end_date: "2026-12-31".into() }).unwrap();
        let mut draft = PdfDraft { id: "week".into(), source_name: "calendar.pdf".into(), data: PdfAcademicDate {
            kind: "teaching_week".into(), start_date: "2026-09-08".into(), end_date: "2026-09-14".into(), page: 1, week_number: Some(5),
            title: BilingualText { zh: "第五周".into(), en: "Week five".into() }, description: BilingualText { zh: "上课".into(), en: "Teaching".into() },
        }};
        a.save_pdf_drafts(&[draft.clone()]).unwrap();
        assert!(a.apply_pdf_teaching_week(&draft, &semester.id, "stale", "en").is_err());
        a.apply_pdf_teaching_week(&draft, &semester.id, &semester.updated_at, "en").unwrap();
        assert!(a.apply_pdf_teaching_week(&draft, &semester.id, &semester.updated_at, "en").is_err());
        let mut other = draft.clone(); other.id = "overlap".into(); other.data.week_number = Some(6);
        a.save_pdf_drafts(&[other.clone()]).unwrap();
        assert!(a.apply_pdf_teaching_week(&other, &semester.id, &semester.updated_at, "en").is_err());
        other.data.start_date = "2026-09-15".into(); other.data.end_date = "2026-09-21".into();
        a.apply_pdf_teaching_week(&other, &semester.id, &semester.updated_at, "en").unwrap();
        assert!(a.update_semester(UpdateSemesterInput { id: semester.id.clone(), name: "Fall".into(), academic_year: "2026".into(), start_date: "2026-09-10".into(), end_date: "2026-12-31".into() }).is_err());
        let snapshot = a.export_sync_bundle().unwrap();
        assert_eq!(snapshot.semester_dates.len(), 2);
        assert!(b.merge_sync_bundle(snapshot.clone()).unwrap().conflicts.is_empty());
        assert_eq!(b.list_semester_dates(&semester.id).unwrap().iter().filter(|d| d.teaching_week.is_some()).count(), 2);
        let mut legacy = snapshot.clone(); legacy.schema_version = 10; legacy.semester_dates.truncate(1);
        legacy.semester_dates[0].teaching_week = None; legacy.semester_dates[0].updated_at = "2099-01-01T00:00:00Z".into();
        assert!(!b.merge_sync_bundle(legacy).unwrap().conflicts.is_empty());
        assert_eq!(b.list_semester_dates(&semester.id).unwrap().iter().filter(|d| d.teaching_week.is_some()).count(), 2);
        let mut conflicting = snapshot; conflicting.semester_dates.truncate(1);
        conflicting.semester_dates[0].id = "remote-overlap".into(); conflicting.semester_dates[0].teaching_week = Some(9);
        assert!(!b.merge_sync_bundle(conflicting).unwrap().conflicts.is_empty());
        assert_eq!(b.list_semester_dates(&semester.id).unwrap().len(), 2);
        let mut boundary = a.export_sync_bundle().unwrap();
        boundary.semesters[0].start_date = "2026-09-10".into(); boundary.semesters[0].updated_at = "2099-01-01T00:00:00Z".into();
        assert!(!b.merge_sync_bundle(boundary).unwrap().conflicts.is_empty());
        assert_eq!(b.export_sync_bundle().unwrap().semesters[0].start_date, "2026-09-01");
        draft.data.week_number = None; assert!(a.apply_pdf_teaching_week(&draft, &semester.id, &semester.updated_at, "en").is_err());
    }

    #[test]
    fn migrating_v9_preserves_existing_ai_and_semester_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL);").unwrap();
        for (index, sql) in MIGRATIONS.iter().take(9).enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, '2026-01-01')", params![(index + 1) as i64]).unwrap();
        }
        conn.execute("INSERT INTO semesters VALUES ('s','Fall','2026','2026-09-01','2026-12-01',0,'t','t')", []).unwrap();
        conn.execute("INSERT INTO ai_activity_suggestions (id, source_kind, title, start_at, end_at, confidence, status, created_at) VALUES ('a','text','Keep','2026-10-01','2026-10-02',1,'pending','t')", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(conn.query_row("SELECT name FROM semesters WHERE id='s'", [], |r| r.get::<_, String>(0)).unwrap(), "Fall");
        assert_eq!(conn.query_row("SELECT title FROM ai_activity_suggestions WHERE id='a'", [], |r| r.get::<_, String>(0)).unwrap(), "Keep");
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM ai_pdf_drafts", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn migrations_are_idempotent_and_create_schema() {
        let mut conn = Connection::open_in_memory().expect("open in-memory database");
        migrate(&mut conn).expect("first migration");
        migrate(&mut conn).expect("second migration");

        let version = current_schema_version(&conn).expect("read schema version");
        assert_eq!(version, MIGRATIONS.len() as i64);

        for table in [
            "semesters",
            "courses",
            "class_sessions",
            "calendar_events",
            "canvas_deadlines",
            "app_settings",
            "schedule_exceptions",
            "semester_dates",
            "sync_deletions",
            "sync_changes",
            "lan_peers",
            "ai_activity_suggestions",
            "ai_runs",
        ] {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )
                .expect("read sqlite_master");
            assert_eq!(exists, 1, "expected table {table}");
        }
    }

    #[test]
    fn semester_round_trip_and_dashboard_counts() {
        let database = test_database();
        let created = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026–27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");

        let semesters = database.list_semesters().expect("list semesters");
        assert_eq!(semesters.len(), 1);
        assert_eq!(semesters[0].id, created.id);
        assert_eq!(semesters[0].name, "Fall 2026");
        assert!(!semesters[0].is_archived);

        let dashboard = database.dashboard().expect("read dashboard");
        assert_eq!(dashboard.schema_version, MIGRATIONS.len() as i64);
        assert_eq!(dashboard.counts.semesters, 1);
        assert_eq!(dashboard.counts.courses, 0);
        assert_eq!(dashboard.semesters.len(), 1);
        assert_eq!(dashboard.active_semester_id, Some(created.id));
    }

    #[test]
    fn semester_update_archive_switch_and_delete() {
        let database = test_database();
        let first = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create first semester");
        let second = database
            .create_semester(CreateSemesterInput {
                name: "Spring 2027".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2027-01-15".to_string(),
                end_date: "2027-05-20".to_string(),
            })
            .expect("create second semester");

        database
            .set_active_semester(Some(first.id.clone()))
            .expect("set active semester");
        assert_eq!(
            database.dashboard().expect("dashboard").active_semester_id,
            Some(first.id.clone())
        );

        let updated = database
            .update_semester(UpdateSemesterInput {
                id: first.id.clone(),
                name: "Fall 2026 (updated)".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-02".to_string(),
                end_date: "2026-12-19".to_string(),
            })
            .expect("update semester");
        assert_eq!(updated.name, "Fall 2026 (updated)");
        assert_eq!(updated.start_date, "2026-09-02");

        database
            .set_semester_archived(&first.id, true)
            .expect("archive semester");
        assert!(database
            .list_semesters()
            .expect("list")
            .iter()
            .find(|semester| semester.id == first.id)
            .expect("archived semester")
            .is_archived);
        assert!(database
            .set_active_semester(Some(first.id.clone()))
            .is_err());
        assert_eq!(database.dashboard().expect("dashboard").active_semester_id, None);

        database
            .set_semester_archived(&first.id, false)
            .expect("unarchive semester");
        database
            .set_active_semester(Some(second.id.clone()))
            .expect("switch active semester");
        database
            .create_event(CreateEventInput {
                semester_id: Some(second.id.clone()),
                title: "Semester event".to_string(),
                description: None,
                location: None,
                start_at: "2027-02-01T09:00:00+08:00".to_string(),
                end_at: "2027-02-01T10:00:00+08:00".to_string(),
                all_day: false,
                event_type: "personal".to_string(),
            })
            .expect("create semester event");
        database
            .delete_semester(&second.id)
            .expect("delete second semester");
        assert!(database.list_events(None).expect("list events").is_empty());
        assert_eq!(database.list_semesters().expect("list").len(), 1);
        assert_eq!(database.dashboard().expect("dashboard").active_semester_id, None);
    }

    #[test]
    fn manual_course_and_sessions_round_trip() {
        let database = test_database();
        let semester = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");

        let course = database
            .create_course(CreateCourseInput {
                semester_id: semester.id.clone(),
                course: CourseWriteInput {
                    code: Some("COMP 102".to_string()),
                    name: "Programming Fundamentals".to_string(),
                    section: Some("L1".to_string()),
                    component: Some("Lecture".to_string()),
                    credits: Some(3.0),
                    grading_basis: Some("Graded".to_string()),
                    instructor: Some("Dr. Example".to_string()),
                    color: Some("#4F46E5".to_string()),
                    notes: Some("Bring a laptop".to_string()),
                    sessions: vec![
                        CourseSessionInput {
                            id: None,
                            weekday: 2,
                            start_time: "09:00".to_string(),
                            end_time: "10:30".to_string(),
                            classroom: Some("Room 101".to_string()),
                            first_date: Some("2026-09-01".to_string()),
                            last_date: Some("2026-12-01".to_string()),
                            teaching_weeks: Some("odd".to_string()),
                        },
                        CourseSessionInput {
                            id: None,
                            weekday: 4,
                            start_time: "14:00".to_string(),
                            end_time: "15:30".to_string(),
                            classroom: None,
                            first_date: None,
                            last_date: None,
                            teaching_weeks: None,
                        },
                    ],
                },
            })
            .expect("create course");
        assert_eq!(course.sessions.len(), 2);
        assert_eq!(course.code.as_deref(), Some("COMP 102"));
        assert_eq!(course.sessions[0].teaching_weeks, "odd");
        assert_eq!(course.sessions[1].teaching_weeks, "all");

        let listed = database.list_courses(&semester.id).expect("list courses");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].sessions.len(), 2);

        let updated = database
            .update_course(UpdateCourseInput {
                id: course.id.clone(),
                course: CourseWriteInput {
                    code: Some("COMP 102".to_string()),
                    name: "Programming Fundamentals II".to_string(),
                    section: Some("L1".to_string()),
                    component: Some("Lecture".to_string()),
                    credits: Some(3.0),
                    grading_basis: Some("Graded".to_string()),
                    instructor: Some("Dr. Example".to_string()),
                    color: None,
                    notes: None,
                    sessions: vec![CourseSessionInput {
                        id: Some(course.sessions[0].id.clone()),
                        weekday: 3,
                        start_time: "11:00".to_string(),
                        end_time: "12:00".to_string(),
                        classroom: Some("Room 202".to_string()),
                        first_date: None,
                        last_date: None,
                        teaching_weeks: Some("1-5,7".to_string()),
                    }],
                },
            })
            .expect("update course");
        assert_eq!(updated.name, "Programming Fundamentals II");
        assert_eq!(updated.sessions.len(), 1);
        assert_eq!(updated.sessions[0].weekday, 3);
        assert_eq!(updated.sessions[0].id, course.sessions[0].id);
        assert_eq!(updated.color.as_deref(), Some("#4F46E5"));

        let preserved_session_id = updated.sessions[0].id.clone();
        database
            .create_schedule_exception(CreateScheduleExceptionInput {
                class_session_id: preserved_session_id.clone(),
                original_date: "2026-09-08".to_string(),
                exception_type: "cancelled".to_string(),
                new_date: None,
                new_start_time: None,
                new_end_time: None,
                new_classroom: None,
                note: None,
            })
            .expect("create exception");
        let updated_again = database
            .update_course(UpdateCourseInput {
                id: updated.id.clone(),
                course: CourseWriteInput {
                    code: Some("COMP 102".to_string()),
                    name: "Programming Fundamentals III".to_string(),
                    section: None,
                    component: None,
                    credits: None,
                    grading_basis: None,
                    instructor: None,
                    color: None,
                    notes: None,
                    sessions: vec![CourseSessionInput {
                        id: Some(preserved_session_id),
                        weekday: 3,
                        start_time: "11:00".to_string(),
                        end_time: "12:00".to_string(),
                        classroom: Some("Room 203".to_string()),
                        first_date: None,
                        last_date: None,
                        teaching_weeks: Some("all".to_string()),
                    }],
                },
            })
            .expect("update course without dropping session");
        assert_eq!(updated_again.sessions[0].classroom.as_deref(), Some("Room 203"));
        assert_eq!(
            database
                .list_schedule_exceptions(Some(&semester.id))
                .expect("list preserved exceptions")
                .len(),
            1
        );

        database
            .update_course(UpdateCourseInput {
                id: updated.id.clone(),
                course: CourseWriteInput {
                    code: Some("COMP 102".to_string()),
                    name: "Programming Fundamentals IV".to_string(),
                    section: None,
                    component: None,
                    credits: None,
                    grading_basis: None,
                    instructor: None,
                    color: None,
                    notes: None,
                    sessions: vec![],
                },
            })
            .expect("remove all sessions");
        assert!(database
            .list_schedule_exceptions(Some(&semester.id))
            .expect("list removed session exceptions")
            .is_empty());

        database.delete_course(&course.id).expect("delete course");
        assert!(database.list_courses(&semester.id).expect("list").is_empty());
        let dashboard = database.dashboard().expect("dashboard");
        assert_eq!(dashboard.counts.courses, 0);
        assert_eq!(dashboard.counts.class_sessions, 0);
    }

    #[test]
    fn manual_course_validation_rejects_bad_time_and_weekday() {
        let database = test_database();
        let semester = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");
        let base = CourseWriteInput {
            code: None,
            name: "Invalid".to_string(),
            section: None,
            component: None,
            credits: None,
            grading_basis: None,
            instructor: None,
            color: None,
            notes: None,
            sessions: vec![],
        };

        let bad_weekday = database.create_course(CreateCourseInput {
            semester_id: semester.id.clone(),
            course: CourseWriteInput {
                sessions: vec![CourseSessionInput {
                    id: None,
                    weekday: 9,
                    start_time: "09:00".to_string(),
                    end_time: "10:00".to_string(),
                    classroom: None,
                    first_date: None,
                    last_date: None,
                    teaching_weeks: None,
                }],
                ..base.clone()
            },
        });
        assert!(bad_weekday.is_err());

        let bad_time = database.create_course(CreateCourseInput {
            semester_id: semester.id,
            course: CourseWriteInput {
                sessions: vec![CourseSessionInput {
                    id: None,
                    weekday: 1,
                    start_time: "10:00".to_string(),
                    end_time: "09:00".to_string(),
                    classroom: None,
                    first_date: None,
                    last_date: None,
                    teaching_weeks: None,
                }],
                ..base
            },
        });
        assert!(bad_time.is_err());
    }

    #[test]
    fn schedule_exceptions_are_created_listed_and_deleted() {
        let database = test_database();
        let semester = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");
        let course = database
            .create_course(CreateCourseInput {
                semester_id: semester.id.clone(),
                course: CourseWriteInput {
                    code: Some("COMP 102".to_string()),
                    name: "Programming".to_string(),
                    section: None,
                    component: None,
                    credits: None,
                    grading_basis: None,
                    instructor: None,
                    color: None,
                    notes: None,
                    sessions: vec![CourseSessionInput {
                        id: None,
                        weekday: 2,
                        start_time: "09:00".to_string(),
                        end_time: "10:00".to_string(),
                        classroom: Some("Room 1".to_string()),
                        first_date: Some("2026-09-01".to_string()),
                        last_date: Some("2026-12-20".to_string()),
                        teaching_weeks: None,
                    }],
                },
            })
            .expect("create course");
        let session_id = course.sessions[0].id.clone();

        let cancelled = database
            .create_schedule_exception(CreateScheduleExceptionInput {
                class_session_id: session_id.clone(),
                original_date: "2026-09-08".to_string(),
                exception_type: "cancelled".to_string(),
                new_date: None,
                new_start_time: None,
                new_end_time: None,
                new_classroom: None,
                note: Some("Holiday".to_string()),
            })
            .expect("create cancelled exception");
        assert_eq!(cancelled.course_id, course.id);
        assert_eq!(cancelled.exception_type, "cancelled");

        let duplicate = database.create_schedule_exception(CreateScheduleExceptionInput {
            class_session_id: session_id.clone(),
            original_date: "2026-09-08".to_string(),
            exception_type: "cancelled".to_string(),
            new_date: None,
            new_start_time: None,
            new_end_time: None,
            new_classroom: None,
            note: None,
        });
        assert!(duplicate.is_err());

        let moved = database
            .create_schedule_exception(CreateScheduleExceptionInput {
                class_session_id: session_id,
                original_date: "2026-09-15".to_string(),
                exception_type: "moved".to_string(),
                new_date: Some("2026-09-16".to_string()),
                new_start_time: Some("14:00".to_string()),
                new_end_time: Some("15:30".to_string()),
                new_classroom: Some("Room 202".to_string()),
                note: None,
            })
            .expect("create moved exception");
        assert_eq!(moved.new_date.as_deref(), Some("2026-09-16"));

        let exceptions = database
            .list_schedule_exceptions(Some(&semester.id))
            .expect("list exceptions");
        assert_eq!(exceptions.len(), 2);

        database
            .delete_schedule_exception(&cancelled.id)
            .expect("delete cancelled exception");
        assert_eq!(
            database
                .list_schedule_exceptions(Some(&semester.id))
                .expect("list")
                .len(),
            1
        );

        let invalid = database.create_schedule_exception(CreateScheduleExceptionInput {
            class_session_id: String::new(),
            original_date: "2026-09-22".to_string(),
            exception_type: "cancelled".to_string(),
            new_date: None,
            new_start_time: None,
            new_end_time: None,
            new_classroom: None,
            note: None,
        });
        assert!(invalid.is_err());
    }

    #[test]
    fn semester_dates_are_created_listed_and_deleted() {
        let database = test_database();
        let semester = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");
        let holiday = database
            .create_semester_date(CreateSemesterDateInput {
                semester_id: semester.id.clone(),
                kind: "holiday".to_string(),
                start_date: "2026-10-01".to_string(),
                end_date: "2026-10-03".to_string(),
                title: "National Day".to_string(),
                notes: Some("Campus closed".to_string()),
            })
            .expect("create holiday");
        assert_eq!(holiday.kind, "holiday");
        assert_eq!(holiday.end_date, "2026-10-03");

        let exam = database
            .create_semester_date(CreateSemesterDateInput {
                semester_id: semester.id.clone(),
                kind: "exam".to_string(),
                start_date: "2026-12-14".to_string(),
                end_date: "2026-12-18".to_string(),
                title: "Final examinations".to_string(),
                notes: None,
            })
            .expect("create exam period");
        assert_eq!(exam.kind, "exam");

        let dates = database
            .list_semester_dates(&semester.id)
            .expect("list academic dates");
        assert_eq!(dates.len(), 2);

        let invalid = database.create_semester_date(CreateSemesterDateInput {
            semester_id: semester.id.clone(),
            kind: "holiday".to_string(),
            start_date: "2026-10-05".to_string(),
            end_date: "2026-10-01".to_string(),
            title: "Bad range".to_string(),
            notes: None,
        });
        assert!(invalid.is_err());

        database
            .delete_semester_date(&holiday.id)
            .expect("delete holiday");
        assert_eq!(
            database
                .list_semester_dates(&semester.id)
                .expect("list")
                .len(),
            1
        );
    }

    #[test]
    fn deletion_rolls_back_if_tombstone_cannot_be_recorded() {
        let db = test_database();
        let event = db.create_event(CreateEventInput {
            semester_id: None, title: "Keep on failure".into(), description: None, location: None,
            start_at: "2026-09-10T09:00:00+08:00".into(), end_at: "2026-09-10T10:00:00+08:00".into(),
            all_day: false, event_type: "personal".into(),
        }).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute_batch("CREATE TRIGGER fail_tombstone BEFORE INSERT ON sync_deletions BEGIN SELECT RAISE(ABORT, 'test'); END;").unwrap();
        }
        assert!(db.delete_event(&event.id).is_err());
        assert_eq!(db.list_events(None).unwrap().len(), 1);
    }

    #[test]
    fn session_deletion_propagates_and_blocks_stale_resurrection() {
        let source = test_database();
        let target = test_database();
        let semester = source.create_semester(CreateSemesterInput {
            name: "Term".into(), academic_year: "2026".into(), start_date: "2026-01-01".into(), end_date: "2026-12-31".into(),
        }).unwrap();
        let course = source.create_course(CreateCourseInput {
            semester_id: semester.id.clone(), course: CourseWriteInput {
                code: None, name: "Course".into(), section: None, component: None, credits: None,
                grading_basis: None, instructor: None, color: None, notes: None,
                sessions: vec![CourseSessionInput { id: None, weekday: 1, start_time: "09:00".into(),
                    end_time: "10:00".into(), classroom: None, first_date: None, last_date: None, teaching_weeks: None }],
            },
        }).unwrap();
        source.create_schedule_exception(CreateScheduleExceptionInput {
            class_session_id: course.sessions[0].id.clone(), original_date: "2026-09-07".into(),
            exception_type: "cancelled".into(), new_date: None, new_start_time: None,
            new_end_time: None, new_classroom: None, note: None,
        }).unwrap();
        let stale = source.export_sync_bundle().unwrap();
        target.merge_sync_bundle(stale.clone()).unwrap();
        source.update_course(UpdateCourseInput { id: course.id.clone(), course: CourseWriteInput {
            code: None, name: "Course".into(), section: None, component: None, credits: None,
            grading_basis: None, instructor: None, color: None, notes: None, sessions: vec![],
        }}).unwrap();
        let deletion = source.export_sync_bundle().unwrap();
        assert!(deletion.deletions.iter().any(|d| d.entity_type == "session"));
        assert!(deletion.deletions.iter().any(|d| d.entity_type == "schedule_exception"));
        target.merge_sync_bundle(deletion).unwrap();
        target.merge_sync_bundle(stale).unwrap();
        assert!(target.list_courses(&semester.id).unwrap()[0].sessions.is_empty());
        assert!(target.list_schedule_exceptions(Some(&semester.id)).unwrap().is_empty());
    }

    #[test]
    fn sync_conflicts_persist_and_acknowledgement_preserves_unseen_issues() {
        let source = test_database();
        let target = test_database();
        let event = source.create_event(CreateEventInput {
            semester_id: None, title: "Shared".into(), description: None, location: None,
            start_at: "2026-09-10T09:00:00+08:00".into(), end_at: "2026-09-10T10:00:00+08:00".into(),
            all_day: false, event_type: "personal".into(),
        }).unwrap();
        let original = source.export_sync_bundle().unwrap();
        target.merge_sync_bundle(original.clone()).unwrap();
        { let conn = target.conn.lock().unwrap();
          conn.execute("UPDATE calendar_events SET updated_at = '2100-01-01T00:00:00Z' WHERE id = ?1", params![event.id]).unwrap(); }
        let result = target.merge_sync_bundle(original).unwrap();
        assert!(!result.conflicts.is_empty());
        let raw = target.get_setting("sync_pending_conflicts").unwrap().unwrap();
        let stored: Vec<String> = serde_json::from_str(&raw).unwrap();
        assert_eq!(stored, result.conflicts);
        assert_eq!(target.acknowledge_sync_conflicts(&["unseen".into()]).unwrap(), stored);
        assert!(target.acknowledge_sync_conflicts(&stored).unwrap().is_empty());
    }

    #[test]
    fn full_snapshot_exchange_preserves_changes_on_both_devices_and_is_repeatable() {
        let first = test_database();
        let second = test_database();
        for (db, title) in [(&first, "First device"), (&second, "Second device")] {
            db.create_event(CreateEventInput {
                semester_id: None, title: title.into(), description: None, location: None,
                start_at: "2026-09-10T09:00:00+08:00".into(),
                end_at: "2026-09-10T10:00:00+08:00".into(), all_day: false,
                event_type: "personal".into(),
            }).unwrap();
        }
        second.merge_sync_bundle(first.export_sync_bundle().unwrap()).unwrap();
        first.merge_sync_bundle(second.export_sync_bundle().unwrap()).unwrap();
        assert_eq!(first.list_events(None).unwrap().len(), 2);
        assert_eq!(second.list_events(None).unwrap().len(), 2);
        let first_result = first.merge_sync_bundle(second.export_sync_bundle().unwrap()).unwrap();
        let second_result = second.merge_sync_bundle(first.export_sync_bundle().unwrap()).unwrap();
        assert!(first_result.conflicts.is_empty() && second_result.conflicts.is_empty());
        assert_eq!(first.list_events(None).unwrap().len(), 2);
        assert_eq!(second.list_events(None).unwrap().len(), 2);
    }

    fn personal_event(db: &Database, title: &str) -> crate::models::CalendarEvent {
        db.create_event(CreateEventInput {
            semester_id: None,
            title: title.to_string(),
            description: None,
            location: None,
            start_at: "2026-09-10T09:00:00+08:00".to_string(),
            end_at: "2026-09-10T10:00:00+08:00".to_string(),
            all_day: false,
            event_type: "personal".to_string(),
        })
        .unwrap()
    }

    #[test]
    fn authority_revision_tracks_changes_and_exports_only_deltas() {
        let authority = test_database();
        assert_eq!(authority.sync_revision().unwrap(), 0);

        authority
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".into(),
                academic_year: "2026-27".into(),
                start_date: "2026-09-01".into(),
                end_date: "2026-12-20".into(),
            })
            .unwrap();
        let revision_after_semester = authority.sync_revision().unwrap();
        assert!(revision_after_semester > 0);

        let (full_revision, full) = authority.export_authoritative_bundle(None).unwrap();
        assert_eq!(full_revision, revision_after_semester);
        assert_eq!(full.semesters.len(), 1);

        let event = personal_event(&authority, "New event");
        let revision_after_event = authority.sync_revision().unwrap();
        assert!(revision_after_event > revision_after_semester);

        let (_, delta) = authority
            .export_authoritative_bundle(Some(revision_after_semester))
            .unwrap();
        assert!(delta.semesters.is_empty(), "unchanged semester must be omitted");
        assert_eq!(delta.events.len(), 1);

        authority.delete_event(&event.id).unwrap();
        let revision_after_delete = authority.sync_revision().unwrap();
        let (_, deleted) = authority
            .export_authoritative_bundle(Some(revision_after_event))
            .unwrap();
        assert!(deleted.events.is_empty());
        assert!(deleted
            .deletions
            .iter()
            .any(|item| item.entity_type == "event" && item.entity_id == event.id));
        assert_eq!(
            authority.export_authoritative_bundle(Some(revision_after_delete)).unwrap().1.events.len(),
            0
        );
    }

    #[test]
    fn authority_mediates_multiple_clients_and_applies_authoritative_values() {
        let authority = test_database();
        let phone_a = test_database();
        let phone_b = test_database();

        let (_, initial) = authority.export_authoritative_bundle(None).unwrap();
        phone_a.apply_authoritative_bundle(initial.clone(), true).unwrap();
        phone_b.apply_authoritative_bundle(initial, true).unwrap();

        // Phone A creates an event offline and uploads its full local schedule.
        let event_a = personal_event(&phone_a, "From phone A");
        authority.merge_sync_bundle(phone_a.export_sync_bundle().unwrap()).unwrap();
        let (_, delta_for_b) = authority.export_authoritative_bundle(Some(0)).unwrap();
        phone_b.apply_authoritative_bundle(delta_for_b, false).unwrap();
        assert_eq!(phone_b.list_events(None).unwrap().len(), 1);
        assert_eq!(phone_b.list_events(None).unwrap()[0].id, event_a.id);

        // Phone B creates another event and uploads; both phones converge.
        personal_event(&phone_b, "From phone B");
        authority.merge_sync_bundle(phone_b.export_sync_bundle().unwrap()).unwrap();
        let (revision, delta_for_a) = authority.export_authoritative_bundle(Some(0)).unwrap();
        phone_a.apply_authoritative_bundle(delta_for_a, false).unwrap();
        assert_eq!(phone_a.list_events(None).unwrap().len(), 2);
        assert_eq!(phone_b.list_events(None).unwrap().len(), 2);
        assert!(revision > 0);

        // Authority values replace a client value even with an older timestamp.
        let event = phone_a.list_events(None).unwrap()[0].clone();
        {
            let conn = phone_a.conn.lock().unwrap();
            conn.execute(
                "UPDATE calendar_events SET title = 'phone newer', updated_at = '2100-01-01T00:00:00Z' WHERE id = ?1",
                params![event.id],
            )
            .unwrap();
        }
        {
            let conn = authority.conn.lock().unwrap();
            conn.execute(
                "UPDATE calendar_events SET title = 'authority wins', updated_at = '2000-01-01T00:00:00Z' WHERE id = ?1",
                params![event.id],
            )
            .unwrap();
        }
        let (_, delta) = authority.export_authoritative_bundle(Some(revision)).unwrap();
        phone_a.apply_authoritative_bundle(delta, false).unwrap();
        let applied = phone_a
            .list_events(None)
            .unwrap()
            .into_iter()
            .find(|item| item.id == event.id)
            .unwrap();
        assert_eq!(applied.title, "authority wins");
    }

    #[test]
    fn authority_echo_reverts_rejected_values_and_reports_missing_entities() {
        let authority = test_database();
        let phone = test_database();
        let event = personal_event(&authority, "authority value");
        let (_, snapshot) = authority.export_authoritative_bundle(None).unwrap();
        phone.apply_authoritative_bundle(snapshot, true).unwrap();

        // A client edit with an older timestamp is rejected by the authority.
        {
            let conn = phone.conn.lock().unwrap();
            conn.execute(
                "UPDATE calendar_events SET title = 'client older', updated_at = '2000-01-01T00:00:00Z' WHERE id = ?1",
                params![event.id],
            )
            .unwrap();
        }
        let upload = phone.export_authoritative_bundle(None).unwrap().1;
        let echo_ids = SyncEchoIds::from_bundle(&upload);
        authority.merge_sync_bundle(upload).unwrap();
        let echo = authority.export_sync_rows_for_ids(&echo_ids).unwrap();
        assert_eq!(echo.events.len(), 1);
        assert_eq!(echo.events[0].title, "authority value");
        phone.apply_authoritative_bundle(echo, false).unwrap();
        assert_eq!(phone.list_events(None).unwrap()[0].title, "authority value");

        // An uploaded entity the authority does not have is echoed as deleted.
        {
            let conn = phone.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO calendar_events
                    (id, semester_id, title, description, location, start_at, end_at, all_day,
                     event_type, completed, source, created_at, updated_at)
                 VALUES ('ghost', NULL, 'Ghost', NULL, NULL, '2026-09-11T09:00:00Z',
                         '2026-09-11T10:00:00Z', 0, 'personal', 0, 'local',
                         '2026-09-01T00:00:00Z', '2026-09-01T00:00:00Z')",
                [],
            )
            .unwrap();
        }
        let upload = phone.export_authoritative_bundle(None).unwrap().1;
        let ids = SyncEchoIds::from_bundle(&upload);
        let echo = authority.export_sync_rows_for_ids(&ids).unwrap();
        assert!(echo
            .deletions
            .iter()
            .any(|item| item.entity_type == "event" && item.entity_id == "ghost"));
    }

    #[test]
    fn initial_authoritative_snapshot_clears_stale_client_rows() {
        let authority = test_database();
        let phone = test_database();
        personal_event(&phone, "Stale phone event");
        let (_, snapshot) = authority.export_authoritative_bundle(None).unwrap();
        phone.apply_authoritative_bundle(snapshot, true).unwrap();
        assert!(phone.list_events(None).unwrap().is_empty());
    }

    #[test]
    fn sync_tombstone_prevents_resurrection_and_survives_older_deletion() {
        let first = test_database();
        let second = test_database();
        let third = test_database();
        let event = first.create_event(CreateEventInput {
            semester_id: None, title: "Shared".to_string(), description: None, location: None,
            start_at: "2026-09-10T09:00:00+08:00".to_string(),
            end_at: "2026-09-10T10:00:00+08:00".to_string(), all_day: false,
            event_type: "personal".to_string(),
        }).unwrap();
        let original = first.export_sync_bundle().unwrap();
        second.merge_sync_bundle(original.clone()).unwrap();
        third.merge_sync_bundle(original.clone()).unwrap();
        first.delete_event(&event.id).unwrap();
        let deleted = first.export_sync_bundle().unwrap();
        second.merge_sync_bundle(deleted.clone()).unwrap();
        second.merge_sync_bundle(original.clone()).unwrap();
        assert!(second.list_events(None).unwrap().is_empty());
        let mut older = deleted.clone();
        older.deletions[0].deleted_at = "2000-01-01T00:00:00Z".to_string();
        second.merge_sync_bundle(older).unwrap();
        second.merge_sync_bundle(original).unwrap();
        assert!(second.list_events(None).unwrap().is_empty());
        third.merge_sync_bundle(second.export_sync_bundle().unwrap()).unwrap();
        assert!(third.list_events(None).unwrap().is_empty());
        let repeat = third.merge_sync_bundle(second.export_sync_bundle().unwrap()).unwrap();
        assert!(repeat.conflicts.is_empty());
    }

    #[test]
    fn incoming_parent_deletion_preserves_newer_dependent_event() {
        let source = test_database();
        let target = test_database();
        let semester = source.create_semester(CreateSemesterInput {
            name: "Semester".into(), academic_year: "2026".into(),
            start_date: "2026-01-01".into(), end_date: "2026-12-31".into(),
        }).unwrap();
        target.merge_sync_bundle(source.export_sync_bundle().unwrap()).unwrap();
        source.delete_semester(&semester.id).unwrap();
        let event = target.create_event(CreateEventInput {
            semester_id: Some(semester.id.clone()), title: "Newer event".into(),
            description: None, location: None, start_at: "2026-09-10T09:00:00+08:00".into(),
            end_at: "2026-09-10T10:00:00+08:00".into(), all_day: false,
            event_type: "personal".into(),
        }).unwrap();
        {
            let conn = target.conn.lock().unwrap();
            conn.execute("UPDATE calendar_events SET updated_at = '2100-01-01T00:00:00Z' WHERE id = ?1", params![event.id]).unwrap();
        }
        let result = target.merge_sync_bundle(source.export_sync_bundle().unwrap()).unwrap();
        assert!(result.conflicts.iter().any(|value| value.contains("newer dependent")));
        assert_eq!(target.list_events(None).unwrap().len(), 1);
        assert_eq!(target.list_semesters().unwrap().len(), 1);
    }

    #[test]
    fn sync_bundle_round_trips_schedule_data_and_deletions() {
        let source = test_database();
        let target = test_database();
        let semester = source
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");
        let course = source
            .create_course(CreateCourseInput {
                semester_id: semester.id.clone(),
                course: CourseWriteInput {
                    code: Some("SYNC 101".to_string()),
                    name: "Sync Course".to_string(),
                    section: None,
                    component: None,
                    credits: None,
                    grading_basis: None,
                    instructor: None,
                    color: None,
                    notes: None,
                    sessions: vec![CourseSessionInput {
                        id: None,
                        weekday: 2,
                        start_time: "09:00".to_string(),
                        end_time: "10:00".to_string(),
                        classroom: None,
                        first_date: None,
                        last_date: None,
                        teaching_weeks: None,
                    }],
                },
            })
            .expect("create course");
        source
            .create_schedule_exception(CreateScheduleExceptionInput {
                class_session_id: course.sessions[0].id.clone(),
                original_date: "2026-09-08".to_string(),
                exception_type: "cancelled".to_string(),
                new_date: None,
                new_start_time: None,
                new_end_time: None,
                new_classroom: None,
                note: None,
            })
            .expect("create exception");
        let event = source
            .create_event(CreateEventInput {
                semester_id: Some(semester.id.clone()),
                title: "Sync Event".to_string(),
                description: None,
                location: None,
                start_at: "2026-09-10T09:00:00+08:00".to_string(),
                end_at: "2026-09-10T10:00:00+08:00".to_string(),
                all_day: false,
                event_type: "personal".to_string(),
            })
            .expect("create event");
        source
            .create_semester_date(CreateSemesterDateInput {
                semester_id: semester.id.clone(),
                kind: "holiday".to_string(),
                start_date: "2026-10-01".to_string(),
                end_date: "2026-10-01".to_string(),
                title: "Sync Holiday".to_string(),
                notes: None,
            })
            .expect("create academic date");

        let bundle = source.export_sync_bundle().expect("export bundle");
        assert_eq!(bundle.semesters.len(), 1);
        assert_eq!(bundle.courses.len(), 1);
        assert_eq!(bundle.schedule_exceptions.len(), 1);
        let cursor = bundle.generated_at.clone();
        std::thread::sleep(std::time::Duration::from_millis(10));
        source
            .update_semester(UpdateSemesterInput {
                id: semester.id.clone(),
                name: "Fall 2026 updated".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("update after cursor");
        let delta = source
            .export_sync_bundle_since(Some(&cursor))
            .expect("incremental bundle");
        assert_eq!(delta.semesters.len(), 1);
        assert!(delta.courses.is_empty());
        assert!(delta.events.is_empty());
        // A session may be newer even when its parent course has the same revision.
        let mut child_update = bundle.clone();
        child_update.courses[0].sessions[0].classroom = Some("Updated room".into());
        child_update.courses[0].sessions[0].updated_at = "2099-01-01T00:00:00Z".into();
        let waiting_target = test_database();
        let mut event_before_parent = bundle.clone();
        event_before_parent.semesters.clear();
        event_before_parent.courses.clear();
        event_before_parent.schedule_exceptions.clear();
        event_before_parent.semester_dates.clear();
        let skipped = waiting_target.merge_sync_bundle(event_before_parent).expect("skip missing parent");
        assert!(skipped.conflicts.iter().any(|value| value.contains("event") && value.contains("missing")));
        waiting_target.merge_sync_bundle(bundle.clone()).expect("retry with parent");
        let result = waiting_target.export_sync_bundle().expect("export retried event");
        assert_eq!(result.events[0].semester_id.as_deref(), Some(semester.id.as_str()));
        let summary = target.merge_sync_bundle(bundle.clone()).expect("merge bundle");
        assert!(summary.inserted > 0);
        let repeated = target.merge_sync_bundle(bundle).expect("repeat merge");
        assert!(repeated.conflicts.is_empty(), "unchanged records are not conflicts: {:?}", repeated.conflicts);
        waiting_target.merge_sync_bundle(child_update).expect("merge updated child");
        assert_eq!(waiting_target.list_courses(&semester.id).expect("courses")[0].sessions[0].classroom.as_deref(), Some("Updated room"));
        assert_eq!(target.list_semesters().expect("list").len(), 1);
        assert_eq!(
            target.list_courses(&semester.id).expect("courses")[0]
                .sessions
                .len(),
            1
        );
        assert_eq!(target.list_events(None).expect("events").len(), 1);
        assert_eq!(
            target
                .list_schedule_exceptions(Some(&semester.id))
                .expect("exceptions")
                .len(),
            1
        );

        source.delete_event(&event.id).expect("delete event");
        target
            .merge_sync_bundle(source.export_sync_bundle().expect("export deletion"))
            .expect("merge deletion");
        assert!(target.list_events(None).expect("events").is_empty());

        source
            .delete_semester(&semester.id)
            .expect("delete semester");
        target
            .merge_sync_bundle(source.export_sync_bundle().expect("export semester deletion"))
            .expect("merge semester deletion");
        assert!(target.list_semesters().expect("list").is_empty());
        assert!(target.list_events(None).expect("events").is_empty());
    }

    #[test]
    fn sync_merge_keeps_newer_local_changes() {
        let source = test_database();
        let target = test_database();
        let semester = source
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");
        target
            .merge_sync_bundle(source.export_sync_bundle().expect("initial bundle"))
            .expect("initial merge");
        target
            .update_semester(UpdateSemesterInput {
                id: semester.id.clone(),
                name: "Local newer name".to_string(),
                academic_year: "2026-27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("local update");
        let summary = target
            .merge_sync_bundle(source.export_sync_bundle().expect("older bundle"))
            .expect("merge older bundle");
        assert!(summary.skipped > 0);
        assert_eq!(
            target.list_semesters().expect("list")[0].name,
            "Local newer name"
        );
    }

    #[test]
    fn lan_identity_and_peer_registry_round_trip() {
        let database = test_database();
        let first = database.device_identity().expect("identity");
        let second = database.device_identity().expect("stable identity");
        assert_eq!(first.id, second.id);
        assert_eq!(first.name, second.name);

        database
            .upsert_lan_peer(
                "peer-1",
                "Phone",
                "fingerprint",
                Some("token-hash"),
                None,
                None,
                None,
            )
            .expect("upsert peer");
        let peers = database.list_lan_peers().expect("list peers");
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].name, "Phone");
        assert!(database
            .peer_by_token_hash("token-hash")
            .expect("token lookup")
            .is_some());
        database.touch_lan_peer("peer-1", "2026-11-29T00:00:00Z").expect("touch");
        database
            .set_lan_peer_cursor("peer-1", "2026-11-29T00:00:00Z")
            .expect("cursor");
        database
            .set_lan_peer_sent_cursor("peer-1", "2026-11-29T00:05:00Z")
            .expect("sent cursor");
        let peers = database.list_lan_peers().expect("list peers");
        assert_eq!(peers[0].last_synced_at.as_deref(), Some("2026-11-29T00:00:00Z"));
        assert_eq!(
            database
                .lan_peer_record("peer-1")
                .expect("record")
                .expect("peer")
                .sync_cursor
                .as_deref(),
            Some("2026-11-29T00:00:00Z")
        );
        assert_eq!(
            database
                .lan_peer_record("peer-1")
                .expect("record")
                .expect("peer")
                .sent_cursor
                .as_deref(),
            Some("2026-11-29T00:05:00Z")
        );
        database.delete_lan_peer("peer-1").expect("delete peer");
        assert!(database.list_lan_peers().expect("list").is_empty());
    }

    #[test]
    fn synced_ai_results_are_allowlisted_read_only_and_idempotent() {
        let source = test_database();
        let target = test_database();
        let suggestion = ActivitySuggestion { id:"sync-ai-1".into(),source_kind:"email".into(),source_ref:Some("secret-source-ref".into()), title:"Meeting".into(),description:None,location:None,start_at:"2026-09-01T09:00:00+08:00".into(),end_at:"2026-09-01T10:00:00+08:00".into(),confidence:0.9,status:"pending".into(),created_at:"2026-01-01T00:00:00Z".into(),reviewed_at:None,event_id:None,bilingual_json:Some(r#"{"title":{"zh":"会议","en":"Meeting"},"description":{"zh":"讨论","en":"Discuss"},"location":null,"importance":"high","untrustedRaw":"private-email-body"}"#.into()) };
        let run = AiRun { id:"r".into(),provider:"test".into(),model:"test".into(),purpose:"test".into(),prompt_sha256:"private-prompt-hash".into(),response_sha256:None,status:"success".into(),error_code:None,created_at:"2026-01-01T00:00:00Z".into() };
        source.insert_ai_result(&run, &[suggestion]).unwrap();
        let bundle = source.export_sync_bundle().unwrap();
        let json = serde_json::to_string(&bundle).unwrap();
        for forbidden in ["secret-source-ref", "private-email-body", "private-prompt-hash", "sourceRef", "untrustedRaw"] { assert!(!json.contains(forbidden), "leaked {forbidden}"); }
        assert_eq!(bundle.ai_results.len(), 1);
        target.merge_sync_bundle(bundle.clone()).unwrap();
        target.merge_sync_bundle(bundle.clone()).unwrap();
        let result = target.list_synced_ai_results().unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title_zh, "会议");
        assert!(target.list_activity_suggestions(None).unwrap().is_empty());
        let mut legacy = serde_json::to_value(bundle).unwrap();
        legacy.as_object_mut().unwrap().remove("aiResults");
        let decoded: SyncBundle = serde_json::from_value(legacy).unwrap();
        assert!(decoded.ai_results.is_empty());
        target.merge_sync_bundle(decoded).unwrap();
        assert_eq!(target.list_synced_ai_results().unwrap().len(), 1);
        let malicious = r#"{"id":"a","kind":"classification","titleZh":"中","titleEn":"En","descriptionZh":"","descriptionEn":"","locationZh":"","locationEn":"","importance":"low","status":"classified","startAt":null,"endAt":null,"updatedAt":"2026-01-01T00:00:00Z","sourceRef":"secret"}"#;
        assert!(serde_json::from_str::<SyncAiResult>(malicious).is_err());
    }

    #[test]
    fn classification_source_migration_preserves_old_data_and_stays_out_of_sync() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);").unwrap();
        for (index, migration) in MIGRATIONS.iter().take(MIGRATIONS.len() - 2).enumerate() {
            conn.execute_batch(migration).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, '2026-01-01')", params![(index + 1) as i64]).unwrap();
        }
        conn.execute("INSERT INTO ai_classifications (id,source_kind,importance,reason_zh,reason_en,created_at) VALUES ('old','email','low','普通','Normal','2026-01-01T00:00:00Z')", []).unwrap();
        migrate(&mut conn).unwrap();
        let db = Database { conn: Mutex::new(conn) };
        assert_eq!(db.list_ai_classifications().unwrap()[0].source_ref, None);
        let item = crate::models::AiClassification { id: "new".into(), source_kind: "email".into(), source_ref: Some("opaque-cache-id".into()), importance: "high".into(), reason_zh: "考试".into(), reason_en: "Exam".into(), created_at: "2026-02-01T00:00:00Z".into() };
        let run = AiRun { id: "new-run".into(), provider: "test".into(), model: "test".into(), purpose: "classification".into(), prompt_sha256: "hash".into(), response_sha256: None, status: "success".into(), error_code: None, created_at: "2026-02-01".into() };
        assert!(!db.has_ai_classification("email", "opaque-cache-id").unwrap());
        db.insert_ai_result_with_classification(&run, &[], Some(&item)).unwrap();
        assert!(db.has_ai_classification("email", "opaque-cache-id").unwrap());
        assert!(!db.has_ai_classification("text", "opaque-cache-id").unwrap());
        assert!(!db.has_ai_classification("email", "another-message").unwrap());
        assert_eq!(db.list_ai_classifications().unwrap()[0].source_ref.as_deref(), Some("opaque-cache-id"));
        let bundle = serde_json::to_string(&db.export_sync_bundle().unwrap()).unwrap();
        assert!(!bundle.contains("opaque-cache-id"));
        assert!(bundle.contains("Exam"));
    }

    #[test]
    fn ai_suggestions_are_stored_and_reviewed() {
        let database = test_database();
        let suggestion = ActivitySuggestion {
            id: "suggestion-1".to_string(),
            source_kind: "text".to_string(),
            source_ref: Some("test".to_string()),
            title: "AI meeting".to_string(),
            description: None,
            location: None,
            start_at: "2026-09-01T09:00:00+08:00".to_string(),
            end_at: "2026-09-01T10:00:00+08:00".to_string(),
            confidence: 0.9,
            status: "pending".to_string(),
            created_at: "2026-11-29T00:00:00Z".to_string(),
            reviewed_at: None,
            event_id: None,
            bilingual_json: None,
        };
        let run = AiRun {
            id: "run-1".to_string(),
            provider: "openai-compatible".to_string(),
            model: "test-model".to_string(),
            purpose: "activity_extraction".to_string(),
            prompt_sha256: "prompt".to_string(),
            response_sha256: Some("response".to_string()),
            status: "success".to_string(),
            error_code: None,
            created_at: "2026-11-29T00:00:00Z".to_string(),
        };
        database
            .insert_ai_result(&run, &[suggestion])
            .expect("insert ai result");
        let pending = database
            .list_activity_suggestions(Some("pending"))
            .expect("pending");
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].title, "AI meeting");
        database
            .mark_activity_suggestion("suggestion-1", "rejected", None)
            .expect("reject");
        assert!(database
            .list_activity_suggestions(Some("pending"))
            .expect("pending")
            .is_empty());
        assert_eq!(database.list_ai_runs(10).expect("runs").len(), 1);
    }

    #[test]
    fn ai_acceptance_is_transactional_and_preserves_bilingual_result() {
        let db = test_database();
        let suggestion = ActivitySuggestion { id:"a".into(), source_kind:"text".into(), source_ref:None, title:"Meeting".into(), description:None, location:None, start_at:"2026-09-01T09:00:00+08:00".into(), end_at:"2026-09-01T10:00:00+08:00".into(), confidence:0.9, status:"pending".into(), created_at:"2026-01-01T00:00:00Z".into(), reviewed_at:None, event_id:None, bilingual_json:Some(r#"{"title":{"zh":"会议","en":"Meeting"}}"#.into()) };
        let run = AiRun { id:"r".into(),provider:"test".into(),model:"test".into(),purpose:"activity_extraction".into(),prompt_sha256:"x".into(),response_sha256:None,status:"success".into(),error_code:None,created_at:"2026-01-01T00:00:00Z".into() };
        db.insert_ai_result(&run, &[suggestion]).unwrap();
        let event = || CreateEventInput { semester_id:None,title:"编辑会议".into(),description:None,location:None,start_at:"2026-09-01T09:00:00+08:00".into(),end_at:"2026-09-01T10:00:00+08:00".into(),all_day:false,event_type:"personal".into() };
        let mut invalid = event(); invalid.end_at = "bad".into();
        assert!(db.accept_ai_suggestion("a", invalid).is_err());
        assert_eq!(db.get_activity_suggestion("a").unwrap().status, "pending");
        db.accept_ai_suggestion("a", event()).unwrap();
        assert!(db.accept_ai_suggestion("a", event()).is_err());
        let reviewed = db.get_activity_suggestion("a").unwrap();
        assert_eq!(reviewed.status, "accepted");
        assert!(reviewed.bilingual_json.unwrap().contains("会议"));
        let conn = db.conn.lock().unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM calendar_events WHERE title='编辑会议'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn ai_cleanup_preserves_structured_results_and_removes_old_audit() {
        let database = test_database();
        let old = "2020-01-01T00:00:00Z".to_string();
        let suggestion = ActivitySuggestion {
            id: "old-reviewed".to_string(),
            source_kind: "text".to_string(),
            source_ref: None,
            title: "Old".to_string(),
            description: None,
            location: None,
            start_at: "2020-01-02T09:00:00+08:00".to_string(),
            end_at: "2020-01-02T10:00:00+08:00".to_string(),
            confidence: 0.5,
            status: "pending".to_string(),
            created_at: old.clone(),
            reviewed_at: None,
            event_id: None,
            bilingual_json: None,
        };
        let pending = ActivitySuggestion {
            id: "old-pending".to_string(),
            ..suggestion.clone()
        };
        let run = AiRun {
            id: "old-run".to_string(),
            provider: "openai-compatible".to_string(),
            model: "test".to_string(),
            purpose: "activity_extraction".to_string(),
            prompt_sha256: "prompt".to_string(),
            response_sha256: None,
            status: "success".to_string(),
            error_code: None,
            created_at: old.clone(),
        };
        database
            .insert_ai_result(&run, &[suggestion, pending])
            .expect("seed");
        database
            .mark_activity_suggestion("old-reviewed", "rejected", None)
            .expect("review");
        let cleanup = database.cleanup_ai_data(30).expect("cleanup");
        assert_eq!(cleanup.deleted_suggestions, 0);
        assert_eq!(cleanup.deleted_runs, 1);
        let remaining = database
            .list_activity_suggestions(None)
            .expect("remaining");
        assert_eq!(remaining.len(), 2);
    }

    #[test]
    fn upgrading_v1_database_preserves_existing_semester_data() {
        let mut conn = Connection::open_in_memory().expect("open in-memory database");
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE schema_migrations (
                 version INTEGER PRIMARY KEY NOT NULL,
                 applied_at TEXT NOT NULL
             );",
        )
        .expect("migration table");
        conn.execute_batch(MIGRATIONS[0]).expect("v1 schema");
        conn.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (1, '2026-01-01T00:00:00Z')",
            [],
        )
        .expect("v1 marker");
        conn.execute(
            "INSERT INTO semesters
                (id, name, academic_year, start_date, end_date, is_archived, created_at, updated_at)
             VALUES ('legacy-semester', 'Legacy 2025', '2025-26', '2025-09-01', '2025-12-20', 0,
                     '2025-08-01T00:00:00Z', '2025-08-01T00:00:00Z')",
            [],
        )
        .expect("legacy semester");
        migrate(&mut conn).expect("upgrade migrations");
        assert_eq!(current_schema_version(&conn).expect("version"), MIGRATIONS.len() as i64);
        let name: String = conn
            .query_row(
                "SELECT name FROM semesters WHERE id = 'legacy-semester'",
                [],
                |row| row.get(0),
            )
            .expect("preserved semester");
        assert_eq!(name, "Legacy 2025");
    }

    #[test]
    fn teaching_week_patterns_are_normalized_and_validated() {
        assert_eq!(validate_teaching_weeks(None).unwrap(), "all");
        assert_eq!(validate_teaching_weeks(Some("ODD")).unwrap(), "odd");
        assert_eq!(validate_teaching_weeks(Some("even")).unwrap(), "even");
        assert_eq!(
            validate_teaching_weeks(Some("1, 2, 3, 5-7, 9")).unwrap(),
            "1-3,5-7,9"
        );
        assert!(validate_teaching_weeks(Some("0")).is_err());
        assert!(validate_teaching_weeks(Some("61")).is_err());
        assert!(validate_teaching_weeks(Some("5-2")).is_err());
        assert!(validate_teaching_weeks(Some("1,,2")).is_err());
    }

    #[test]
    fn semester_validation_rejects_invalid_ranges_and_duplicates() {
        let database = test_database();
        let invalid = database.create_semester(CreateSemesterInput {
            name: "Bad term".to_string(),
            academic_year: "2026".to_string(),
            start_date: "2026-12-31".to_string(),
            end_date: "2026-01-01".to_string(),
        });
        assert!(invalid.is_err());

        let input = CreateSemesterInput {
            name: "Spring 2027".to_string(),
            academic_year: "2026–27".to_string(),
            start_date: "2027-01-10".to_string(),
            end_date: "2027-05-20".to_string(),
        };
        database
            .create_semester(CreateSemesterInput {
                name: input.name.clone(),
                academic_year: input.academic_year.clone(),
                start_date: input.start_date.clone(),
                end_date: input.end_date.clone(),
            })
            .expect("create first semester");
        let duplicate = database.create_semester(input);
        assert!(duplicate.is_err());
    }

    #[test]
    fn imports_sis_course_and_sessions_once() {
        let database = test_database();
        let semester = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026–27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");

        let sis_course = crate::services::sis::SisCourse {
            code: "COMP 1022P".to_string(),
            name: "Introduction to Computing with Java".to_string(),
            enrollment_status: "Enrolled".to_string(),
            units: Some("3".to_string()),
            grading_basis: Some("Graded".to_string()),
            sections: vec![crate::services::sis::SisClassSection {
                class_number: Some("1234".to_string()),
                section: Some("L1".to_string()),
                component: Some("Lecture".to_string()),
                days: vec!["Mo".to_string(), "We".to_string()],
                start_time: Some("09:00".to_string()),
                end_time: Some("09:50".to_string()),
                room: Some("Room 1024".to_string()),
                instructors: vec!["Alice Chan".to_string()],
                start_date: Some("2026-09-01".to_string()),
                end_date: Some("2026-11-30".to_string()),
            }],
            unparsed_lines: Vec::new(),
        };

        let summary = database
            .import_sis_courses(&semester.id, &[sis_course.clone()])
            .expect("import SIS course");
        assert_eq!(summary.imported_courses, 1);
        assert_eq!(summary.imported_sessions, 2);
        assert_eq!(summary.skipped_courses, 0);

        let courses = database
            .list_courses(&semester.id)
            .expect("list imported courses");
        assert_eq!(courses.len(), 1);
        assert_eq!(courses[0].code.as_deref(), Some("COMP 1022P"));
        assert_eq!(courses[0].sessions.len(), 2);
        assert_eq!(courses[0].sessions[0].weekday, 1);
        assert_eq!(courses[0].sessions[1].weekday, 3);

        let duplicate = database
            .import_sis_courses(&semester.id, &[sis_course])
            .expect("duplicate import is reported");
        assert_eq!(duplicate.imported_courses, 0);
        assert_eq!(duplicate.skipped_courses, 1);
    }

    #[test]
    fn event_round_trip_and_completion_state() {
        let database = test_database();
        let semester = database
            .create_semester(CreateSemesterInput {
                name: "Fall 2026".to_string(),
                academic_year: "2026–27".to_string(),
                start_date: "2026-09-01".to_string(),
                end_date: "2026-12-20".to_string(),
            })
            .expect("create semester");

        let event = database
            .create_event(CreateEventInput {
                semester_id: Some(semester.id.clone()),
                title: "Study group".to_string(),
                description: Some("Review notes".to_string()),
                location: Some("Library".to_string()),
                start_at: "2026-09-10T09:00:00+08:00".to_string(),
                end_at: "2026-09-10T10:00:00+08:00".to_string(),
                all_day: false,
                event_type: "personal".to_string(),
            })
            .expect("create event");
        assert!(!event.completed);

        let events = database
            .list_events(Some(&semester.id))
            .expect("list events");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Study group");
        assert_eq!(events[0].location.as_deref(), Some("Library"));

        database
            .set_event_completed(&event.id, true)
            .expect("complete event");
        let events = database
            .list_events(Some(&semester.id))
            .expect("list completed events");
        assert!(events[0].completed);

        let updated = database
            .update_event(UpdateEventInput {
                id: event.id.clone(),
                semester_id: Some(semester.id.clone()),
                title: "Study group (moved)".to_string(),
                description: Some("Bring the lab report".to_string()),
                location: Some("Room 204".to_string()),
                start_at: "2026-09-11T14:00:00+08:00".to_string(),
                end_at: "2026-09-11T15:30:00+08:00".to_string(),
                all_day: false,
                event_type: "exam".to_string(),
            })
            .expect("update event");
        assert_eq!(updated.title, "Study group (moved)");
        assert_eq!(updated.location.as_deref(), Some("Room 204"));
        assert!(updated.completed, "completion must survive editing");

        database.delete_event(&event.id).expect("delete event");
        assert!(database
            .list_events(Some(&semester.id))
            .expect("list events")
            .is_empty());

        let invalid = database.create_event(CreateEventInput {
            semester_id: Some(semester.id),
            title: "Bad".to_string(),
            description: None,
            location: None,
            start_at: "2026-09-10T10:00:00+08:00".to_string(),
            end_at: "2026-09-10T09:00:00+08:00".to_string(),
            all_day: false,
            event_type: "personal".to_string(),
        });
        assert!(invalid.is_err());
    }

    #[test]
    fn canvas_import_preserves_submission_and_handles_cancellation() {
        let database = test_database();
        let first = database
            .import_canvas_ics(include_str!("../tests/fixtures/canvas/valid.ics"))
            .expect("import Canvas ICS");
        assert_eq!(first.inserted, 2);
        assert_eq!(first.updated, 0);

        let deadlines = database
            .list_canvas_deadlines(false)
            .expect("list Canvas deadlines");
        assert_eq!(deadlines.len(), 2);
        let target = &deadlines[0];
        database
            .set_canvas_submission(&target.id, true)
            .expect("mark submitted");

        let changed = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:assignment-1@canvas\nSUMMARY:Problem Set 1 (revised)\nCATEGORIES:COMP 1022P\nDUE:20260912T155900Z\nSTATUS:CONFIRMED\nEND:VEVENT\nEND:VCALENDAR\n";
        let second = database
            .import_canvas_ics(changed)
            .expect("re-import changed deadline");
        assert_eq!(second.updated, 1);
        let deadlines = database
            .list_canvas_deadlines(false)
            .expect("list updated deadlines");
        let updated = deadlines
            .iter()
            .find(|deadline| deadline.canvas_uid == "assignment-1@canvas")
            .expect("updated assignment");
        assert_eq!(updated.title, "Problem Set 1 (revised)");
        assert_eq!(updated.submission_status, "submitted");

        let cancelled = database
            .import_canvas_ics(include_str!("../tests/fixtures/canvas/duplicates_cancelled.ics"))
            .expect("import cancelled deadline");
        assert_eq!(cancelled.cancelled, 1);
        assert!(database
            .list_canvas_deadlines(false)
            .expect("hide cancelled deadlines")
            .iter()
            .all(|deadline| deadline.canvas_uid != "duplicate@canvas"));
        assert!(database
            .list_canvas_deadlines(true)
            .expect("include cancelled deadlines")
            .iter()
            .any(|deadline| deadline.canvas_uid == "duplicate@canvas" && deadline.cancelled));
    }

    #[test]
    fn canvas_real_and_planned_times_override_feed_and_sync() {
        let database = test_database();
        database
            .import_canvas_ics(include_str!("../tests/fixtures/canvas/valid.ics"))
            .expect("import Canvas ICS");
        let deadline = database
            .list_canvas_deadlines(false)
            .expect("list deadlines")
            .into_iter()
            .find(|item| item.canvas_uid == "assignment-1@canvas")
            .expect("first deadline");
        assert!(deadline.due_override_at.is_none());
        assert!(deadline.planned_at.is_none());

        database
            .set_canvas_deadline_times(
                &deadline.id,
                Some("2026-09-11T09:00:00+08:00".to_string()),
                Some("2026-09-09T09:00:00+08:00".to_string()),
            )
            .expect("set real and planned times");
        let updated = database
            .list_canvas_deadlines(false)
            .expect("list updated deadlines")
            .into_iter()
            .find(|item| item.id == deadline.id)
            .expect("updated deadline");
        assert_eq!(updated.due_override_at.as_deref(), Some("2026-09-11T01:00:00+00:00"));
        assert_eq!(updated.planned_at.as_deref(), Some("2026-09-09T01:00:00+00:00"));

        // A feed refresh updates the Canvas time but must keep the user's real
        // override and planning time.
        let changed = include_str!("../tests/fixtures/canvas/valid.ics")
            .replace("20260910T155900Z", "20260912T155900Z");
        database.import_canvas_ics(&changed).expect("refresh feed");
        let refreshed = database
            .list_canvas_deadlines(false)
            .expect("list refreshed deadlines")
            .into_iter()
            .find(|item| item.id == deadline.id)
            .expect("refreshed deadline");
        assert_eq!(refreshed.due_at.as_deref(), Some("2026-09-12T15:59:00+00:00"));
        assert_eq!(refreshed.due_override_at.as_deref(), Some("2026-09-11T01:00:00+00:00"));
        assert_eq!(refreshed.planned_at.as_deref(), Some("2026-09-09T01:00:00+00:00"));

        assert!(database
            .set_canvas_deadline_times(
                &deadline.id,
                None,
                Some("2026-09-13T09:00:00+08:00".to_string()),
            )
            .is_err(), "planning time must be before the effective deadline");

        let target = test_database();
        let (_, bundle) = database.export_authoritative_bundle(None).expect("export canvas times");
        target
            .apply_authoritative_bundle(bundle, true)
            .expect("apply canvas times");
        let synced = target
            .list_canvas_deadlines(false)
            .expect("list synced deadlines")
            .into_iter()
            .find(|item| item.id == deadline.id)
            .expect("synced deadline");
        assert_eq!(synced.due_override_at.as_deref(), Some("2026-09-11T01:00:00+00:00"));
        assert_eq!(synced.planned_at.as_deref(), Some("2026-09-09T01:00:00+00:00"));
    }
}
