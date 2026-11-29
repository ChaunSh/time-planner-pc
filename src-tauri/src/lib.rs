mod commands;
mod database;
mod models;
mod services;

use database::Database;
use services::lan::LanRuntime;
use services::mail::MailRuntime;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let database = Database::open(app.handle()).map_err(|error| {
                Box::new(std::io::Error::other(error)) as Box<dyn std::error::Error>
            })?;
            app.manage(database);
            app.manage(LanRuntime::default());
            app.manage(MailRuntime::default());
            services::secure_store::init(app.handle());

            let builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Course Planner")
                    .inner_size(1280.0, 820.0)
                    .min_inner_size(960.0, 640.0)
                    .resizable(true);
            #[cfg(desktop)]
            let builder = builder.center();
            builder.build()?;

            services::canvas_feed::spawn_auto_refresh(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_dashboard,
            commands::list_semesters,
            commands::create_semester,
            commands::update_semester,
            commands::set_active_semester,
            commands::set_semester_archived,
            commands::delete_semester,
            commands::parse_sis_text_command,
            commands::list_courses,
            commands::create_course,
            commands::update_course,
            commands::delete_course,
            commands::list_schedule_exceptions,
            commands::create_schedule_exception,
            commands::delete_schedule_exception,
            commands::list_semester_dates,
            commands::create_semester_date,
            commands::delete_semester_date,
            commands::export_sync_bundle,
            commands::export_sync_bundle_since,
            commands::merge_sync_bundle,
            commands::device_identity,
            commands::set_device_name,
            commands::list_lan_peers,
            commands::start_lan_server,
            commands::stop_lan_server,
            commands::lan_server_status,
            commands::discover_lan_peers,
            commands::pair_lan_device,
            commands::sync_lan_peer,
            commands::remove_lan_peer,
            commands::start_mail_service,
            commands::stop_mail_service,
            commands::mail_service_status,
            commands::mail_service_call,
            commands::list_cached_mail,
            commands::analyze_cached_email,
            commands::get_ai_config,
            commands::set_ai_config,
            commands::analyze_text,
            commands::list_activity_suggestions,
            commands::accept_activity_suggestion,
            commands::reject_activity_suggestion,
            commands::list_ai_runs,
            commands::cleanup_ai_data,
            commands::show_desktop_widget,
            commands::hide_desktop_widget,
            commands::toggle_desktop_widget,
            commands::desktop_widget_visible,
            commands::open_main_window,
            commands::write_android_widget_snapshot,
            commands::import_sis_courses,
            commands::list_events,
            commands::create_event,
            commands::update_event,
            commands::set_event_completed,
            commands::delete_event,
            commands::import_canvas_ics,
            commands::parse_canvas_ics_command,
            commands::list_canvas_deadlines,
            commands::set_canvas_submission,
            commands::get_canvas_feed_status,
            commands::save_canvas_feed_url,
            commands::clear_canvas_feed_url,
            commands::set_canvas_feed_refresh_minutes,
            commands::sync_canvas_feed,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Course Planner");
}
