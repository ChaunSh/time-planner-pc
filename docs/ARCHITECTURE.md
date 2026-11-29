# Architecture

> Tauri 2 migration foundation. See [MIGRATION_TO_TAURI.md](MIGRATION_TO_TAURI.md) for the
> Flutter-era audit and migration mapping, and [QA_REPORT.md](QA_REPORT.md) for build status.

## 1. System shape

```text
┌──────────────────────────────────────────────────────────────┐
│ React + TypeScript frontend                                  │
│  pages · calendar · hooks · services · i18n · M3 tokens      │
└──────────────────────────────┬───────────────────────────────┘
                               │ Tauri IPC (explicit commands)
┌──────────────────────────────▼───────────────────────────────┐
│ Rust core                                                    │
│  domain models · SQLite · migrations · validation            │
│  (next) SIS parser · ICS parser · LAN sync · AI API client   │
└───────────────┬──────────────────────────────┬───────────────┘
                │ Windows-only                  │ Android-only
┌───────────────▼──────────────┐  ┌────────────▼──────────────┐
│ Windows native module        │  │ Kotlin / Android module   │
│ window effects, floating     │  │ AppWidget, notifications, │
│ widget, Credential Manager,  │  │ lifecycle bridge          │
│ .NET M365 sidecar, AI,       │  │                           │
│ retention/cleanup            │  │                           │
└──────────────────────────────┘  └───────────────────────────┘
```

Shared business logic lives in Rust. Platform-specific functionality is gated by `cfg(target_os)`
or isolated in native modules. Android must not contain email or AI execution code.

## 2. Repository responsibilities

| Path | Responsibility |
|---|---|
| `src/components` | Reusable React shell, icons, dialogs, empty states |
| `src/pages` | Calendar, courses, semesters, settings |
| `src/calendar` | Date math and week calendar rendering |
| `src/hooks` | Tauri-backed data loading |
| `src/services` | Typed IPC client |
| `src/i18n` | zh/en message catalog and preference context |
| `src/styles` | M3 Expressive semantic tokens and component CSS |
| `src-tauri/src/models.rs` | Serializable domain/DTO models |
| `src-tauri/src/database.rs` | SQLite connection, migrations, CRUD |
| `src-tauri/src/commands.rs` | Tauri command boundary |
| `src-tauri/capabilities` | Explicit window permissions |
| `src-tauri/gen/android` | Generated Android Gradle project |

## 3. IPC contract (current)

