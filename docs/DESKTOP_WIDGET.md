# Windows Desktop Widget

## Implementation

A second Tauri webview window labeled `widget` is created from Rust:

- 360 × 404 default, minimum 320 × 340;
- frameless, transparent, always-on-top, skipped from the taskbar;
- not resizable;
- position restored from `widget_x` / `widget_y` app settings;
- position saved on the Tauri `Moved` window event;
- drag via `data-tauri-drag-region`;
- close button hides the window instead of destroying it.

The main window and widget share the same React bundle. `main.tsx` checks
`getCurrentWindow().label === "widget"` and renders `WidgetPage` instead of the full app.

## Content

- current date and time;
- next class/event today;
- up to three later items today;
- next unsubmitted Canvas deadline;
- current semester name;
- “Open planner” button.

Course occurrences are projected through the same `courseSessionsToCalendarEvents` function as the
calendar, so holidays, teaching weeks and schedule exceptions apply. Data refreshes every 60 seconds
and the clock every 30 seconds.

## Commands

- `show_desktop_widget`
- `hide_desktop_widget`
- `toggle_desktop_widget`
- `desktop_widget_visible`
- `open_main_window`

The TopBar has a monitor button on Windows to toggle the widget.

## Capabilities

`src-tauri/capabilities/default.json` includes both `main` and `widget` windows plus
`core:window:default` and `core:window:allow-start-dragging`.

## Verification

- Windows exe built and launched.
- Widget window loaded at 360 × 404 with the `widget-body` class.
- Two same-day test events appeared as “Next” and “Later today”.
- Close/hide command reported visibility `false` and the main window remained usable.
- Screenshot: `.setup/desktop-widget.png`.
- Test events and semester were removed.

## Not implemented

- Android AppWidget.
- Pinning/multi-monitor placement presets.
- Widget-specific settings for size/opacity.
- Always-on-top toggle.
