mod commands;
mod database;
mod models;
mod services;

use database::Database;
use services::lan::LanRuntime;
#[cfg(target_os = "windows")]
use services::mail::MailRuntime;
use services::notifications::ReminderRuntime;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg(target_os = "windows")]
fn setup_windows_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show_item = MenuItem::with_id(app, "tray-show", "打开主窗口 / Open", true, None::<&str>)?;
    let widget_item =
        MenuItem::with_id(app, "tray-widget", "切换桌面小组件 / Toggle Widget", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", "退出 / Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &widget_item, &separator, &quit_item])?;

    let mut tray_builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("HKUST Scheduler")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray-show" => {
                let _ = services::widget::open_main(app);
            }
            "tray-widget" => {
                let _ = services::widget::toggle(app);
            }
            "tray-quit" => {
                let lan_runtime = app.state::<LanRuntime>();
                services::lan::stop_server(&lan_runtime);
                let mail_runtime = app.state::<MailRuntime>();
                let _ = services::mail::stop(&mail_runtime);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = services::widget::open_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    tray_builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    let Some(_single_instance_guard) = services::single_instance::acquire_or_focus_existing() else {
        return;
    };

    let builder = tauri::Builder::default().setup(|app| {
        let database = Database::open(app.handle()).map_err(|error| {
            Box::new(std::io::Error::other(error)) as Box<dyn std::error::Error>
        })?;
        app.manage(database);
        app.manage(LanRuntime::default());
        app.manage(ReminderRuntime::default());
        #[cfg(target_os = "windows")]
        app.manage(MailRuntime::default());
        services::secure_store::init(app.handle());
        #[cfg(target_os = "android")]
        services::lan::spawn_android_auto_sync(app.handle().clone());

        let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()));
        #[cfg(desktop)]
        let builder = builder
            .title("HKUST Scheduler")
            .inner_size(1280.0, 820.0)
            .min_inner_size(960.0, 640.0)
            .resizable(true)
            // Windows uses the app-drawn title bar; other desktops keep native chrome.
            .decorations(!cfg!(target_os = "windows"))
            .center();
        builder.build()?;

        #[cfg(target_os = "windows")]
        {
            setup_windows_tray(app)?;
            services::single_instance::spawn_wake_listener(app.handle().clone());
            services::notifications::spawn_windows_reminder_loop(app.handle().clone());
            let mail_app = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                use tauri::Emitter;
                // Remove legacy standalone mail-service autostart entry if present,
                // and launch the mail background service automatically with the app.
                let _ = services::mail::set_autostart(&mail_app, false);
                let runtime = mail_app.state::<MailRuntime>();
                if services::mail::start(&mail_app, &runtime).is_ok() {
                    let _ = mail_app.emit("mail-service-started", ());
                }
            });
        }
        #[cfg(any(target_os = "windows", target_os = "android"))]
        services::canvas_feed::spawn_auto_refresh(app.handle().clone());
        #[cfg(target_os = "windows")]
        services::ai::spawn_auto_classify(app.handle().clone());
        Ok(())
    });

    #[cfg(target_os = "windows")]
    let builder = builder.on_window_event(|window, event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            if window.label() == "main" {
                api.prevent_close();
                let _ = window.hide();
            } else if window.label() == "widget" {
                api.prevent_close();
                let _ = services::widget::hide(window.app_handle());
            }
        }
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
        commands::get_reminder_settings,
        commands::set_reminder_settings,
        commands::sync_reminder_schedule,
        commands::send_test_notification,
        commands::notification_permission_status,
        commands::request_notification_permission,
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
        commands::open_external_url,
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
        commands::write_android_widget_snapshot,
        commands::take_android_widget_destination,
        commands::take_android_widget_page,
        commands::get_android_widget_config,
        commands::set_android_widget_config,
        commands::android_widget_status,
        commands::request_pin_android_widget,
        commands::get_android_dynamic_palette,
        commands::set_android_system_bars,
        commands::scan_lan_pairing_qr,
        commands::get_reminder_settings,
        commands::set_reminder_settings,
        commands::sync_reminder_schedule,
        commands::send_test_notification,
        commands::notification_permission_status,
        commands::request_notification_permission,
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
        commands::get_reminder_settings,
        commands::set_reminder_settings,
        commands::sync_reminder_schedule,
        commands::send_test_notification,
        commands::notification_permission_status,
        commands::request_notification_permission,
    ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running Time Planner");
}
