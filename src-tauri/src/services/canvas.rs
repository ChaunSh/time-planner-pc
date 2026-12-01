use std::collections::HashSet;
use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasParseResult {
    pub events: Vec<CanvasIcsEvent>,
    pub warnings: Vec<CanvasWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasIcsEvent {
    pub uid: String,
    pub title: String,
    pub course_name: Option<String>,
    pub due_at: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub all_day: bool,
    pub timezone: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasWarning {
    pub kind: String,
    pub message: String,
    pub uid: Option<String>,
}

pub fn parse_canvas_ics(text: &str) -> CanvasParseResult {
    let unfolded = unfold_lines(text);
    let mut warnings = Vec::new();
    let mut events = Vec::new();
    let mut seen = HashSet::new();
    let mut current: Option<Vec<String>> = None;
    let mut alarm_depth = 0usize;

    for mut line in unfolded {
        let trimmed_len = line.trim_end().len();
        line.truncate(trimmed_len);
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            current = Some(Vec::new());
            alarm_depth = 0;
            continue;
        }
        if line.eq_ignore_ascii_case("END:VEVENT") {
            if let Some(lines) = current.take() {
                if let Some(event) = parse_event(&lines, &mut warnings) {
                    if seen.insert(event.uid.clone()) {
                        events.push(event);
                    } else {
                        warnings.push(warning(
                            "duplicate_uid",
                            "An event with the same UID appears more than once; later copy ignored."
                                .to_string(),
                            Some(event.uid),
                        ));
                    }
                }
            }
            continue;
        }
        let Some(lines) = current.as_mut() else {
            continue;
        };
        if line.eq_ignore_ascii_case("BEGIN:VALARM") {
            alarm_depth += 1;
            continue;
        }
        if line.eq_ignore_ascii_case("END:VALARM") {
            alarm_depth = alarm_depth.saturating_sub(1);
            continue;
        }
        if alarm_depth == 0 {
            lines.push(line);
        }
    }

    if current.is_some() {
        warnings.push(warning(
            "unterminated_event",
            "A VEVENT block was not closed.".to_string(),
            None,
        ));
    }
    if events.is_empty() {
        warnings.push(warning(
            "no_events",
            "No complete VEVENT block was found in this ICS text.".to_string(),
            None,
        ));
    }

    CanvasParseResult { events, warnings }
}

fn parse_event(lines: &[String], warnings: &mut Vec<CanvasWarning>) -> Option<CanvasIcsEvent> {
    let mut uid = None;
    let mut title = None;
    let mut description = None;
    let mut url = None;
    let mut categories = None;
    let mut cancelled = false;
    let mut due = None;
    let mut all_day = false;
    let mut timezone = None;

    for line in lines {
        let Some((name, raw_params, value)) = split_property(line) else {
            continue;
        };
        if name.eq_ignore_ascii_case("UID") {
            uid = Some(unescape(value));
        } else if name.eq_ignore_ascii_case("SUMMARY") {
            title = Some(unescape(value));
        } else if name.eq_ignore_ascii_case("DESCRIPTION") {
            description = Some(unescape(value));
        } else if name.eq_ignore_ascii_case("URL") {
            if let Some(normalized) = normalize_ics_url(value) {
                url = Some(normalized);
            }
        } else if name.eq_ignore_ascii_case("CATEGORIES") || name.eq_ignore_ascii_case("COURSE") {
            categories = Some(unescape(value));
        } else if name.eq_ignore_ascii_case("STATUS") {
            cancelled = value.trim().eq_ignore_ascii_case("CANCELLED");
        } else if name.eq_ignore_ascii_case("DUE")
            || (name.eq_ignore_ascii_case("DTSTART") && due.is_none())
        {
            match parse_datetime(value, extract_tzid(raw_params)) {
                Ok(parsed) => {
                    due = Some(parsed.value);
                    all_day = parsed.all_day;
                    timezone = parsed.timezone;
                }
                Err(message) => warnings.push(warning(
                    "invalid_datetime",
                    format!("{} could not be parsed: {message}", name.to_ascii_uppercase()),
                    uid.clone(),
                )),
            }
        }
    }

    let uid = match uid {
        Some(uid) if !uid.trim().is_empty() => uid,
        _ => {
            warnings.push(warning(
                "missing_uid",
                "An event without UID was skipped.".to_string(),
                None,
            ));
            return None;
        }
    };
    let title = match title {
        Some(title) if !title.trim().is_empty() => title,
        _ => {
            warnings.push(warning(
                "missing_title",
                "An event without SUMMARY was skipped.".to_string(),
                Some(uid),
            ));
            return None;
        }
    };

    Some(CanvasIcsEvent {
        uid,
        title,
        course_name: categories.and_then(non_empty),
        due_at: due,
        description: description.and_then(non_empty),
        url,
        all_day,
        timezone,
        cancelled,
    })
}

struct ParsedDateTime {
    value: String,
    all_day: bool,
    timezone: Option<String>,
}

fn extract_tzid(raw_params: &str) -> Option<&str> {
    if raw_params.is_empty() {
        return None;
    }
    raw_params.split(';').find_map(|segment| {
        let (name, value) = segment.split_once('=')?;
        if name.trim().eq_ignore_ascii_case("TZID") {
            Some(value.trim())
        } else {
            None
        }
    })
}

fn parse_datetime(value: &str, tzid: Option<&str>) -> Result<ParsedDateTime, String> {
    let value = value.trim();

    if value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit()) {
        let date = NaiveDate::parse_from_str(value, "%Y%m%d")
            .map_err(|_| "invalid all-day date".to_string())?;
        return Ok(ParsedDateTime {
            value: date.format("%Y-%m-%d").to_string(),
            all_day: true,
            timezone: tzid.map(str::to_string),
        });
    }

    if let Some(utc_value) = value.strip_suffix('Z') {
        let naive = NaiveDateTime::parse_from_str(utc_value, "%Y%m%dT%H%M%S")
            .map_err(|_| "invalid UTC date-time".to_string())?;
        return Ok(ParsedDateTime {
            value: Utc.from_utc_datetime(&naive).to_rfc3339(),
            all_day: false,
            timezone: Some("UTC".to_string()),
        });
    }

    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
        .map_err(|_| "expected YYYYMMDDTHHMMSS".to_string())?;

    if let Some(tzid) = tzid {
        let timezone =
            Tz::from_str(tzid).map_err(|_| format!("unknown IANA time zone '{tzid}'"))?;
        let local = timezone
            .from_local_datetime(&naive)
            .earliest()
            .ok_or_else(|| "local time is outside the time-zone range".to_string())?;
        return Ok(ParsedDateTime {
            value: local.to_rfc3339(),
            all_day: false,
            timezone: Some(tzid.to_string()),
        });
    }

    // Floating local time without a TZID: preserve the wall-clock time with
    // the machine's current local offset rather than silently assuming UTC.
    let local = chrono::Local
        .from_local_datetime(&naive)
        .earliest()
        .ok_or_else(|| "floating local time is invalid".to_string())?;
    Ok(ParsedDateTime {
        value: local.to_rfc3339(),
        all_day: false,
        timezone: None,
    })
}

