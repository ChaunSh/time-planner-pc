use std::collections::HashSet;
use std::sync::OnceLock;

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SisParseResult {
    pub courses: Vec<SisCourse>,
    pub warnings: Vec<SisWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SisCourse {
    pub code: String,
    pub name: String,
    pub enrollment_status: String,
    pub units: Option<String>,
    pub grading_basis: Option<String>,
    pub sections: Vec<SisClassSection>,
    pub unparsed_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SisClassSection {
    pub class_number: Option<String>,
    pub section: Option<String>,
    pub component: Option<String>,
    pub days: Vec<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub room: Option<String>,
    pub instructors: Vec<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SisWarning {
    pub kind: String,
    pub message: String,
    pub course_code: Option<String>,
    pub line: Option<usize>,
}

struct Block {
    code: String,
    name: String,
    body: Vec<(usize, String)>,
}

pub fn parse_sis_text(text: &str) -> SisParseResult {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();

    let mut blocks: Vec<Block> = Vec::new();
    let mut current: Option<Block> = None;
    let mut orphan_lines: Vec<String> = Vec::new();

    for (index, raw_line) in lines.iter().enumerate() {
        let line = raw_line.trim();
        if let Some((code, number, name)) = parse_header(line) {
            if let Some(block) = current.take() {
                blocks.push(block);
            }
            current = Some(Block {
                code: format!("{code} {number}"),
                name,
                body: Vec::new(),
            });
        } else if let Some(block) = current.as_mut() {
            if !line.is_empty() {
                block.body.push((index + 1, line.to_string()));
            }
        } else if !line.is_empty() {
            orphan_lines.push(format!("{}: {}", index + 1, line));
        }
    }

    if let Some(block) = current {
        blocks.push(block);
    }

    let mut warnings = Vec::new();
    for line in orphan_lines {
        warnings.push(warning(
            "unrecognized_content",
            format!("Line is outside any course block: {line}"),
            None,
            None,
        ));
    }

    if blocks.is_empty() {
        warnings.push(warning(
            "no_courses",
            "No course header was found. Expected a line such as 'COMP 1022P - Course name'."
                .to_string(),
            None,
            None,
        ));
    }

    let mut courses = Vec::new();
    for block in blocks {
        courses.push(parse_block(block, &mut warnings));
    }

    identify_duplicates(&courses, &mut warnings);

    SisParseResult { courses, warnings }
}

fn parse_header(line: &str) -> Option<(String, String, String)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let regex = RE.get_or_init(|| {
        Regex::new(r"^([A-Za-z]{2,6})\s*([0-9]{3,5}[A-Za-z]?)\s*[-–—]\s*(.+)$")
            .expect("valid SIS header regex")
    });
    let captures = regex.captures(line)?;
    let code = captures.get(1)?.as_str().to_uppercase();
    let number = captures.get(2)?.as_str().to_uppercase();
    let name = captures.get(3)?.as_str().trim().to_string();
    if name.is_empty() {
        return None;
    }
    Some((code, number, name))
}

fn parse_block(block: Block, warnings: &mut Vec<SisWarning>) -> SisCourse {
    let mut consumed = HashSet::new();
    let enrolled_index = block
        .body
        .iter()
        .position(|(_, line)| line.eq_ignore_ascii_case("Enrolled"));

    let enrollment_status = if let Some(index) = enrolled_index {
        consumed.insert(index);
        block.body[index].1.clone()
    } else {
        warnings.push(warning(
            "missing_enrollment_status",
            "The 'Enrolled' marker was not found; the course was retained.".to_string(),
            Some(block.code.clone()),
            None,
        ));
        "Unknown".to_string()
    };

    let search_start = enrolled_index.map_or(0, |index| index + 1);
    let units_index = block
        .body
        .iter()
        .enumerate()
        .skip(search_start)
        .find(|(_, (_, line))| is_credit_value(line))
        .map(|(index, _)| index);

    let units = if let Some(index) = units_index {
        consumed.insert(index);
        Some(block.body[index].1.clone())
    } else {
        warnings.push(warning(
            "missing_units",
            "Credit units were not found.".to_string(),
            Some(block.code.clone()),
            None,
        ));
        None
    };

    let grading_index = units_index.and_then(|index| {
        block
            .body
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, (_, line))| !line.is_empty() && !line.eq_ignore_ascii_case("N/A"))
            .map(|(index, _)| index)
    });
    let grading_basis = if let Some(index) = grading_index {
        consumed.insert(index);
        Some(block.body[index].1.clone())
    } else {
        warnings.push(warning(
            "missing_grading_basis",
            "Grading basis was not found.".to_string(),
            Some(block.code.clone()),
            None,
        ));
        None
    };

    let class_starts: Vec<usize> = block
        .body
        .iter()
        .enumerate()
        .filter(|(index, (_, line))| {
            !consumed.contains(index) && is_class_number(line)
        })
        .map(|(index, _)| index)
        .collect();

    if class_starts.is_empty() {
        warnings.push(warning(
            "missing_class_sections",
            "No class sections were found under this course.".to_string(),
            Some(block.code.clone()),
            None,
        ));
    }

    let mut sections = Vec::new();
    for (position, start) in class_starts.iter().enumerate() {
        let end = class_starts
            .get(position + 1)
            .copied()
            .unwrap_or(block.body.len());
        for index in *start..end {
            consumed.insert(index);
        }
        sections.push(parse_class_section(
            &block.code,
            &block.body[*start..end],
            warnings,
        ));
    }

    let unparsed_lines = block
        .body
        .iter()
        .enumerate()
        .filter(|(index, (_, line))| !consumed.contains(index) && !line.is_empty())
        .map(|(_, (_, line))| line.clone())
        .collect();

    SisCourse {
        code: block.code,
        name: block.name,
        enrollment_status,
        units,
        grading_basis,
        sections,
        unparsed_lines,
    }
}

