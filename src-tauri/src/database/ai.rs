use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::events::validate_event_values;
use super::Database;
use crate::models::{
    ActivitySuggestion, AiCleanupSummary, AiRun, CreateEventInput, SyncAiResult,
};

impl Database {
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
            tx.execute("INSERT INTO semester_dates (id, semester_id, kind, start_date, end_date, title, notes, created_at, updated_at, weekday) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?9)",
                params![id, semester_id, kind, entry.start_date, entry.end_date, title.trim(), notes, now, entry.weekday])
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

    pub fn get_ai_classification(
        &self,
        source_kind: &str,
        source_ref: &str,
    ) -> Result<Option<crate::models::AiClassification>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.query_row(
            "SELECT id, source_kind, importance, reason_zh, reason_en, created_at, source_ref
             FROM ai_classifications
             WHERE source_kind = ?1 AND source_ref = ?2
             ORDER BY created_at DESC LIMIT 1",
            params![source_kind, source_ref],
            |r| {
                Ok(crate::models::AiClassification {
                    id: r.get(0)?,
                    source_kind: r.get(1)?,
                    importance: r.get(2)?,
                    reason_zh: r.get(3)?,
                    reason_en: r.get(4)?,
                    created_at: r.get(5)?,
                    source_ref: r.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("Cannot read AI classification: {error}"))
    }

    pub fn get_ai_analysis_cache(
        &self,
        purpose: &str,
        content_hash: &str,
    ) -> Result<Option<String>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.query_row(
            "SELECT result_json FROM ai_analysis_cache WHERE purpose = ?1 AND content_hash = ?2",
            params![purpose, content_hash],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("Cannot read AI analysis cache: {error}"))
    }

    pub fn put_ai_analysis_cache(
        &self,
        purpose: &str,
        content_hash: &str,
        result_json: &str,
    ) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "INSERT INTO ai_analysis_cache (purpose, content_hash, result_json, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(purpose, content_hash) DO UPDATE SET
                 result_json = excluded.result_json,
                 created_at = excluded.created_at",
            params![purpose, content_hash, result_json, Utc::now().to_rfc3339()],
        )
        .map_err(|error| format!("Cannot store AI analysis cache: {error}"))?;
        Ok(())
    }

    pub fn list_analyzed_email_uids(&self) -> Result<Vec<String>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT uid FROM (
                     SELECT content_hash AS uid, created_at FROM ai_analysis_cache
                     WHERE purpose = 'email_extract'
                     UNION
                     SELECT source_ref AS uid, created_at FROM ai_activity_suggestions
                     WHERE source_kind = 'email' AND source_ref IS NOT NULL AND source_ref != ''
                 )
                 GROUP BY uid
                 ORDER BY MAX(created_at) DESC LIMIT 500",
            )
            .map_err(|error| format!("Cannot prepare analyzed email list: {error}"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| format!("Cannot read analyzed email list: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode analyzed email list: {error}"))
    }

    pub fn list_activity_suggestions_by_source(
        &self,
        source_kind: &str,
        source_ref: &str,
    ) -> Result<Vec<ActivitySuggestion>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, source_kind, source_ref, title, description, location, start_at, end_at,
                        confidence, status, created_at, reviewed_at, event_id, bilingual_json
                 FROM ai_activity_suggestions
                 WHERE source_kind = ?1 AND source_ref = ?2
                 ORDER BY created_at DESC",
            )
            .map_err(|error| format!("Cannot prepare source suggestions: {error}"))?;
        let rows = stmt
            .query_map(params![source_kind, source_ref], map_activity_suggestion)
            .map_err(|error| format!("Cannot read source suggestions: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Cannot decode source suggestions: {error}"))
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
        let requested_type = if input.event_type.trim().is_empty() {
            "activity"
        } else {
            input.event_type.trim()
        };
        let values = validate_event_values(
            &input.title,
            requested_type,
            &input.start_at,
            &input.end_at,
            input.all_day,
            input.location.as_deref(),
            input.description.as_deref(),
            input.repeat_pattern.as_deref(),
            input.repeat_until.as_deref(),
            input.course_id.as_deref(),
        )?;
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable")?;
        let tx = conn.transaction().map_err(|e| format!("Cannot start AI review: {e}"))?;
        let status: Option<String> = tx.query_row("SELECT status FROM ai_activity_suggestions WHERE id=?1", params![suggestion_id], |r| r.get(0)).optional().map_err(|e| format!("Cannot read AI review: {e}"))?;
        if status.as_deref() != Some("pending") { return Err("AI suggestion is missing or already reviewed".into()); }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO calendar_events (id,semester_id,title,description,location,start_at,end_at,all_day,event_type,completed,source,repeat_pattern,repeat_until,course_id,created_at,updated_at) VALUES (?1,NULL,?2,?3,?4,?5,?6,?7,?8,0,'local',?9,?10,?11,?12,?12)",
            params![
                id,
                values.title,
                values.description,
                values.location,
                values.start_at,
                values.end_at,
                values.all_day as i64,
                values.event_type,
                values.repeat_pattern,
                values.repeat_until,
                values.course_id,
                now
            ],
        ).map_err(|e| format!("Cannot create AI event: {e}"))?;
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
        let _ = conn.execute(
            "DELETE FROM ai_analysis_cache WHERE created_at < ?1",
            params![cutoff],
        );
        Ok(AiCleanupSummary {
            deleted_suggestions,
            deleted_runs,
        })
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

pub(super) fn validate_sync_ai_result(item: &SyncAiResult) -> Result<(), String> {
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

pub(super) fn read_local_ai_results(conn: &Connection) -> Result<Vec<SyncAiResult>, String> {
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
