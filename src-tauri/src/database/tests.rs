use std::sync::Mutex;

use rusqlite::{params, Connection};

use super::courses::validate_teaching_weeks;
use super::migrations::{current_schema_version, ensure_indexes, migrate, MIGRATIONS};
use super::sync::SyncEchoIds;
use super::Database;
use crate::models::*;


fn test_database() -> Database {
    let mut conn = Connection::open_in_memory().expect("open in-memory database");
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .expect("configure in-memory database");
    migrate(&mut conn).expect("run migrations");
    ensure_indexes(&conn).expect("create indexes");
    Database {
        conn: Mutex::new(conn),
    }
}

#[test]
fn canvas_unchanged_refresh_does_not_advance_sync_revision() {
    let database = test_database();
    let ics = include_str!("../../tests/fixtures/canvas/valid.ics");
    let first = database.import_canvas_ics(ics).expect("initial import");
    assert_eq!(first.inserted, 2);
    let rev_after_first = database.sync_revision().expect("revision");
    let second = database.import_canvas_ics(ics).expect("no-op refresh");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.updated, 0);
    assert_eq!(database.sync_revision().expect("revision"), rev_after_first);
}

#[test]
fn pdf_review_is_durable_and_exactly_once() {
    use crate::services::ai_types::{BilingualText, PdfAcademicDate, PdfDraft};
    let db = test_database();
    let semester = db.create_semester(CreateSemesterInput { name: "Fall".into(), academic_year: "2026".into(), start_date: "2026-09-01".into(), end_date: "2026-12-31".into() }).unwrap();
    let draft = PdfDraft { id: "draft-one".into(), source_name: "calendar.pdf".into(), data: PdfAcademicDate {
        kind: "holiday".into(), start_date: "2026-10-01".into(), end_date: "2026-10-02".into(), page: 2, week_number: None, weekday: None,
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
        kind: "semester_start".into(), start_date: "2026-09-08".into(), end_date: "2026-09-08".into(), page: 1, week_number: None, weekday: None,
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
        kind: "teaching_week".into(), start_date: "2026-09-08".into(), end_date: "2026-09-14".into(), page: 1, week_number: Some(5), weekday: None,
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
            ..Default::default()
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
            weekday: None,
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
            weekday: None,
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
        weekday: None,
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
        all_day: false, event_type: "personal".into(), ..Default::default()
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
        all_day: false, event_type: "personal".into(), ..Default::default()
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
            event_type: "personal".into(), ..Default::default()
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
        ..Default::default()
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
        event_type: "personal".to_string(), ..Default::default()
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
        event_type: "personal".into(), ..Default::default()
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
            ..Default::default()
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
            weekday: None,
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
    let event = || CreateEventInput { semester_id:None,title:"编辑会议".into(),description:None,location:None,start_at:"2026-09-01T09:00:00+08:00".into(),end_at:"2026-09-01T10:00:00+08:00".into(),all_day:false,event_type:"personal".into(),..Default::default() };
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
            ..Default::default()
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
            ..Default::default()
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

    let semester_id_for_check = semester.id.clone();
    let invalid = database.create_event(CreateEventInput {
        semester_id: Some(semester.id),
        title: "Bad".to_string(),
        description: None,
        location: None,
        start_at: "2026-09-10T10:00:00+08:00".to_string(),
        end_at: "2026-09-10T09:00:00+08:00".to_string(),
        all_day: false,
        event_type: "personal".to_string(),
        ..Default::default()
    });
    assert!(invalid.is_err());

    // Global events (such as accepted mail suggestions with semester_id = None)
    // must appear when listing events for an active semester.
    let mail_activity = database
        .create_event(CreateEventInput {
            semester_id: None,
            title: "Campus Seminar".to_string(),
            description: Some("From email".to_string()),
            location: Some("LT-A".to_string()),
            start_at: "2026-09-12T15:00:00+08:00".to_string(),
            end_at: "2026-09-12T16:30:00+08:00".to_string(),
            all_day: false,
            event_type: "activity".to_string(),
            repeat_pattern: Some("weekly".to_string()),
            repeat_until: Some("2026-12-01".to_string()),
            course_id: None,
        })
        .expect("create recurring activity");
    assert_eq!(mail_activity.repeat_pattern.as_deref(), Some("weekly"));
    let listed = database
        .list_events(Some(&semester_id_for_check))
        .expect("list events with semester filter");
    assert!(listed.iter().any(|item| item.id == mail_activity.id));
}

#[test]
fn canvas_import_preserves_submission_and_handles_cancellation() {
    let database = test_database();
    let first = database
        .import_canvas_ics(include_str!("../../tests/fixtures/canvas/valid.ics"))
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
        .import_canvas_ics(include_str!("../../tests/fixtures/canvas/duplicates_cancelled.ics"))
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
        .import_canvas_ics(include_str!("../../tests/fixtures/canvas/valid.ics"))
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
    let changed = include_str!("../../tests/fixtures/canvas/valid.ics")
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

#[test]
fn ai_analysis_cache_deduplicates_and_respects_retention_without_syncing() {
    let database = test_database();
    assert_eq!(
        database
            .get_ai_analysis_cache("academic_pdf", "deadbeef")
            .expect("cache miss"),
        None
    );

    database
        .put_ai_analysis_cache("academic_pdf", "deadbeef", r#"{"dates":[]}"#)
        .expect("store pdf cache");
    assert_eq!(
        database
            .get_ai_analysis_cache("academic_pdf", "deadbeef")
            .expect("cache hit")
            .as_deref(),
        Some(r#"{"dates":[]}"#)
    );

    database
        .put_ai_analysis_cache("email_extract", "uid-1", r#"{"runId":"r1"}"#)
        .expect("store email cache");
    let uids = database
        .list_analyzed_email_uids()
        .expect("list analyzed email uids");
    assert_eq!(uids, vec!["uid-1".to_string()]);

    // Historical email suggestions created before ai_analysis_cache existed
    // should also be recognized as analyzed.
    database
        .insert_ai_result(
            &AiRun {
                id: "run-hist-1".to_string(),
                provider: "openai-compatible".to_string(),
                model: "gpt-4o-mini".to_string(),
                purpose: "activity_extraction".to_string(),
                prompt_sha256: "abc".to_string(),
                response_sha256: Some("def".to_string()),
                status: "success".to_string(),
                error_code: None,
                created_at: "2026-09-01T00:00:00Z".to_string(),
            },
            &[ActivitySuggestion {
                id: "sug-hist-1".to_string(),
                source_kind: "email".to_string(),
                source_ref: Some("uid-legacy".to_string()),
                title: "Legacy seminar".to_string(),
                description: None,
                location: None,
                start_at: "2026-09-02T09:00:00+08:00".to_string(),
                end_at: "2026-09-02T10:00:00+08:00".to_string(),
                confidence: 0.9,
                status: "pending".to_string(),
                created_at: "2026-09-01T00:00:00Z".to_string(),
                reviewed_at: None,
                event_id: None,
                bilingual_json: None,
            }],
        )
        .expect("insert legacy suggestion");
    let uids_with_legacy = database
        .list_analyzed_email_uids()
        .expect("list analyzed uids with legacy");
    assert!(uids_with_legacy.contains(&"uid-1".to_string()));
    assert!(uids_with_legacy.contains(&"uid-legacy".to_string()));
    assert_eq!(
        database
            .list_activity_suggestions_by_source("email", "uid-legacy")
            .expect("list by source")
            .len(),
        1
    );

    // Confirm schema version stays at 19 for Android LAN sync compatibility.
    assert_eq!(database.schema_version().expect("schema version"), 19);

    // Backdate one cache entry and verify cleanup_ai_data purges expired entries.
    {
        let conn = database.conn.lock().expect("lock");
        conn.execute(
            "UPDATE ai_analysis_cache SET created_at = '2020-01-01T00:00:00+00:00'
             WHERE purpose = 'academic_pdf' AND content_hash = 'deadbeef'",
            [],
        )
        .expect("backdate cache");
    }
    database.cleanup_ai_data(30).expect("cleanup ai data");
    assert_eq!(
        database
            .get_ai_analysis_cache("academic_pdf", "deadbeef")
            .expect("expired entry removed"),
        None
    );
    assert!(database
        .get_ai_analysis_cache("email_extract", "uid-1")
        .expect("fresh entry retained")
        .is_some());
}

#[test]
fn todo_manual_creation_remove_restore_and_canvas_auto_complete() {
    let database = test_database();
    let created = database
        .create_todo_item(crate::models::CreateTodoInput {
            title: "Finish lab report".to_string(),
            course_name: Some("CS 201".to_string()),
            due_at: Some("2020-01-02T12:00:00+08:00".to_string()),
            planned_at: Some("2020-01-01T12:00:00+08:00".to_string()),
            description: Some("Draft sections 1-3".to_string()),
        })
        .expect("create manual todo");
    assert!(created.is_manual);
    assert!(!created.removed);

    // Import Canvas deadlines including a past-due item.
    let past_ics = include_str!("../../tests/fixtures/canvas/valid.ics")
        .replace("20260910T155900Z", "20200105T155900Z");
    database.import_canvas_ics(&past_ics).expect("import canvas");

    // Enable auto-complete for Canvas items: past-due Canvas item becomes
    // submitted + auto_completed, while past-due manual ToDo stays untouched.
    let count = database.set_canvas_auto_complete(true).expect("enable auto-complete");
    assert!(count >= 1);
    let listed = database.list_canvas_deadlines(false).expect("list active");
    let manual = listed.iter().find(|item| item.id == created.id).expect("manual todo");
    assert_eq!(manual.submission_status, "not_submitted");
    assert!(!manual.auto_completed);

    let canvas_past = listed
        .iter()
        .find(|item| item.canvas_uid == "assignment-1@canvas")
        .expect("past canvas item");
    assert_eq!(canvas_past.submission_status, "submitted");
    assert!(canvas_past.auto_completed);

    // User manually unchecks the auto-completed Canvas item -> stays unchecked even on reload.
    database
        .set_canvas_submission(&canvas_past.id, false)
        .expect("manual uncheck");
    let after_uncheck = database.list_canvas_deadlines(false).expect("list after uncheck");
    let canvas_unchecked = after_uncheck
        .iter()
        .find(|item| item.id == canvas_past.id)
        .expect("unchecked canvas");
    assert_eq!(canvas_unchecked.submission_status, "not_submitted");
    assert!(!canvas_unchecked.auto_completed);

    // Remove the Canvas item and verify it stays removed across Canvas feed re-import.
    database
        .set_todo_removed(&canvas_past.id, true)
        .expect("remove canvas item");
    assert!(!database
        .list_canvas_deadlines(false)
        .expect("active list excludes removed")
        .iter()
        .any(|item| item.id == canvas_past.id));
    database.import_canvas_ics(&past_ics).expect("re-import canvas");
    assert!(!database
        .list_canvas_deadlines(false)
        .expect("still removed after re-import")
        .iter()
        .any(|item| item.id == canvas_past.id));

    // Restore brings it back with submission status preserved.
    database
        .set_todo_removed(&canvas_past.id, false)
        .expect("restore canvas item");
    let restored = database
        .list_canvas_deadlines(false)
        .expect("list restored")
        .into_iter()
        .find(|item| item.id == canvas_past.id)
        .expect("restored item");
    assert!(!restored.removed);
    assert_eq!(restored.submission_status, "not_submitted");
}

#[test]
fn canvas_ics_url_is_persisted_and_verified_without_bumping_schema() {
    let database = test_database();
    let url = "https://canvas.example.edu/courses/42/assignments/108";
    let ics = format!(
        "BEGIN:VCALENDAR\r\n\
BEGIN:VEVENT\r\n\
UID:assignment-url-1@canvas\r\n\
SUMMARY:Lab Report\r\n\
DTSTART:20261110T160000Z\r\n\
URL;VALUE=URI:{url}\r\n\
END:VEVENT\r\n\
END:VCALENDAR"
    );
    database.import_canvas_ics(&ics).expect("import canvas with url");
    let items = database.list_canvas_deadlines(false).expect("list deadlines");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].url.as_deref(), Some(url));
    assert!(database.has_canvas_deadline_url(url).expect("check stored url"));
    assert!(!database
        .has_canvas_deadline_url("https://evil.example.com/phish")
        .expect("reject unknown url"));
}

#[test]
fn multi_android_devices_converge_with_todo_state_and_deletions() {
    let authority = test_database();
    let android_a = test_database();
    let android_b = test_database();

    // Authority imports a Canvas assignment with a URL and creates a semester.
    let url = "https://canvas.example.edu/courses/101/assignments/7";
    let ics = format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:canvas-multi-1@canvas\r\nSUMMARY:HW 1\r\nDTSTART:20261220T160000Z\r\nURL;VALUE=URI:{url}\r\nEND:VEVENT\r\nEND:VCALENDAR"
    );
    authority.import_canvas_ics(&ics).expect("authority import canvas");

    // Both Android A and Android B perform initial sync from authority.
    let (rev_init, full_bundle) = authority.export_authoritative_bundle(None).expect("export initial");
    android_a.apply_authoritative_bundle(full_bundle.clone(), true).expect("a initial apply");
    android_b.apply_authoritative_bundle(full_bundle, true).expect("b initial apply");

    let mut a_auth_cursor = rev_init;
    let mut b_auth_cursor = rev_init;
    let mut a_sent_cursor = android_a.sync_revision().expect("a rev");
    let mut b_sent_cursor = android_b.sync_revision().expect("b rev");

    // Verify Canvas URL synced to both Android devices.
    assert!(android_a.has_canvas_deadline_url(url).expect("a has url"));
    assert!(android_b.has_canvas_deadline_url(url).expect("b has url"));

    // Android A creates a personal To Do; Android B removes the Canvas item.
    let manual_a = android_a
        .create_todo_item(CreateTodoInput {
            title: "Buy lab notebook".to_string(),
            course_name: Some("PHYS 101".to_string()),
            due_at: Some("2026-12-22T10:00:00+08:00".to_string()),
            planned_at: None,
            description: None,
        })
        .expect("a create todo");
    let canvas_id_b = android_b
        .list_canvas_deadlines(true)
        .expect("b list")
        .into_iter()
        .find(|d| d.canvas_uid == "canvas-multi-1@canvas")
        .expect("b canvas item")
        .id;
    android_b.set_todo_removed(&canvas_id_b, true).expect("b remove canvas item");

    // Android A syncs with authority.
    let (_, a_up) = android_a.export_authoritative_bundle(Some(a_sent_cursor)).expect("a up");
    authority.merge_sync_bundle(a_up).expect("auth merge a");
    let (rev_after_a, a_down) = authority.export_authoritative_bundle(Some(a_auth_cursor)).expect("auth down a");
    android_a.apply_authoritative_bundle(a_down, false).expect("a apply");
    a_auth_cursor = rev_after_a;
    a_sent_cursor = android_a.sync_revision().expect("a sent rev");

    // Android B syncs with authority (gets A's personal To Do and uploads B's removal).
    let (_, b_up) = android_b.export_authoritative_bundle(Some(b_sent_cursor)).expect("b up");
    authority.merge_sync_bundle(b_up).expect("auth merge b");
    let (rev_after_b, b_down) = authority.export_authoritative_bundle(Some(b_auth_cursor)).expect("auth down b");
    android_b.apply_authoritative_bundle(b_down, false).expect("b apply");
    b_auth_cursor = rev_after_b;
    b_sent_cursor = android_b.sync_revision().expect("b sent rev");

    // Android B permanently deletes A's personal To Do and syncs.
    android_b.delete_todo_permanently(&manual_a.id).expect("b delete manual");
    let (_, b_up_del) = android_b.export_authoritative_bundle(Some(b_sent_cursor)).expect("b up del");
    authority.merge_sync_bundle(b_up_del).expect("auth merge b del");
    let (rev_after_del, b_down_del) = authority.export_authoritative_bundle(Some(b_auth_cursor)).expect("auth down b del");
    android_b.apply_authoritative_bundle(b_down_del, false).expect("b apply del");
    let _ = rev_after_del;

    // Android A syncs again -> receives both the Canvas item removal and the permanent deletion.
    let (_, a_up_2) = android_a.export_authoritative_bundle(Some(a_sent_cursor)).expect("a up 2");
    authority.merge_sync_bundle(a_up_2).expect("auth merge a 2");
    let (_, a_down_2) = authority.export_authoritative_bundle(Some(a_auth_cursor)).expect("auth down a 2");
    android_a.apply_authoritative_bundle(a_down_2, false).expect("a apply 2");

    // All three devices must agree: manual_a is deleted, canvas item is removed and keeps its URL.
    for (label, db) in [("authority", &authority), ("android_a", &android_a), ("android_b", &android_b)] {
        let all = db.list_canvas_deadlines(true).expect(label);
        assert!(
            !all.iter().any(|item| item.id == manual_a.id),
            "{label} must have deleted manual todo"
        );
        let canvas_item = all
            .iter()
            .find(|item| item.canvas_uid == "canvas-multi-1@canvas")
            .expect("canvas item present");
        assert!(canvas_item.removed, "{label} must preserve removed state");
        assert_eq!(canvas_item.url.as_deref(), Some(url), "{label} must preserve Canvas URL");
    }

    // Verify dynamic peer endpoint update after Windows LAN IP/port change.
    android_a
        .upsert_lan_peer("win-auth", "Desktop", "fp-1", None, Some("192.168.1.10"), Some(47654), None)
        .expect("insert peer");
    android_a
        .update_lan_peer_endpoint("win-auth", "192.168.1.25", 47655)
        .expect("update peer endpoint");
    let peer = android_a.lan_peer_record("win-auth").expect("read peer").expect("peer exists");
    assert_eq!(peer.address.as_deref(), Some("192.168.1.25"));
    assert_eq!(peer.port, Some(47655));
}