fn parse_class_section(
    course_code: &str,
    lines: &[(usize, String)],
    warnings: &mut Vec<SisWarning>,
) -> SisClassSection {
    let mut section = SisClassSection {
        class_number: None,
        section: None,
        component: None,
        days: Vec::new(),
        start_time: None,
        end_time: None,
        room: None,
        instructors: Vec::new(),
        start_date: None,
        end_date: None,
    };

    let mut index = 0;
    if let Some((_, value)) = lines.get(index) {
        if is_class_number(value) {
            section.class_number = Some(value.clone());
            index += 1;
        }
    }

    if let Some((line_number, value)) = lines.get(index) {
        if !is_schedule_line(value) && !is_date_range(value) {
            section.section = Some(value.clone());
            index += 1;
        } else {
            warnings.push(warning(
                "missing_section",
                "Class section label is missing.".to_string(),
                Some(course_code.to_string()),
                Some(*line_number),
            ));
        }
    }

    if let Some((line_number, value)) = lines.get(index) {
        if !is_schedule_line(value) && !is_date_range(value) {
            section.component = Some(value.clone());
            index += 1;
        } else {
            warnings.push(warning(
                "missing_component",
                "Class component is missing.".to_string(),
                Some(course_code.to_string()),
                Some(*line_number),
            ));
        }
    }

    if let Some((line_number, value)) = lines.get(index) {
        if is_schedule_line(value) {
            let (days, start_time, end_time) = parse_schedule(value);
            section.days = days;
            section.start_time = start_time;
            section.end_time = end_time;
            index += 1;
        } else if !is_date_range(value) {
            warnings.push(warning(
                "missing_schedule",
                "Class meeting time is missing or unrecognized.".to_string(),
                Some(course_code.to_string()),
                Some(*line_number),
            ));
        }
    }

    if let Some((line_number, value)) = lines.get(index) {
        if !is_date_range(value) {
            let room = value.trim();
            if room.is_empty() || room.eq_ignore_ascii_case("N/A") || room.eq_ignore_ascii_case("TBA")
            {
                warnings.push(warning(
                    "missing_classroom",
                    "Classroom is missing or marked TBA.".to_string(),
                    Some(course_code.to_string()),
                    Some(*line_number),
                ));
            } else {
                section.room = Some(room.to_string());
            }
            index += 1;
        }
    }

    while index < lines.len() {
        let (line_number, value) = &lines[index];
        if let Some((start, end)) = parse_date_range(value) {
            section.start_date = Some(start);
            section.end_date = Some(end);
            break;
        }

        for instructor in value.split(|character| character == ',' || character == ';') {
            let instructor = instructor.trim();
            if !instructor.is_empty()
                && !instructor.eq_ignore_ascii_case("N/A")
                && !instructor.eq_ignore_ascii_case("TBA")
            {
                section.instructors.push(instructor.to_string());
            }
        }
        index += 1;

        if index == lines.len() {
            warnings.push(warning(
                "missing_dates",
                "Class start/end dates were not found.".to_string(),
                Some(course_code.to_string()),
                Some(*line_number),
            ));
        }
    }

    if section.instructors.is_empty() {
        warnings.push(warning(
            "missing_instructor",
            "No instructor was found for this class section.".to_string(),
            Some(course_code.to_string()),
            lines.first().map(|(line, _)| *line),
        ));
    }

    if section.start_date.is_none() {
        warnings.push(warning(
            "missing_dates",
            "Class start/end dates were not found.".to_string(),
            Some(course_code.to_string()),
            lines.first().map(|(line, _)| *line),
        ));
    }

    section
}