| Command | Input | Output | Notes |
|---|---|---|---|
| `app_info` | none | `AppInfo` | Name, version, platform, schema version |
| `get_dashboard` | none | `DashboardState` | Counts, semesters, upcoming events, active semester |
| `list_semesters` | none | `Semester[]` | Ordered by start date |
| `create_semester` | `CreateSemesterInput` | `Semester` | Validates name, dates, duplicates; first semester becomes active |
| `update_semester` | `UpdateSemesterInput` | `Semester` | Preserves archive state and creation timestamp |
| `set_active_semester` | `semesterId?` | none | Rejects archived semesters; `null` clears active |
| `set_semester_archived` | `{ semesterId, archived }` | none | Archiving the active semester clears the active pointer |
| `delete_semester` | `semesterId` | none | Explicit confirmed delete; cascades courses/sessions, detaches events |
| `list_courses` | `semesterId` | `Course[]` | Includes class sessions |
| `create_course` | `CreateCourseInput` | `Course` | Manual course + validated recurring sessions |
| `update_course` | `UpdateCourseInput` | `Course` | Replaces sessions transactionally |
| `delete_course` | `courseId` | none | Explicit delete; sessions cascade |
| `list_schedule_exceptions` | `semesterId?` | `ScheduleException[]` | Joined session/course occurrences |
| `create_schedule_exception` | `CreateScheduleExceptionInput` | `ScheduleException` | Cancelled/moved/make-up; original rule untouched |
| `delete_schedule_exception` | `exceptionId` | none | Removes one exception |
| `list_semester_dates` | `semesterId` | `SemesterDate[]` | Holidays, special teaching, exams, academic dates |
| `create_semester_date` | `CreateSemesterDateInput` | `SemesterDate` | Validates kind, range, title |
| `delete_semester_date` | `dateId` | none | Removes one academic date |
| `export_sync_bundle` | none | `SyncBundle` | Schedule-only snapshot + deletion tombstones |
| `export_sync_bundle_since` | `cursor?` | `SyncBundle` | Only records newer than the cursor |
| `merge_sync_bundle` | `SyncBundle` | `SyncMergeSummary` | Transactional LWW merge, preserves newer local changes |
| `device_identity` / `set_device_name` | none / `name` | `DeviceIdentity` | Stable local device identity |
| `start_lan_server` / `stop_lan_server` | none | `LanServerInfo` / none | HTTPS pairing server + one-time code |
| `lan_server_status` | none | `LanServerInfo?` | Running server status for UI |
| `discover_lan_peers` | `timeoutMs?` | `LanDiscovery[]` | mDNS discovery of nearby devices |
| `list_lan_peers` / `remove_lan_peer` | none / `peerId` | `LanPeer[]` / none | Paired devices |
| `pair_lan_device` | `PairLanInput` | `LanPeer` | Fingerprint check + pairing code |
| `sync_lan_peer` | `peerId` | `LanSyncResult` | Pinned-certificate bearer sync |
| `start_mail_service` / `stop_mail_service` | none | service health / none | Windows .NET mail sidecar lifecycle |
| `mail_service_status` | none | `{running, health?}` | Sidecar health/status |
| `mail_service_call` | `method`, `params` | method result | Whitelisted Named Pipe IPC |
| `get_ai_config` / `set_ai_config` | none / `SetAiConfigInput` | `AiConfig` | Windows AI provider + keyring key |
| `analyze_text` | `AnalyzeTextInput` | `AiAnalysisResult` | OpenAI-compatible extraction; pending only |
| `list_activity_suggestions` | `status?` | `ActivitySuggestion[]` | Review queue/history |
| `accept_activity_suggestion` / `reject_activity_suggestion` | `suggestionId` | `ActivitySuggestion` | Explicit review; accept creates event |
| `list_ai_runs` | `limit?` | `AiRun[]` | Hash-only audit |
| `cleanup_ai_data` | `retentionDays` | counts | Removes old reviewed suggestions + AI runs |
| `show_desktop_widget` / `hide_desktop_widget` / `toggle_desktop_widget` | none | `bool` | Windows always-on-top widget window |
| `desktop_widget_visible` | none | `bool` | Widget visibility |
| `open_main_window` | none | none | Focus main window from widget |
| `write_android_widget_snapshot` | snapshot | none | Android-only widget JSON bridge |
| `parse_sis_text_command` | `text` | `SisParseResult` | Pure parser; never writes to SQLite |
| `import_sis_courses` | `{ semesterId, courses }` | `ImportSummary` | Explicit user-confirmed import; duplicate codes skipped |
| `list_events` | `semesterId?` | `CalendarEvent[]` | Calendar events for one semester or all |
| `create_event` | `CreateEventInput` | `CalendarEvent` | RFC 3339 validation and event-type whitelist |
| `update_event` | `UpdateEventInput` | `CalendarEvent` | Revalidates fields and preserves completion state |
| `set_event_completed` | `{ eventId, completed }` | none | Persists completion state |
| `delete_event` | `eventId` | none | Local deletion only |
| `parse_canvas_ics_command` | `text` | `CanvasParseResult` | Pure ICS parser; no DB writes |
| `import_canvas_ics` | `text` | `CanvasImportSummary` | UID upsert; preserves submission status |
| `list_canvas_deadlines` | `includeCancelled?` | `CanvasDeadline[]` | Cancelled items hidden by default |
| `set_canvas_submission` | `{ deadlineId, submitted }` | none | Local status only; never submits to Canvas |
| `get_canvas_feed_status` | none | `CanvasFeedStatus` | Returns host/last-sync metadata only; never the URL |
| `save_canvas_feed_url` | `url` | `CanvasFeedStatus` | Validates HTTPS, stores in Windows Credential Manager |
| `clear_canvas_feed_url` | none | `CanvasFeedStatus` | Removes credential and sync timestamp |
| `set_canvas_feed_refresh_minutes` | `minutes` | `CanvasFeedStatus` | 0 disables automatic refresh; max 1440 |
| `sync_canvas_feed` | none | `CanvasFeedSyncResult` | Fetches/imports ICS; URL stays inside Rust |

Rules:

- The frontend never opens SQLite directly.
- The frontend receives only structured schedule data.
- Tokens, email bodies, and raw AI prompts must never cross this IPC boundary.
- The Canvas feed URL is a credential. It is stored in Windows Credential Manager via `keyring`,
  never returned by `get_canvas_feed_status`, never logged, and never placed in SQLite or sync
  payloads. Android does not expose feed-URL configuration; it keeps pasted-ICS import.
- A Windows-only background task checks the configured refresh interval every minute and emits
  `canvas-feed-synced` / `canvas-feed-sync-failed` events containing only non-secret data.
- New commands must be added to `generate_handler!` and the capability model reviewed.

### Windows mail sidecar

Microsoft 365 email is owned by `windows-mail-service`, a .NET 10 process started by Tauri. Tauri
talks to it over a per-user Named Pipe (`PipeOptions.CurrentUserOnly`) with versioned JSON Lines.
Email bodies, attachments and tokens are never passed through the webview. The service implements
lifecycle, health, public client configuration, MSAL device-code authentication, DPAPI token
persistence, IMAP envelope-metadata caching, cache statistics and metadata retention cleanup. Full
message bodies, attachments, background sync, AI and raw-AI retention cleanup remain to be
implemented. See [MAIL_IPC.md](MAIL_IPC.md).

