use chrono::Utc;
use rusqlite::{params, Connection};

pub(super) const MIGRATIONS: &[&str] = &[r#"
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
"#, r#"
ALTER TABLE semester_dates ADD COLUMN weekday INTEGER CHECK (weekday BETWEEN 1 AND 7);
"#];

pub(super) fn migrate(conn: &mut Connection) -> Result<(), String> {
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

    ensure_indexes(conn)?;
    Ok(())
}

/// Create query performance indexes and Windows-private local cache tables
/// idempotently without bumping `schema_version` so existing Android v19 sync
/// clients remain fully compatible.
pub(super) fn ensure_indexes(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_ai_classifications_source
             ON ai_classifications(source_kind, source_ref);
         CREATE INDEX IF NOT EXISTS idx_lan_peers_token_hash
             ON lan_peers(token_hash);
         CREATE INDEX IF NOT EXISTS idx_ai_runs_created
             ON ai_runs(created_at);
         CREATE INDEX IF NOT EXISTS idx_calendar_events_end
             ON calendar_events(end_at);
         CREATE INDEX IF NOT EXISTS idx_courses_semester_code
             ON courses(semester_id, code);
         CREATE INDEX IF NOT EXISTS idx_synced_ai_results_updated
             ON synced_ai_results(updated_at);
         CREATE TABLE IF NOT EXISTS ai_analysis_cache (
             purpose TEXT NOT NULL,
             content_hash TEXT NOT NULL,
             result_json TEXT NOT NULL,
             created_at TEXT NOT NULL,
             PRIMARY KEY (purpose, content_hash)
         );
         CREATE INDEX IF NOT EXISTS idx_ai_analysis_cache_created
             ON ai_analysis_cache(created_at);
         CREATE TABLE IF NOT EXISTS todo_item_state (
             deadline_id TEXT PRIMARY KEY NOT NULL REFERENCES canvas_deadlines(id) ON DELETE CASCADE,
             removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
             removed_at TEXT,
             auto_completed INTEGER NOT NULL DEFAULT 0 CHECK (auto_completed IN (0, 1)),
             auto_complete_suppressed INTEGER NOT NULL DEFAULT 0 CHECK (auto_complete_suppressed IN (0, 1)),
             source_url TEXT
         );",
    )
    .map_err(|error| format!("Cannot create performance indexes: {error}"))?;

    let has_source_url: bool = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(todo_item_state)")
            .map_err(|error| format!("Cannot inspect todo_item_state schema: {error}"))?;
        let cols = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|error| format!("Cannot read todo_item_state schema: {error}"))?;
        let mut found = false;
        for col in cols {
            if col.map_err(|error| format!("Cannot decode column name: {error}"))? == "source_url" {
                found = true;
                break;
            }
        }
        found
    };
    if !has_source_url {
        conn.execute("ALTER TABLE todo_item_state ADD COLUMN source_url TEXT", [])
            .map_err(|error| format!("Cannot add source_url column to todo_item_state: {error}"))?;
    }

    for (column, sql_type) in [
        ("repeat_pattern", "TEXT"),
        ("repeat_until", "TEXT"),
        ("course_id", "TEXT"),
    ] {
        let exists: bool = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(calendar_events)")
                .map_err(|error| format!("Cannot inspect calendar_events schema: {error}"))?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(|error| format!("Cannot read calendar_events schema: {error}"))?;
            let mut found = false;
            for col in cols {
                if col.map_err(|error| format!("Cannot decode column name: {error}"))? == column {
                    found = true;
                    break;
                }
            }
            found
        };
        if !exists {
            conn.execute(
                &format!("ALTER TABLE calendar_events ADD COLUMN {column} {sql_type}"),
                [],
            )
            .map_err(|error| format!("Cannot add {column} column to calendar_events: {error}"))?;
        }
    }
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_calendar_events_course ON calendar_events(course_id)",
        [],
    )
    .map_err(|error| format!("Cannot create calendar_events course index: {error}"))?;
    Ok(())
}

pub(super) fn current_schema_version(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )
    .map_err(|error| format!("Cannot read schema version: {error}"))
}
