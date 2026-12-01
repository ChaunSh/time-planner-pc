mod commands;
mod database;
mod models;
mod services;

use database::Database;
use services::lan::LanRuntime;
#[cfg(target_os = "windows")]
use services::mail::MailRuntime;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().setup(|app| {
        let database = Database::open(app.handle()).map_err(|error| {
            Box::new(std::io::Error::other(error)) as Box<dyn std::error::Error>
        })?;
        app.manage(database);
        app.manage(LanRuntime::default());
        #[cfg(target_os = "windows")]
        app.manage(MailRuntime::default());
        services::secure_store::init(app.handle());
        #[cfg(target_os = "android")]
        services::lan::spawn_android_auto_sync(app.handle().clone());

        let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("HKUST Scheduler")
            .inner_size(1280.0, 820.0)
            .min_inner_size(960.0, 640.0)
            .resizable(true)
            // Windows uses the app-drawn title bar; Android keeps the native chrome.
            .decorations(!cfg!(target_os = "windows"));
        #[cfg(desktop)]
        let builder = builder.center();
        builder.build()?;

        #[cfg(target_os = "windows")]
        {
            let mail_app = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                // Remove legacy standalone mail-service autostart entry if present,
                // and launch the mail background service automatically with the app.
                let _ = services::mail::set_autostart(&mail_app, false);
                let runtime = mail_app.state::<MailRuntime>();
                let _ = services::mail::start(&mail_app, &runtime);
            });
        }
        #[cfg(target_os = "windows")]
        services::canvas_feed::spawn_auto_refresh(app.handle().clone());
        #[cfg(target_os = "windows")]
        services::ai::spawn_auto_classify(app.handle().clone());
        Ok(())
    });

    // Shared commands exist on every platform. Windows adds mail, AI, Canvas
    // feed credentials and the desktop widget. Android adds its widget bridge,
    // LAN auto-sync status and read-only synchronized AI results. Windows-only
    // modules are not compiled on Android at all, so their commands cannot be
    // registered there even by accident.
    #[cfg(target_os = "windows")]
    let builder = builder.invoke_handler(tauri::generate_handler![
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
        commands::list_sync_conflicts,
        commands::clear_sync_conflicts,
        commands::device_identity,
        commands::set_device_name,
        commands::list_lan_peers,
        commands::start_lan_server,
        commands::stop_lan_server,
        commands::lan_server_status,
        commands::refresh_lan_pairing_code,
        commands::remove_lan_peer,
        commands::open_external_url,
        commands::start_mail_service,
        commands::stop_mail_service,
        commands::mail_autostart_status,
        commands::set_mail_autostart,
        commands::app_autostart_status,
        commands::set_app_autostart,
        commands::mail_service_status,
        commands::mail_service_call,
        commands::list_cached_mail,
        commands::analyze_cached_email,
        commands::list_analyzed_email_uids,
        commands::get_ai_config,
        commands::set_ai_config,
        commands::analyze_academic_pdf,
        commands::save_pdf_drafts,
        commands::list_pdf_drafts,
        commands::review_pdf_draft,
        commands::apply_pdf_semester_boundary,
        commands::apply_pdf_teaching_week,
        commands::analyze_text,
        commands::list_activity_suggestions,
        commands::accept_activity_suggestion,
        commands::accept_activity_suggestion_edit,
        commands::reject_activity_suggestion,
        commands::list_ai_runs,
        commands::list_ai_classifications,
        commands::cleanup_ai_data,
        commands::show_desktop_widget,
        commands::hide_desktop_widget,
        commands::toggle_desktop_widget,
        commands::desktop_widget_visible,
        commands::get_desktop_widget_options,
        commands::set_desktop_widget_options,
        commands::get_desktop_widget_todo_config,
        commands::set_desktop_widget_todo_config,
        commands::list_desktop_widget_monitors,
        commands::snap_desktop_widget_corner,
        commands::get_desktop_widget_click_through,
        commands::set_desktop_widget_click_through,
        commands::open_main_window,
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
        commands::set_canvas_deadline_times,
        commands::create_todo_item,
        commands::set_todo_removed,
        commands::delete_todo_permanently,
        commands::get_canvas_auto_complete,
        commands::set_canvas_auto_complete,
        commands::get_canvas_feed_status,
        commands::save_canvas_feed_url,
        commands::clear_canvas_feed_url,
        commands::set_canvas_feed_refresh_minutes,
        commands::sync_canvas_feed,
    ]);

    #[cfg(target_os = "android")]
    let builder = builder.invoke_handler(tauri::generate_handler![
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
        commands::list_sync_conflicts,
        commands::clear_sync_conflicts,
        commands::device_identity,
        commands::set_device_name,
        commands::list_lan_peers,
        commands::android_lan_auto_status,
        commands::set_android_lan_auto_sync,
        commands::discover_lan_peers,
        commands::pair_lan_device,
        commands::sync_lan_peer,
        commands::remove_lan_peer,
        commands::list_synced_ai_results,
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
        commands::set_canvas_deadline_times,
        commands::write_android_widget_snapshot,
        commands::take_android_widget_destination,
    ]);

    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    let builder = builder.invoke_handler(tauri::generate_handler![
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
        commands::list_sync_conflicts,
        commands::clear_sync_conflicts,
        commands::device_identity,
        commands::set_device_name,
        commands::list_lan_peers,
        commands::remove_lan_peer,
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
        commands::set_canvas_deadline_times,
    ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running Time Planner");
}