## 4. Database v9

Database path: Tauri `app_data_dir()/course_planner.sqlite3`.

| Table | Purpose |
|---|---|
| `schema_migrations` | Applied migration versions |
| `semesters` | Semester metadata and archive flag |
| `courses` | Course metadata owned by a semester |
| `class_sessions` | Recurring class sessions, including `teaching_weeks` patterns |
| `schedule_exceptions` | Per-occurrence cancellation, move or make-up; original rule untouched |
| `semester_dates` | Holidays, special teaching days, exam periods and academic dates |
| `sync_deletions` | Tombstones for deleted synchronized entities |
| `lan_peers` | Paired device identity, certificate, address and token hash |
| `ai_activity_suggestions` | Candidate AI activities awaiting explicit review |
| `ai_runs` | Hash-only AI audit records |
| `calendar_events` | Personal/confirmed events and completion state |
| `canvas_deadlines` | Canvas feed deadlines and manual submission state |
| `app_settings` | Key/value preferences, active semester |

`class_sessions.teaching_weeks` stores one of `all`, `odd`, `even`, or a canonical range list such as
`1-3,5-7,9`. The calendar projection computes the semester week number from the semester start date
and filters occurrences before rendering. Migration v3 normalizes legacy `[]` values to `all`.
Course edits send existing session IDs; retained sessions are updated in place so schedule exceptions
remain attached, while only removed sessions are deleted (cascading their exceptions).
Migration v4 adds `schedule_exceptions`, which is applied after recurring occurrences are expanded;
a cancelled exception removes the occurrence, moved replaces it, and make-up adds an extra one.
Migration v5 adds `semester_dates`; holidays suppress recurring course occurrences unless the same
date is also a special teaching day, and academic date ranges render as all-day calendar items.
Migration v6 adds `sync_deletions` and the schedule-only `SyncBundle` merge commands. Network
pairing/transport is layered on top and must never include email, credentials or raw AI data.
Migration v7 adds `lan_peers`. The Windows HTTPS server uses a generated self-signed certificate,
one-time pairing codes, full-fingerprint confirmation, hashed bearer tokens and certificate pinning;
see [LAN_SYNC.md](LAN_SYNC.md). Migration v8 adds `lan_peers.sync_cursor`; sync requests carry a
`since` cursor and clients apply a five-minute overlap before merging idempotently. Migration v9 adds
AI candidate suggestions and hash-only audit runs; see [AI_REVIEW.md](AI_REVIEW.md).

Deleting a semester is explicit and confirmed. It removes the semester, its courses/sessions and its
calendar events in one transaction, while Canvas deadlines remain global and unaffected.

The migration runner applies ordered SQL migrations transactionally and records each version.
Future migrations append to the array; existing migrations are immutable.

Windows-private tables (email cache, attachments, raw AI records, tokens) must not be added to the
shared mobile database. They belong in a separate Windows-only database or a separately guarded
migration set that Android builds cannot compile or access.

## 5. Security and capability model

Current capability:

```json
{
  "windows": ["main"],
  "permissions": ["core:default"]
}
```

No filesystem, shell, HTTP, or opener permission is granted to the frontend. Database access is
server-side Rust. CSP also restricts remote scripts and connections.

When adding native features:

- Add a narrow command or plugin command rather than broad permissions.
- Keep OAuth tokens/API keys in Windows Credential Manager/DPAPI or the .NET sidecar.
- Validate all IPC inputs in Rust.
- Keep LAN sync TLS-authenticated and paired; never trust a network based on subnet alone.

## 6. UI system

Material 3 Expressive is implemented through semantic CSS variables in
`src/styles/tokens.css`:

- Primary/secondary/tertiary roles, surfaces, outlines, error roles.
- Light and dark palettes with a system-following preference.
- Expressive radii, motion curves, and typography scale.
- Responsive desktop sidebar and mobile bottom navigation.
- Completion is represented by both strikethrough and status styling, not color alone.
- A Windows-only second webview renders a transparent always-on-top desktop widget; it shares the
  React bundle and projects course occurrences through the same calendar logic. See
  [DESKTOP_WIDGET.md](DESKTOP_WIDGET.md).
- Android uses a native `AppWidgetProvider` reading a JSON snapshot written by Rust while the app is
  active; see [ANDROID_WIDGET.md](ANDROID_WIDGET.md). It is source/compile verified, not APK-verified
  yet.

## 7. Next modules

1. Course and class-session commands + UI.
2. SIS text parser in Rust with fixtures and tests.
3. Canvas ICS parser, UID dedupe, submission-state preservation.
4. Full day/month/agenda calendar views and completion state.
5. LAN pairing/sync (TLS, device identity, incremental changes).
6. Windows .NET Microsoft 365 sidecar with named-pipe IPC.
7. Windows AI review workflow and retention cleanup.
8. Windows floating widget and Android Kotlin AppWidget.
