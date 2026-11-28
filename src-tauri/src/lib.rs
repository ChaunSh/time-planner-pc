mod commands;
mod database;
mod models;
mod services;

use database::Database;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let database = Database::open(app.handle()).map_err(|error| {
                Box::new(std::io::Error::other(error)) as Box<dyn std::error::Error>
            })?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_dashboard,
            commands::list_semesters,
            commands::create_semester,
            commands::parse_sis_text_command,
            commands::list_courses,
            commands::import_sis_courses,
            commands::list_events,
            commands::create_event,
            commands::set_event_completed,
            commands::delete_event,
            commands::import_canvas_ics,
            commands::parse_canvas_ics_command,
            commands::list_canvas_deadlines,
            commands::set_canvas_submission,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Course Planner");
}
