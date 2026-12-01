use chrono::{NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::sync::record_deletion;
use super::Database;
use crate::models::{
    CreateSemesterDateInput, CreateSemesterInput, Semester, SemesterDate, UpdateSemesterInput,
};

impl Database {
    pub fn list_semesters(&self) -> Result<Vec<Semester>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        read_semesters(&conn)
    }

    pub fn list_semester_dates(&self, semester_id: &str) -> Result<Vec<SemesterDate>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week, weekday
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
                    weekday: row.get(10)?,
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
        if input.weekday.is_some_and(|value| !(1..=7).contains(&value)) {
            return Err("Weekday must be between 1 and 7".to_string());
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
                (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, weekday)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                &id,
                &input.semester_id,
                &kind,
                &start.format("%Y-%m-%d").to_string(),
                &end.format("%Y-%m-%d").to_string(),
                &title,
                notes.as_deref(),
                &now,
                &now,
                input.weekday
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
            weekday: input.weekday,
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
}

pub(super) fn validate_semester_fields(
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

pub(super) fn read_semesters(conn: &Connection) -> Result<Vec<Semester>, String> {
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
