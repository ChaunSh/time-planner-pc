use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use super::ai::{read_local_ai_results, validate_sync_ai_result};
use super::migrations::current_schema_version;
use super::semesters::read_semesters;
use super::Database;
#[cfg(any(target_os = "android", test))]
use crate::models::LanPeerRecord;
use crate::models::{
    LanPeer, ScheduleException, SemesterDate, SyncBundle, SyncCourse, SyncDeadline,
    SyncDeletion, SyncEvent, SyncMergeSummary, SyncSession,
};

impl Database {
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

    #[cfg(any(target_os = "android", test))]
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

    #[cfg(any(target_os = "android", test))]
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

    #[cfg(any(target_os = "android", test))]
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

    #[cfg(any(target_os = "android", test))]
    pub fn update_lan_peer_endpoint(
        &self,
        peer_id: &str,
        address: &str,
        port: i64,
    ) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "UPDATE lan_peers SET address = ?1, port = ?2 WHERE id = ?3",
            params![address, port, peer_id],
        )
        .map_err(|error| format!("Cannot update LAN peer endpoint: {error}"))?;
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
        let schema_version = current_schema_version(&conn)?;

        let (
            semesters,
            courses,
            events,
            canvas_deadlines,
            schedule_exceptions,
            semester_dates,
            mut deletions,
            ai_results,
        ) = if let Some(since) = since {
            let changes = read_latest_sync_changes(&conn, since)?;
            if changes.is_empty() {
                return Ok((
                    revision,
                    SyncBundle {
                        schema_version,
                        generated_at,
                        semesters: Vec::new(),
                        courses: Vec::new(),
                        events: Vec::new(),
                        canvas_deadlines: Vec::new(),
                        schedule_exceptions: Vec::new(),
                        semester_dates: Vec::new(),
                        deletions: Vec::new(),
                        ai_results: Vec::new(),
                    },
                ));
            }
            let mut deletions = Vec::new();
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
            let semesters = match keep.get("semester") {
                Some(ids) => {
                    let mut rows = read_semesters(&conn)?;
                    rows.retain(|item| ids.contains(&item.id));
                    rows
                }
                None => Vec::new(),
            };
            let courses = match keep.get("course") {
                Some(ids) => {
                    let mut rows = read_sync_courses(&conn)?;
                    rows.retain(|item| ids.contains(&item.id));
                    rows
                }
                None => Vec::new(),
            };
            let events = match keep.get("event") {
                Some(ids) => {
                    let mut rows = read_sync_events(&conn)?;
                    rows.retain(|item| ids.contains(&item.id));
                    rows
                }
                None => Vec::new(),
            };
            let canvas_deadlines = match keep.get("deadline") {
                Some(ids) => {
                    let mut rows = read_sync_deadlines(&conn)?;
                    rows.retain(|item| ids.contains(&item.id));
                    rows
                }
                None => Vec::new(),
            };
            let schedule_exceptions = match keep.get("schedule_exception") {
                Some(ids) => {
                    let mut rows = read_sync_schedule_exceptions(&conn)?;
                    rows.retain(|item| ids.contains(&item.id));
                    rows
                }
                None => Vec::new(),
            };
            let semester_dates = match keep.get("semester_date") {
                Some(ids) => {
                    let mut rows = read_sync_semester_dates(&conn)?;
                    rows.retain(|item| ids.contains(&item.id));
                    rows
                }
                None => Vec::new(),
            };
            let ai_results = if cfg!(target_os = "windows") {
                match keep.get("ai_result") {
                    Some(ids) => {
                        let mut rows = read_local_ai_results(&conn)?;
                        rows.retain(|item| ids.contains(&item.id));
                        rows
                    }
                    None => Vec::new(),
                }
            } else {
                Vec::new()
            };
            (
                semesters,
                courses,
                events,
                canvas_deadlines,
                schedule_exceptions,
                semester_dates,
                deletions,
                ai_results,
            )
        } else {
            (
                read_semesters(&conn)?,
                read_sync_courses(&conn)?,
                read_sync_events(&conn)?,
                read_sync_deadlines(&conn)?,
                read_sync_schedule_exceptions(&conn)?,
                read_sync_semester_dates(&conn)?,
                read_sync_deletions(&conn)?,
                if cfg!(target_os = "windows") {
                    read_local_ai_results(&conn)?
                } else {
                    Vec::new()
                },
            )
        };

        let mut seen_deletions = HashSet::new();
        deletions.retain(|item| {
            seen_deletions.insert((item.entity_type.clone(), item.entity_id.clone()))
        });

        Ok((
            revision,
            SyncBundle {
                schema_version,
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

        let semesters = if ids.semesters.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_semesters(&conn)?;
            rows.retain(|item| ids.semesters.contains(&item.id));
            let found: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.semesters {
                if !found.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "semester".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

        let courses = if ids.courses.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_sync_courses(&conn)?;
            rows.retain(|item| ids.courses.contains(&item.id));
            let found: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.courses {
                if !found.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "course".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

        let events = if ids.events.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_sync_events(&conn)?;
            rows.retain(|item| ids.events.contains(&item.id));
            let found: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.events {
                if !found.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "event".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

        let canvas_deadlines = if ids.deadlines.is_empty() && ids.deadline_uids.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_sync_deadlines(&conn)?;
            rows.retain(|item| {
                ids.deadlines.contains(&item.id) || ids.deadline_uids.contains(&item.canvas_uid)
            });
            let found_ids: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.deadlines {
                if !found_ids.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "deadline".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

        let schedule_exceptions = if ids.exceptions.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_sync_schedule_exceptions(&conn)?;
            rows.retain(|item| ids.exceptions.contains(&item.id));
            let found: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.exceptions {
                if !found.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "schedule_exception".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

        let semester_dates = if ids.semester_dates.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_sync_semester_dates(&conn)?;
            rows.retain(|item| ids.semester_dates.contains(&item.id));
            let found: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.semester_dates {
                if !found.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "semester_date".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

        let ai_results = if ids.ai_results.is_empty() {
            Vec::new()
        } else {
            let mut rows = read_local_ai_results(&conn)?;
            rows.retain(|item| ids.ai_results.contains(&item.id));
            let found: HashSet<&str> = rows.iter().map(|item| item.id.as_str()).collect();
            for id in &ids.ai_results {
                if !found.contains(id.as_str()) {
                    deletions.push(SyncDeletion {
                        entity_type: "ai_result".to_string(),
                        entity_id: id.clone(),
                        deleted_at: now.clone(),
                    });
                }
            }
            rows
        };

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
    #[cfg(any(target_os = "android", test))]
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
                         event_type, completed, source, repeat_pattern, repeat_until, course_id,
                         created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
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
                        repeat_pattern = excluded.repeat_pattern,
                        repeat_until = excluded.repeat_until,
                        course_id = excluded.course_id,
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
                        event.repeat_pattern,
                        event.repeat_until,
                        event.course_id,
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
                        &id,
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
            upsert_synced_todo_state(
                &transaction,
                &id,
                deadline.removed,
                deadline.auto_completed,
                deadline.auto_complete_suppressed,
                deadline.source_url.as_deref(),
            )?;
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
                        (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week, weekday)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        kind = excluded.kind,
                        start_date = excluded.start_date,
                        end_date = excluded.end_date,
                        title = excluded.title,
                        notes = excluded.notes,
                        teaching_week = excluded.teaching_week,
                        weekday = excluded.weekday,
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
                        entry.teaching_week,
                        entry.weekday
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
                         event_type, completed, source, repeat_pattern, repeat_until, course_id,
                         created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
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
                        repeat_pattern = excluded.repeat_pattern,
                        repeat_until = excluded.repeat_until,
                        course_id = excluded.course_id,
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
                        event.repeat_pattern.as_deref(),
                        event.repeat_until.as_deref(),
                        event.course_id.as_deref(),
                        &event.created_at,
                        &event.updated_at
                    ],
                )
                .map_err(|error| format!("Cannot merge synced event: {error}"))?;
            if existed { summary.updated += 1 } else { summary.inserted += 1 }
        }

        for deadline in bundle.canvas_deadlines {
            if deletion_blocks_record(&transaction, "deadline", &deadline.id, &deadline.updated_at)? {
                summary.skipped += 1;
                continue;
            }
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
                        &id,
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
            upsert_synced_todo_state(
                &transaction,
                &id,
                deadline.removed,
                deadline.auto_completed,
                deadline.auto_complete_suppressed,
                deadline.source_url.as_deref(),
            )?;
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
                        (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week, weekday)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(id) DO UPDATE SET
                        semester_id = excluded.semester_id,
                        kind = excluded.kind,
                        start_date = excluded.start_date,
                        end_date = excluded.end_date,
                        title = excluded.title,
                        notes = excluded.notes,
                        teaching_week = excluded.teaching_week,
                        weekday = excluded.weekday,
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
                        entry.teaching_week,
                        entry.weekday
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
}

pub(super) fn record_deletion(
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
        "semesters" => "SELECT updated_at FROM semesters WHERE id = ?1",
        "courses" => "SELECT updated_at FROM courses WHERE id = ?1",
        "class_sessions" => "SELECT updated_at FROM class_sessions WHERE id = ?1",
        "calendar_events" => "SELECT updated_at FROM calendar_events WHERE id = ?1",
        "canvas_deadlines" => "SELECT updated_at FROM canvas_deadlines WHERE id = ?1",
        "schedule_exceptions" => "SELECT updated_at FROM schedule_exceptions WHERE id = ?1",
        "semester_dates" => "SELECT updated_at FROM semester_dates WHERE id = ?1",
        _ => return Err("Unsupported sync entity table".to_string()),
    };
    let mut stmt = conn
        .prepare_cached(sql)
        .map_err(|error| format!("Cannot prepare local sync version read: {error}"))?;
    stmt.query_row(params![entity_id], |row| row.get(0))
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
        "deadline" => ("canvas_deadlines", "DELETE FROM canvas_deadlines WHERE id = ?1"),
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

#[cfg(any(target_os = "android", test))]
fn exists_in(
    transaction: &rusqlite::Transaction<'_>,
    table: &str,
    id: &str,
) -> Result<bool, String> {
    let sql = match table {
        "semesters" => "SELECT EXISTS(SELECT 1 FROM semesters WHERE id = ?1)",
        "courses" => "SELECT EXISTS(SELECT 1 FROM courses WHERE id = ?1)",
        "class_sessions" => "SELECT EXISTS(SELECT 1 FROM class_sessions WHERE id = ?1)",
        "calendar_events" => "SELECT EXISTS(SELECT 1 FROM calendar_events WHERE id = ?1)",
        "canvas_deadlines" => "SELECT EXISTS(SELECT 1 FROM canvas_deadlines WHERE id = ?1)",
        "schedule_exceptions" => "SELECT EXISTS(SELECT 1 FROM schedule_exceptions WHERE id = ?1)",
        "semester_dates" => "SELECT EXISTS(SELECT 1 FROM semester_dates WHERE id = ?1)",
        "synced_ai_results" => "SELECT EXISTS(SELECT 1 FROM synced_ai_results WHERE id = ?1)",
        _ => return Err(format!("Unsupported table {table}")),
    };
    let mut stmt = transaction
        .prepare_cached(sql)
        .map_err(|error| format!("Cannot prepare existence check for {table}: {error}"))?;
    let exists: i64 = stmt
        .query_row(params![id], |row| row.get(0))
        .map_err(|error| format!("Cannot check {table}: {error}"))?;
    Ok(exists != 0)
}

/// Authoritative deletions are unconditional: the Windows authority has already
/// decided that the entity no longer exists. Descendant protection belongs only
/// to the accepting merge on the authority, not to client application.
#[cfg(any(target_os = "android", test))]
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
                    event_type, completed, source, repeat_pattern, repeat_until, course_id,
                    created_at, updated_at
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
                repeat_pattern: row.get(11)?,
                repeat_until: row.get(12)?,
                course_id: row.get(13)?,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
            })
        })
        .map_err(|error| format!("Cannot read sync events: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot decode sync events: {error}"))
}

fn upsert_synced_todo_state(
    transaction: &rusqlite::Transaction<'_>,
    deadline_id: &str,
    removed: bool,
    auto_completed: bool,
    auto_complete_suppressed: bool,
    source_url: Option<&str>,
) -> Result<(), String> {
    if !removed && !auto_completed && !auto_complete_suppressed && source_url.is_none() {
        transaction
            .execute(
                "UPDATE todo_item_state
                 SET removed = 0, removed_at = NULL, auto_completed = 0, auto_complete_suppressed = 0
                 WHERE deadline_id = ?1",
                params![deadline_id],
            )
            .map_err(|error| format!("Cannot clear synced ToDo state: {error}"))?;
        return Ok(());
    }
    let removed_at = if removed {
        Some(Utc::now().to_rfc3339())
    } else {
        None
    };
    transaction
        .execute(
            "INSERT INTO todo_item_state
                (deadline_id, removed, removed_at, auto_completed, auto_complete_suppressed, source_url)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(deadline_id) DO UPDATE SET
                removed = excluded.removed,
                removed_at = CASE WHEN excluded.removed = 1 THEN COALESCE(todo_item_state.removed_at, excluded.removed_at) ELSE NULL END,
                auto_completed = excluded.auto_completed,
                auto_complete_suppressed = excluded.auto_complete_suppressed,
                source_url = COALESCE(excluded.source_url, todo_item_state.source_url)",
            params![
                deadline_id,
                removed as i64,
                removed_at,
                auto_completed as i64,
                auto_complete_suppressed as i64,
                source_url,
            ],
        )
        .map_err(|error| format!("Cannot sync ToDo state: {error}"))?;
    Ok(())
}

fn read_sync_deadlines(conn: &Connection) -> Result<Vec<SyncDeadline>, String> {
    let mut statement = conn
        .prepare(
            "SELECT d.id, d.canvas_uid, d.title, d.course_name, d.due_at, d.description,
                    d.submission_status, d.last_synced_at, d.created_at, d.updated_at,
                    d.all_day, d.is_cancelled, d.timezone, d.due_override_at, d.planned_at,
                    COALESCE(s.removed, 0), COALESCE(s.auto_completed, 0),
                    COALESCE(s.auto_complete_suppressed, 0), s.source_url
             FROM canvas_deadlines d
             LEFT JOIN todo_item_state s ON s.deadline_id = d.id
             ORDER BY d.due_at ASC",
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
                removed: row.get::<_, i64>(15)? != 0,
                auto_completed: row.get::<_, i64>(16)? != 0,
                auto_complete_suppressed: row.get::<_, i64>(17)? != 0,
                source_url: row.get(18)?,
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
            "SELECT id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, teaching_week, weekday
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
                weekday: row.get(10)?,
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
