use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{NaiveDate, NaiveTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::sync::record_deletion;
use super::Database;
use crate::models::{
    ClassSession, Course, CourseSessionInput, CourseWriteInput, CreateCourseInput,
    CreateScheduleExceptionInput, ImportSummary, ScheduleException, UpdateCourseInput,
};
use crate::services::sis::SisCourse;

impl Database {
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

pub(super) fn validate_teaching_weeks(value: Option<&str>) -> Result<String, String> {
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
        .prepare_cached(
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

    if courses.is_empty() {
        return Ok(courses);
    }

    let index_by_course: HashMap<String, usize> = courses
        .iter()
        .enumerate()
        .map(|(index, course)| (course.id.clone(), index))
        .collect();

    let mut session_statement = conn
        .prepare_cached(
            "SELECT s.id, s.course_id, s.weekday, s.start_time, s.end_time, s.classroom,
                    s.first_date, s.last_date, s.teaching_weeks
             FROM class_sessions s
             INNER JOIN courses c ON c.id = s.course_id
             WHERE c.semester_id = ?1
             ORDER BY s.weekday ASC, s.start_time ASC",
        )
        .map_err(|error| format!("Cannot prepare class session list: {error}"))?;

    let sessions = session_statement
        .query_map([semester_id], |row| {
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
        .map_err(|error| format!("Cannot read class sessions: {error}"))?;

    for session in sessions {
        let session = session.map_err(|error| format!("Cannot decode class sessions: {error}"))?;
        if let Some(&course_index) = index_by_course.get(&session.course_id) {
            courses[course_index].sessions.push(session);
        }
    }

    Ok(courses)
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