fn parse_schedule(value: &str) -> (Vec<String>, Option<String>, Option<String>) {
    static RE: OnceLock<Regex> = OnceLock::new();
    let regex = RE.get_or_init(|| {
        Regex::new(r"^([A-Za-z]{2,18})\s+(\d{1,2}):(\d{2})\s*[-–—]\s*(\d{1,2}):(\d{2})$")
            .expect("valid schedule regex")
    });

    let Some(captures) = regex.captures(value.trim()) else {
        return (Vec::new(), None, None);
    };
    let days = parse_days(captures.get(1).map_or("", |m| m.as_str()));
    let start = normalize_time(
        captures.get(2).map_or("", |m| m.as_str()),
        captures.get(3).map_or("", |m| m.as_str()),
    );
    let end = normalize_time(
        captures.get(4).map_or("", |m| m.as_str()),
        captures.get(5).map_or("", |m| m.as_str()),
    );
    (days, start, end)
}

fn parse_days(value: &str) -> Vec<String> {
    let mut days = Vec::new();
    let bytes = value.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        let pair = &value[index..index + 2];
        let day = match pair.to_ascii_lowercase().as_str() {
            "mo" => Some("Mo"),
            "tu" => Some("Tu"),
            "we" => Some("We"),
            "th" => Some("Th"),
            "fr" => Some("Fr"),
            "sa" => Some("Sa"),
            "su" => Some("Su"),
            _ => None,
        };
        if let Some(day) = day {
            if !days.iter().any(|existing| existing == day) {
                days.push(day.to_string());
            }
        }
        index += 2;
    }
    days
}

fn normalize_time(hour: &str, minute: &str) -> Option<String> {
    let hour = hour.parse::<u32>().ok()?;
    let minute = minute.parse::<u32>().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(format!("{hour:02}:{minute:02}"))
}

fn is_schedule_line(value: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let regex = RE.get_or_init(|| {
        Regex::new(r"^[A-Za-z]{2,18}\s+\d{1,2}:\d{2}\s*[-–—]\s*\d{1,2}:\d{2}$")
            .expect("valid schedule detection regex")
    });
    regex.is_match(value.trim())
}

fn is_date_range(value: &str) -> bool {
    parse_date_range(value).is_some()
}

fn parse_date_range(value: &str) -> Option<(String, String)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let regex = RE.get_or_init(|| {
        Regex::new(
            r"^(\d{1,4}[/.-]\d{1,2}[/.-]\d{1,4})\s*[-–—]\s*(\d{1,4}[/.-]\d{1,2}[/.-]\d{1,4})$",
        )
        .expect("valid date range regex")
    });
    let captures = regex.captures(value.trim())?;
    let start = parse_date(captures.get(1)?.as_str())?;
    let end = parse_date(captures.get(2)?.as_str())?;
    Some((start, end))
}

fn parse_date(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split(['/', '.', '-']).collect();
    if parts.len() != 3 {
        return None;
    }
    let (year, month, day) = if parts[0].len() == 4 {
        (
            parts[0].parse::<i32>().ok()?,
            parts[1].parse::<u32>().ok()?,
            parts[2].parse::<u32>().ok()?,
        )
    } else {
        let year = parts[2].parse::<i32>().ok()?;
        let year = if parts[2].len() == 2 {
            if year < 70 { 2000 + year } else { 1900 + year }
        } else {
            year
        };
        (
            year,
            parts[1].parse::<u32>().ok()?,
            parts[0].parse::<u32>().ok()?,
        )
    };
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    Some(date.format("%Y-%m-%d").to_string())
}

fn is_credit_value(value: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let regex = RE.get_or_init(|| {
        Regex::new(r"^\d+(?:\.\d+)?$").expect("valid credit regex")
    });
    regex.is_match(value.trim())
}

