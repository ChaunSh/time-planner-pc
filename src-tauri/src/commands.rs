use serde::Deserialize;
use tauri::{AppHandle, State};

use crate::database::Database;
use crate::models::{
    AppInfo, Course, CreateSemesterInput, DashboardState, ImportSummary, Semester,
};
use crate::services::sis::{parse_sis_text, SisCourse, SisParseResult};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSisInput {
    pub semester_id: String,
    pub courses: Vec<SisCourse>,
}

#[tauri::command]
pub fn app_info(app: AppHandle, db: State<'_, Database>) -> Result<AppInfo, String> {
    let package = app.package_info();
    Ok(AppInfo {
        name: package.name.clone(),
        version: package.version.to_string(),
        platform: std::env::consts::OS.to_string(),
        schema_version: db.schema_version()?,
    })
}

#[tauri::command]
pub fn get_dashboard(db: State<'_, Database>) -> Result<DashboardState, String> {
    db.dashboard()
}

#[tauri::command]
pub fn list_semesters(db: State<'_, Database>) -> Result<Vec<Semester>, String> {
    db.list_semesters()
}

#[tauri::command]
pub fn create_semester(
    db: State<'_, Database>,
    input: CreateSemesterInput,
) -> Result<Semester, String> {
    db.create_semester(input)
}

/// Parse copied SIS text without writing anything to the database. The
/// frontend shows the structured preview and warnings before confirmation.
#[tauri::command]
pub fn parse_sis_text_command(text: String) -> SisParseResult {
    parse_sis_text(&text)
}

#[tauri::command]
pub fn list_courses(
    db: State<'_, Database>,
    semester_id: String,
) -> Result<Vec<Course>, String> {
    db.list_courses(&semester_id)
}

#[tauri::command]
pub fn import_sis_courses(
    db: State<'_, Database>,
    input: ImportSisInput,
) -> Result<ImportSummary, String> {
    db.import_sis_courses(&input.semester_id, &input.courses)
}