fn unfold_lines(text: &str) -> Vec<String> {
    let mut output: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        let segment = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        for line in segment.split('\r') {
            if (line.starts_with(' ') || line.starts_with('\t')) && !output.is_empty() {
                let previous = output.last_mut().expect("line exists");
                previous.push_str(line.trim_start());
            } else {
                output.push(line.to_string());
            }
        }
    }
    output
}

fn split_property(line: &str) -> Option<(&str, &str, &str)> {
    let (head, value) = line.split_once(':')?;
    let (name, raw_params) = match head.split_once(';') {
        Some((name, params)) => (name.trim(), params),
        None => (head.trim(), ""),
    };
    if name.is_empty() {
        return None;
    }
    Some((name, raw_params, value))
}

fn unescape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut escaped = false;
    for character in value.chars() {
        if escaped {
            output.push(match character {
                'n' | 'N' => '\n',
                ',' => ',',
                ';' => ';',
                '\\' => '\\',
                other => other,
            });
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else {
            output.push(character);
        }
    }
    output.trim().to_string()
}

fn normalize_ics_url(raw: &str) -> Option<String> {
    let cleaned = unescape(raw);
    if cleaned.len() < 10 || cleaned.len() > 2048 {
        return None;
    }
    if cleaned.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    if !lower.starts_with("https://") {
        return None;
    }
    let rest = &cleaned[8..];
    let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_part.is_empty() || !host_part.contains('.') {
        return None;
    }
    Some(format!("https://{rest}"))
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn warning(kind: &str, message: String, uid: Option<String>) -> CanvasWarning {
    CanvasWarning {
        kind: kind.to_string(),
        message,
        uid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_ics_and_utc_dates() {
        let result = parse_canvas_ics(include_str!("../../tests/fixtures/canvas/valid.ics"));
        assert_eq!(result.events.len(), 2);
        assert_eq!(result.events[0].uid, "assignment-1@canvas");
        assert_eq!(result.events[0].title, "Problem Set 1");
        assert_eq!(result.events[0].course_name.as_deref(), Some("COMP 1022P"));
        assert!(result.events[0]
            .due_at
            .as_deref()
            .unwrap_or("")
            .ends_with("+00:00"));
        assert!(!result.events[0].cancelled);
    }

    #[test]
    fn parses_all_day_and_tzid_dates() {
        let result = parse_canvas_ics(include_str!("../../tests/fixtures/canvas/timezones.ics"));
        assert_eq!(result.events.len(), 2);
        assert!(result.events[0].all_day);
        assert_eq!(result.events[0].due_at.as_deref(), Some("2026-10-01"));
        assert_eq!(
            result.events[1].timezone.as_deref(),
            Some("America/New_York")
        );
        assert!(result.events[1].due_at.as_deref().unwrap_or("").contains("T"));
    }

    #[test]
    fn detects_duplicate_uid_and_cancelled_events() {
        let result = parse_canvas_ics(include_str!(
            "../../tests/fixtures/canvas/duplicates_cancelled.ics"
        ));
        assert_eq!(result.events.len(), 1);
        assert!(result.events[0].cancelled);
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.kind == "duplicate_uid"));
    }

    #[test]
    fn parses_https_url_and_ignores_unsafe_schemes() {
        let ics = "BEGIN:VCALENDAR\r\n\
BEGIN:VEVENT\r\n\
UID:url-1@canvas\r\n\
SUMMARY:Essay 1\r\n\
DTSTART:20261015T235900Z\r\n\
URL;VALUE=URI:https://canvas.example.edu/calendar?include_contexts=course_12&month=10#assignment_99\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:url-2@canvas\r\n\
SUMMARY:Bad URL\r\n\
DTSTART:20261016T235900Z\r\n\
URL:javascript:alert(1)\r\n\
END:VEVENT\r\n\
END:VCALENDAR";
        let result = parse_canvas_ics(ics);
        assert_eq!(result.events.len(), 2);
        assert_eq!(
            result.events[0].url.as_deref(),
            Some("https://canvas.example.edu/calendar?include_contexts=course_12&month=10#assignment_99")
        );
        assert_eq!(result.events[1].url, None);
    }

    #[test]
    fn invalid_input_returns_warning() {
        let result = parse_canvas_ics("not an ics file");
        assert!(result.events.is_empty());
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.kind == "no_events"));
    }
}
