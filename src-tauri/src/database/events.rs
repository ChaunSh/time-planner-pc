use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::sync::record_deletion;
use super::Database;
use crate::models::{
    CalendarEvent, CanvasDeadline, CanvasImportSummary, CreateEventInput, CreateTodoInput,
    UpdateEventInput,
};
use crate::services::canvas::parse_canvas_ics;

impl Database {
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
            input.repeat_pattern.as_deref(),
            input.repeat_until.as_deref(),
            input.course_id.as_deref(),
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
        if let Some(course_id) = &values.course_id {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM courses WHERE id = ?1",
                    [course_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify course: {error}"))?;
            if exists == 0 {
                return Err("The selected course does not exist.".to_string());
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
            repeat_pattern: values.repeat_pattern,
            repeat_until: values.repeat_until,
            course_id: values.course_id,
        };
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "INSERT INTO calendar_events
                (id, semester_id, title, description, location, start_at, end_at, all_day,
                 event_type, completed, source, repeat_pattern, repeat_until, course_id,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 'local', ?10, ?11, ?12, ?13, ?14)",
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
                event.repeat_pattern.as_deref(),
                event.repeat_until.as_deref(),
                event.course_id.as_deref(),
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
            input.repeat_pattern.as_deref(),
            input.repeat_until.as_deref(),
            input.course_id.as_deref(),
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
        if let Some(course_id) = &values.course_id {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM courses WHERE id = ?1",
                    [course_id],
                    |row| row.get(0),
                )
                .map_err(|error| format!("Cannot verify course: {error}"))?;
            if exists == 0 {
                return Err("The selected course does not exist.".to_string());
            }
        }

        conn.execute(
            "UPDATE calendar_events
             SET semester_id = ?1, title = ?2, description = ?3, location = ?4,
                 start_at = ?5, end_at = ?6, all_day = ?7, event_type = ?8,
                 repeat_pattern = ?9, repeat_until = ?10, course_id = ?11, updated_at = ?12
             WHERE id = ?13",
            params![
                input.semester_id,
                &values.title,
                values.description.as_deref(),
                values.location.as_deref(),
                &values.start_at,
                &values.end_at,
                values.all_day as i64,
                &values.event_type,
                values.repeat_pattern.as_deref(),
                values.repeat_until.as_deref(),
                values.course_id.as_deref(),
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
            repeat_pattern: values.repeat_pattern,
            repeat_until: values.repeat_until,
            course_id: values.course_id,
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
                let user_removed: bool = transaction
                    .query_row(
                        "SELECT COALESCE(removed, 0) FROM todo_item_state WHERE deadline_id = ?1",
                        [&id],
                        |row| Ok(row.get::<_, i64>(0)? != 0),
                    )
                    .optional()
                    .map_err(|error| format!("Cannot check ToDo removed state: {error}"))?
                    .unwrap_or(false);
                let effective_cancelled = event.cancelled || user_removed;
                // Submission status and user removal are intentionally preserved.
                // Skip no-op updates so periodic feed refreshes do not flood sync_changes.
                let changed = transaction
                    .execute(
                        "UPDATE canvas_deadlines
                         SET title = ?1, course_name = ?2, due_at = ?3, description = ?4,
                             all_day = ?5, is_cancelled = ?6, timezone = ?7,
                             last_synced_at = ?8, updated_at = ?9
                         WHERE id = ?10
                           AND (title IS NOT ?1 OR course_name IS NOT ?2 OR due_at IS NOT ?3
                                OR description IS NOT ?4 OR all_day != ?5 OR is_cancelled != ?6
                                OR timezone IS NOT ?7)",
                        params![
                            &event.title,
                            event.course_name.as_deref(),
                            event.due_at.as_deref(),
                            event.description.as_deref(),
                            event.all_day as i64,
                            effective_cancelled as i64,
                            event.timezone.as_deref(),
                            &now,
                            &now,
                            &id
                        ],
                    )
                    .map_err(|error| format!("Cannot update Canvas deadline: {error}"))?;
                if changed > 0 {
                    summary.updated += 1;
                }
                if let Some(url) = event.url.as_deref() {
                    transaction
                        .execute(
                            "INSERT INTO todo_item_state (deadline_id, source_url)
                             VALUES (?1, ?2)
                             ON CONFLICT(deadline_id) DO UPDATE SET source_url = excluded.source_url",
                            params![&id, url],
                        )
                        .map_err(|error| format!("Cannot save Canvas deadline URL: {error}"))?;
                }
            } else {
                let id = Uuid::new_v4().to_string();
                transaction
                    .execute(
                        "INSERT INTO canvas_deadlines
                            (id, canvas_uid, title, course_name, due_at, description,
                             submission_status, last_synced_at, created_at, updated_at,
                             all_day, is_cancelled, timezone)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'not_submitted', ?7, ?8, ?9, ?10, ?11, ?12)",
                        params![
                            &id,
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
                if let Some(url) = event.url.as_deref() {
                    transaction
                        .execute(
                            "INSERT INTO todo_item_state (deadline_id, source_url)
                             VALUES (?1, ?2)
                             ON CONFLICT(deadline_id) DO UPDATE SET source_url = excluded.source_url",
                            params![&id, url],
                        )
                        .map_err(|error| format!("Cannot save Canvas deadline URL: {error}"))?;
                }
                summary.inserted += 1;
            }
        }

        transaction
            .commit()
            .map_err(|error| format!("Cannot commit Canvas import: {error}"))?;
        drop(conn);
        if self.get_canvas_auto_complete().unwrap_or(false) {
            let _ = self.apply_canvas_auto_complete();
        }
        Ok(summary)
    }

    pub fn create_todo_item(&self, input: CreateTodoInput) -> Result<CanvasDeadline, String> {
        let title = input.title.trim();
        if title.is_empty() || title.chars().count() > 200 {
            return Err("ToDo title must be between 1 and 200 characters".to_string());
        }
        let course_name = input
            .course_name
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        if course_name.as_ref().is_some_and(|v| v.chars().count() > 120) {
            return Err("Category or course name must be at most 120 characters".to_string());
        }
        let description = input
            .description
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        if description.as_ref().is_some_and(|v| v.chars().count() > 2000) {
            return Err("Description must be at most 2000 characters".to_string());
        }
        let due = input
            .due_at
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(parse_canvas_instant)
            .transpose()?;
        let planned = input
            .planned_at
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(parse_canvas_instant)
            .transpose()?;
        if let Some(planned_instant) = planned {
            let due_instant = due.ok_or_else(|| {
                "Set a real deadline time before adding a planning time".to_string()
            })?;
            if planned_instant >= due_instant {
                return Err("Planning time must be earlier than the real deadline".to_string());
            }
        }
        let id = Uuid::new_v4().to_string();
        let canvas_uid = format!("manual:{id}");
        let now = Utc::now().to_rfc3339();
        let due_str = due.map(|v| v.to_rfc3339());
        let planned_str = planned.map(|v| v.to_rfc3339());
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "INSERT INTO canvas_deadlines
                (id, canvas_uid, title, course_name, due_at, description,
                 submission_status, last_synced_at, created_at, updated_at,
                 all_day, is_cancelled, timezone, due_override_at, planned_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'not_submitted', ?7, ?7, ?7, 0, 0, NULL, NULL, ?8)",
            params![
                &id,
                &canvas_uid,
                title,
                course_name.as_deref(),
                due_str.as_deref(),
                description.as_deref(),
                &now,
                planned_str.as_deref(),
            ],
        )
        .map_err(|error| format!("Cannot create ToDo item: {error}"))?;
        Ok(CanvasDeadline {
            id,
            canvas_uid,
            title: title.to_string(),
            course_name,
            due_at: due_str,
            description,
            submission_status: "not_submitted".to_string(),
            all_day: false,
            cancelled: false,
            timezone: None,
            due_override_at: None,
            planned_at: planned_str,
            last_synced_at: now,
            removed: false,
            auto_completed: false,
            is_manual: true,
            url: None,
        })
    }