fn is_class_number(value: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let regex = RE.get_or_init(|| Regex::new(r"^\d{4,6}$").expect("valid class number regex"));
    regex.is_match(value.trim())
}

fn identify_duplicates(courses: &[SisCourse], warnings: &mut Vec<SisWarning>) {
    let mut seen = HashSet::new();
    for course in courses {
        for section in &course.sections {
            let key = format!(
                "{}|{}|{}",
                course.code,
                section.section.clone().unwrap_or_default(),
                section.class_number.clone().unwrap_or_default()
            );
            if !seen.insert(key) {
                warnings.push(warning(
                    "duplicate_course_section",
                    "The same course section/class number appears more than once.".to_string(),
                    Some(course.code.clone()),
                    None,
                ));
            }
        }
    }
}

fn warning(
    kind: &str,
    message: String,
    course_code: Option<String>,
    line: Option<usize>,
) -> SisWarning {
    SisWarning {
        kind: kind.to_string(),
        message,
        course_code,
        line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_one_course_and_one_section() {
        let result = parse_sis_text(include_str!("../../tests/fixtures/sis/single_course.txt"));
        assert_eq!(result.courses.len(), 1);
        let course = &result.courses[0];
        assert_eq!(course.code, "COMP 1022P");
        assert_eq!(course.name, "Introduction to Computing with Java");
        assert_eq!(course.enrollment_status, "Enrolled");
        assert_eq!(course.units.as_deref(), Some("3"));
        assert_eq!(course.grading_basis.as_deref(), Some("Graded"));
        assert_eq!(course.sections.len(), 1);
        let section = &course.sections[0];
        assert_eq!(section.class_number.as_deref(), Some("1234"));
        assert_eq!(section.section.as_deref(), Some("L1"));
        assert_eq!(section.component.as_deref(), Some("Lecture"));
        assert_eq!(section.days, vec!["Mo", "We", "Fr"]);
        assert_eq!(section.start_time.as_deref(), Some("09:00"));
        assert_eq!(section.end_time.as_deref(), Some("09:50"));
        assert_eq!(section.room.as_deref(), Some("Lift 25, Room 1024"));
        assert_eq!(section.start_date.as_deref(), Some("2026-09-01"));
        assert_eq!(section.end_date.as_deref(), Some("2026-11-30"));
    }

    #[test]
    fn parses_multiple_courses_and_sections() {
        let result = parse_sis_text(include_str!("../../tests/fixtures/sis/multiple_courses.txt"));
        assert_eq!(result.courses.len(), 2);
        assert_eq!(result.courses[0].sections.len(), 2);
        assert_eq!(result.courses[1].sections.len(), 1);
    }

    #[test]
    fn retains_courses_with_missing_optional_fields() {
        let result = parse_sis_text(include_str!("../../tests/fixtures/sis/missing_fields.txt"));
        assert_eq!(result.courses.len(), 1);
        assert_eq!(result.courses[0].sections.len(), 1);
        let section = &result.courses[0].sections[0];
        assert!(section.instructors.is_empty());
        assert!(section.room.is_none());
        assert!(section.start_time.is_none());
        assert!(result.warnings.iter().any(|warning| warning.kind == "missing_instructor"));
        assert!(result.warnings.iter().any(|warning| warning.kind == "missing_classroom"));
        assert!(result.warnings.iter().any(|warning| warning.kind == "missing_schedule"));
    }

    #[test]
    fn normalizes_iso_and_local_date_formats() {
        let result = parse_sis_text(include_str!("../../tests/fixtures/sis/different_dates.txt"));
        assert_eq!(result.courses.len(), 1);
        assert_eq!(result.courses[0].sections[0].start_date.as_deref(), Some("2026-09-01"));
        assert_eq!(result.courses[0].sections[0].end_date.as_deref(), Some("2026-12-15"));
    }

    #[test]
    fn reports_invalid_and_duplicate_blocks_without_dropping_courses() {
        let result = parse_sis_text(include_str!("../../tests/fixtures/sis/duplicates_and_noise.txt"));
        assert_eq!(result.courses.len(), 2);
        assert!(result.warnings.iter().any(|warning| warning.kind == "unrecognized_content"));
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.kind == "duplicate_course_section"));
    }

    #[test]
    fn handles_empty_input() {
        let result = parse_sis_text("");
        assert!(result.courses.is_empty());
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.kind == "no_courses"));
    }
}
