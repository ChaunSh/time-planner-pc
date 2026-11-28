use std::fs;
use std::sync::Mutex;

use chrono::{NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::models::{
    CalendarEvent, CreateSemesterInput, DashboardState, EntityCounts, Semester,
};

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

    pub fn list_semesters(&self) -> Result<Vec<Semester>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        read_semesters(&conn)
    }

    pub fn create_semester(&self, input: CreateSemesterInput) -> Result<Semester, String> {
        let name = input.name.trim().to_string();
        let academic_year = input.academic_year.trim().to_string();
        let start_date = input.start_date.trim().to_string();
        let end_date = input.end_date.trim().to_string();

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

        Ok(semester)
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
                    (SELECT COUNT(*) FROM canvas_deadlines)",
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
                "SELECT id, title, start_at, end_at, all_day, event_type, completed, location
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
    fn migrations_are_idempotent_and_create_schema() {
        let mut conn = Connection::open_in_memory().expect("open in-memory database");
        migrate(&mut conn).expect("first migration");
        migrate(&mut conn).expect("second migration");

        let version = current_schema_version(&conn).expect("read schema version");
        assert_eq!(version, 1);

        for table in [
            "semesters",
            "courses",
            "class_sessions",
            "calendar_events",
            "canvas_deadlines",
            "app_settings",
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
        assert_eq!(dashboard.schema_version, 1);
        assert_eq!(dashboard.counts.semesters, 1);
        assert_eq!(dashboard.counts.courses, 0);
        assert_eq!(dashboard.semesters.len(), 1);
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
}
