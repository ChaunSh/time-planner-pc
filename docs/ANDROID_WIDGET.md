# Android AppWidget (source implementation)

## Status

Source implemented and Kotlin/resources compile (`:app:compileUniversalDebugKotlin`). Per the current
instruction, **no APK is assembled or signed in this round**, so launcher runtime behavior and
refresh timing remain unverified on a device/emulator.

## Components

- `CoursePlannerWidgetProvider.kt` — `AppWidgetProvider` that renders `RemoteViews`.
- `res/layout/widget_course_planner.xml` — compact card layout.
- `res/drawable/widget_background.xml` — rounded light card.
- `res/xml/course_planner_widget_info.xml` — 250 × 110 dp, resizable, 30-minute refresh.
- `AndroidManifest.xml` — exported widget receiver with `APPWIDGET_UPDATE`.
- `res/values/strings.xml` — widget labels.

## Data bridge

Tauri command `write_android_widget_snapshot(snapshot)` writes `widget.json` to
`app.path().app_data_dir()` on Android. Tauri resolves Android app data to the app's `dataDir`.

The widget reads, in order:

1. `context.dataDir/widget.json`
2. `context.filesDir/widget.json`
3. `context.filesDir/app_data/widget.json`
4. external files `widget.json`

Snapshot shape:

```json
{
  "generatedAt": "2026-11-29T09:00:00Z",
  "semester": "Fall 2026",
  "next": { "title": "Algorithms", "time": "09:00–10:00", "location": "Room 204", "allDay": false },
  "later": [ { "title": "Lab", "time": "14:00–16:00", "location": "Lab 2", "allDay": false } ],
  "deadline": { "title": "Project proposal", "time": "Dec 1, 23:59" }
}
```

The React app updates the snapshot when the Android app is active and every five minutes. Course
occurrences use the same projection as the desktop calendar (teaching weeks, holidays, schedule
exceptions).

## Refresh behavior

- The system widget refresh interval is 30 minutes.
- While the Tauri app process is alive, `WidgetRefresh` polls the snapshot file every 5 seconds and
  calls `AppWidgetManager` as soon as a new snapshot is written.
- After the app process ends, the launcher falls back to the 30-minute system refresh.

## Limitations

- Runtime rendering, launcher resize, dark mode, and device reboot behavior are unverified without an
  APK/device.
- The widget only shows today's remaining items plus the nearest Canvas deadline.
