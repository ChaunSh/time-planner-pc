mod ai;
mod courses;
mod events;
mod migrations;
mod semesters;
mod settings;
mod sync;
#[cfg(test)]
mod tests;

use std::fs;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use tauri::{AppHandle, Manager};

use crate::models::{CalendarEvent, DashboardState, EntityCounts};
use migrations::{current_schema_version, ensure_indexes, migrate};
use semesters::read_semesters;

pub use sync::SyncEchoIds;

pub struct Database {
    pub(super) conn: Mutex<Connection>,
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
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -8000;",
        )
        .map_err(|error| format!("Cannot configure local database: {error}"))?;

        migrate(&mut conn)?;
        ensure_indexes(&conn)?;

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
                "SELECT id, title, start_at, end_at, all_day, event_type, completed, location,
                        description, repeat_pattern, repeat_until, course_id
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
                    repeat_pattern: row.get(9)?,
                    repeat_until: row.get(10)?,
                    course_id: row.get(11)?,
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
