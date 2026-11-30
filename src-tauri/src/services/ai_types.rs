//! Data types for AI-assisted academic-calendar review.
//!
//! These types are shared with the database layer so Android can open the same
//! schema and read structured results. They contain no AI client, prompt or
//! network code; the Windows-only AI engine lives in `services::ai`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PdfAcademicDate {
    pub kind: String,
    pub start_date: String,
    pub end_date: String,
    pub title: BilingualText,
    pub description: BilingualText,
    pub page: u32,
    #[serde(default)]
    pub week_number: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BilingualText {
    pub zh: String,
    pub en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDraft {
    pub id: String,
    pub source_name: String,
    pub data: PdfAcademicDate,
}

pub fn validate_pdf_draft(draft: &PdfDraft) -> Result<(), String> {
    if draft.id.len() > 100 || draft.id.is_empty() || draft.source_name.chars().count() > 255 {
        return Err("Invalid PDF draft identity or source name".into());
    }
    let content = json!({ "dates": [draft.data] }).to_string();
    parse_pdf_results(&content, 50).map(|_| ())
}

pub(crate) fn parse_pdf_results(
    content: &str,
    pages: u32,
) -> Result<Vec<PdfAcademicDate>, String> {
    let value: Value = serde_json::from_str(strip_code_fence(content))
        .map_err(|_| "AI response was not valid academic calendar JSON".to_string())?;
    let entries = value
        .get("dates")
        .and_then(Value::as_array)
        .ok_or("AI response did not contain dates")?;
    if entries.len() > 100 {
        return Err("Too many extracted dates".into());
    }
    entries
        .iter()
        .map(|entry| {
            let item: PdfAcademicDate = serde_json::from_value(entry.clone())
                .map_err(|_| "Invalid academic calendar result".to_string())?;
            if ![
                "semester_start",
                "semester_end",
                "teaching_week",
                "holiday",
                "special_teaching",
                "exam",
                "academic",
            ]
            .contains(&item.kind.as_str())
                || item.page == 0
                || item.page > pages
                || item
                    .week_number
                    .is_some_and(|number| number == 0 || number > 60)
                || item.title.zh.trim().is_empty()
                || item.title.en.trim().is_empty()
                || item.description.zh.trim().is_empty()
                || item.description.en.trim().is_empty()
                || item.title.zh.len() > 800
                || item.title.en.len() > 800
                || item.description.zh.len() > 4000
                || item.description.en.len() > 4000
            {
                return Err("Academic result has an invalid type, page, or bilingual text".into());
            }
            let start = chrono::NaiveDate::parse_from_str(&item.start_date, "%Y-%m-%d")
                .map_err(|_| "Invalid start date")?;
            let end = chrono::NaiveDate::parse_from_str(&item.end_date, "%Y-%m-%d")
                .map_err(|_| "Invalid end date")?;
            if start.format("%Y-%m-%d").to_string() != item.start_date
                || end.format("%Y-%m-%d").to_string() != item.end_date
            {
                return Err("Academic dates must use YYYY-MM-DD".into());
            }
            if end < start {
                return Err("Academic result end date precedes start date".into());
            }
            Ok(item)
        })
        .collect()
}

pub(crate) fn strip_code_fence(value: &str) -> &str {
    let trimmed = value.trim();
    if !trimmed.starts_with("```") {
        return trimmed;
    }
    trimmed
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_results_require_bilingual_text_valid_dates_and_source_page() {
        let valid = r#"{"dates":[{"kind":"holiday","startDate":"2026-10-01","endDate":"2026-10-03","title":{"zh":"假期","en":"Holiday"},"description":{"zh":"假期","en":"Holiday"},"page":2}]}"#;
        assert_eq!(parse_pdf_results(valid, 2).unwrap()[0].page, 2);
        assert!(parse_pdf_results(valid, 1).is_err());
        assert!(parse_pdf_results(&valid.replace("Holiday", ""), 2).is_err());
        assert!(parse_pdf_results(&valid.replace("2026-10-03", "2025-10-03"), 2).is_err());
    }
}