    pub fn set_todo_removed(&self, deadline_id: &str, removed: bool) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|error| format!("Cannot start ToDo update: {error}"))?;
        let now = Utc::now().to_rfc3339();
        let changed = tx
            .execute(
                "UPDATE canvas_deadlines SET is_cancelled = ?1, updated_at = ?2 WHERE id = ?3",
                params![removed as i64, &now, deadline_id],
            )
            .map_err(|error| format!("Cannot update ToDo removed state: {error}"))?;
        if changed == 0 {
            return Err("ToDo item not found".to_string());
        }
        tx.execute(
            "INSERT INTO todo_item_state (deadline_id, removed, removed_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(deadline_id) DO UPDATE SET
                 removed = excluded.removed,
                 removed_at = excluded.removed_at",
            params![
                deadline_id,
                removed as i64,
                if removed { Some(now.as_str()) } else { None }
            ],
        )
        .map_err(|error| format!("Cannot persist ToDo removed state: {error}"))?;
        tx.commit()
            .map_err(|error| format!("Cannot commit ToDo removed state: {error}"))?;
        Ok(())
    }

    pub fn delete_todo_permanently(&self, deadline_id: &str) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|error| format!("Cannot start ToDo deletion: {error}"))?;
        let uid: Option<String> = tx
            .query_row(
                "SELECT canvas_uid FROM canvas_deadlines WHERE id = ?1",
                params![deadline_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("Cannot read ToDo item: {error}"))?;
        let Some(uid) = uid else {
            return Err("ToDo item not found".to_string());
        };
        if !uid.starts_with("manual:") {
            return Err("Canvas-synced items can be removed and restored, not permanently deleted".to_string());
        }
        tx.execute("DELETE FROM canvas_deadlines WHERE id = ?1", params![deadline_id])
            .map_err(|error| format!("Cannot delete ToDo item: {error}"))?;
        record_deletion(&tx, "deadline", deadline_id, &Utc::now().to_rfc3339())?;
        tx.commit()
            .map_err(|error| format!("Cannot commit ToDo deletion: {error}"))?;
        Ok(())
    }

    pub fn get_canvas_auto_complete(&self) -> Result<bool, String> {
        Ok(self.get_setting("canvas_auto_complete")?.as_deref() == Some("true"))
    }

    pub fn set_canvas_auto_complete(&self, enabled: bool) -> Result<usize, String> {
        self.set_setting("canvas_auto_complete", if enabled { "true" } else { "false" })?;
        if enabled {
            self.apply_canvas_auto_complete()
        } else {
            Ok(0)
        }
    }

    /// Automatically mark past-due Canvas-sourced ToDo items as completed unless
    /// the user explicitly removed them or manually unchecked them.
    pub fn apply_canvas_auto_complete(&self) -> Result<usize, String> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let candidates: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT d.id, COALESCE(d.due_override_at, d.due_at)
                     FROM canvas_deadlines d
                     LEFT JOIN todo_item_state s ON s.deadline_id = d.id
                     WHERE d.canvas_uid NOT LIKE 'manual:%'
                       AND d.is_cancelled = 0
                       AND d.submission_status = 'not_submitted'
                       AND COALESCE(s.removed, 0) = 0
                       AND COALESCE(s.auto_complete_suppressed, 0) = 0
                       AND COALESCE(d.due_override_at, d.due_at) IS NOT NULL",
                )
                .map_err(|error| format!("Cannot inspect Canvas auto-complete candidates: {error}"))?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
                .map_err(|error| format!("Cannot read Canvas auto-complete candidates: {error}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("Cannot decode Canvas auto-complete candidates: {error}"))?
        };
        let to_complete: Vec<String> = candidates
            .into_iter()
            .filter_map(|(id, due_raw)| {
                parse_canvas_instant(&due_raw)
                    .ok()
                    .filter(|due| *due <= now)
                    .map(|_| id)
            })
            .collect();
        if to_complete.is_empty() {
            return Ok(0);
        }
        let tx = conn
            .transaction()
            .map_err(|error| format!("Cannot start Canvas auto-complete: {error}"))?;
        let mut updated = 0usize;
        for id in &to_complete {
            let changed = tx
                .execute(
                    "UPDATE canvas_deadlines
                     SET submission_status = 'submitted', updated_at = ?1
                     WHERE id = ?2 AND submission_status = 'not_submitted'",
                    params![&now_str, id],
                )
                .map_err(|error| format!("Cannot auto-complete Canvas item: {error}"))?;
            if changed > 0 {
                tx.execute(
                    "INSERT INTO todo_item_state (deadline_id, auto_completed, auto_complete_suppressed)
                     VALUES (?1, 1, 0)
                     ON CONFLICT(deadline_id) DO UPDATE SET
                         auto_completed = 1,
                         auto_complete_suppressed = 0",
                    params![id],
                )
                .map_err(|error| format!("Cannot record auto-complete state: {error}"))?;
                updated += 1;
            }
        }
        tx.commit()
            .map_err(|error| format!("Cannot commit Canvas auto-complete: {error}"))?;
        Ok(updated)
    }

    pub fn list_canvas_deadlines(&self, include_cancelled: bool) -> Result<Vec<CanvasDeadline>, String> {
        if self.get_canvas_auto_complete().unwrap_or(false) {
            let _ = self.apply_canvas_auto_complete();
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT d.id, d.canvas_uid, d.title, d.course_name, d.due_at, d.description,
                        d.submission_status, d.all_day, d.is_cancelled, d.timezone, d.last_synced_at,
                        d.due_override_at, d.planned_at,
                        COALESCE(s.removed, 0), COALESCE(s.auto_completed, 0), s.source_url
                 FROM canvas_deadlines d
                 LEFT JOIN todo_item_state s ON s.deadline_id = d.id
                 WHERE (?1 = 1 OR (d.is_cancelled = 0 AND COALESCE(s.removed, 0) = 0))
                 ORDER BY COALESCE(d.due_override_at, d.due_at) IS NULL,
                          COALESCE(d.due_override_at, d.due_at) ASC, d.title ASC",
            )
            .map_err(|error| format!("Cannot prepare Canvas deadline list: {error}"))?;
        statement
            .query_map(params![include_cancelled as i64], |row| {
                let canvas_uid: String = row.get(1)?;
                let is_manual = canvas_uid.starts_with("manual:");
                Ok(CanvasDeadline {
                    id: row.get(0)?,
                    canvas_uid,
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
                    removed: row.get::<_, i64>(13)? != 0,
                    auto_completed: row.get::<_, i64>(14)? != 0,
                    is_manual,
                    url: row.get(15)?,
                })
            })
            .map_err(|error| format!("Cannot read Canvas deadlines: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode Canvas deadlines: {error}"))
    }

    pub fn has_canvas_deadline_url(&self, url: &str) -> Result<bool, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let exists: i64 = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM todo_item_state WHERE source_url = ?1)",
                params![url],
                |row| row.get(0),
            )
            .map_err(|error| format!("Cannot verify Canvas URL: {error}"))?;
        Ok(exists != 0)
    }

    pub fn set_canvas_submission(&self, deadline_id: &str, submitted: bool) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|error| format!("Cannot start submission update: {error}"))?;
        let status = if submitted { "submitted" } else { "not_submitted" };
        let changed = tx
            .execute(
                "UPDATE canvas_deadlines SET submission_status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status, Utc::now().to_rfc3339(), deadline_id],
            )
            .map_err(|error| format!("Cannot update submission status: {error}"))?;
        if changed == 0 {
            return Err("Canvas deadline not found".to_string());
        }
        // If user manually unchecks an item, suppress future auto-complete for it
        // so it stays in Missed/Due until the user checks it again.
        let suppressed = if submitted { 0 } else { 1 };
        tx.execute(
            "INSERT INTO todo_item_state (deadline_id, auto_completed, auto_complete_suppressed)
             VALUES (?1, 0, ?2)
             ON CONFLICT(deadline_id) DO UPDATE SET
                 auto_completed = 0,
                 auto_complete_suppressed = excluded.auto_complete_suppressed",
            params![deadline_id, suppressed],
        )
        .map_err(|error| format!("Cannot persist submission state: {error}"))?;
        tx.commit()
            .map_err(|error| format!("Cannot commit submission status: {error}"))?;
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
}

