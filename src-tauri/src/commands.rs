use tauri::{AppHandle, State};

use crate::database::Database;
use crate::models::{
    AppInfo, CreateSemesterInput, DashboardState, Semester,
};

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