pub(super) fn parse_canvas_instant(value: &str) -> Result<DateTime<Utc>, String> {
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

fn read_events(conn: &Connection, semester_id: Option<&str>) -> Result<Vec<CalendarEvent>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, title, start_at, end_at, all_day, event_type, completed, location,
                    description, repeat_pattern, repeat_until, course_id
             FROM calendar_events
             WHERE (?1 IS NULL OR semester_id = ?1 OR semester_id IS NULL)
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
                repeat_pattern: row.get(9)?,
                repeat_until: row.get(10)?,
                course_id: row.get(11)?,
            })
        })
        .map_err(|error| format!("Cannot read events: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode events: {error}"))
}

pub(super) struct EventValues {
    pub(super) title: String,
    pub(super) event_type: String,
    pub(super) start_at: String,
    pub(super) end_at: String,
    pub(super) all_day: bool,
    pub(super) location: Option<String>,
    pub(super) description: Option<String>,
    pub(super) repeat_pattern: Option<String>,
    pub(super) repeat_until: Option<String>,
    pub(super) course_id: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn validate_event_values(
    title: &str,
    event_type: &str,
    start_at: &str,
    end_at: &str,
    all_day: bool,
    location: Option<&str>,
    description: Option<&str>,
    repeat_pattern: Option<&str>,
    repeat_until: Option<&str>,
    course_id: Option<&str>,
) -> Result<EventValues, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Event title is required".to_string());
    }
    if title.chars().count() > 200 {
        return Err("Event title must be 200 characters or fewer".to_string());
    }
    let event_type = match event_type.trim() {
        "course" | "personal" | "deadline" | "exam" | "activity" => event_type.trim().to_string(),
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
    let repeat_pattern = match repeat_pattern.map(str::trim).filter(|v| !v.is_empty()) {
        None | Some("none") => None,
        Some("weekly") => Some("weekly".to_string()),
        Some("odd") => Some("odd".to_string()),
        Some("even") => Some("even".to_string()),
        Some(_) => return Err("Unsupported repeat pattern".to_string()),
    };
    let repeat_until = match repeat_until.map(str::trim).filter(|v| !v.is_empty()) {
        None => None,
        Some(value) => {
            let parsed = NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .map_err(|_| "Repeat end date must use YYYY-MM-DD".to_string())?;
            Some(parsed.format("%Y-%m-%d").to_string())
        }
    };
    let course_id = course_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok(EventValues {
        title,
        event_type,
        start_at: start.to_rfc3339(),
        end_at: end.to_rfc3339(),
        all_day,
        location,
        description,
        repeat_pattern,
        repeat_until,
        course_id,
    })
}
