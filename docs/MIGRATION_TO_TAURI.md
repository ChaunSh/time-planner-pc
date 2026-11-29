# Flutter → Tauri 2 Migration Plan

> Decision date: 2026-11-29  
> Status: Tauri 2 foundation implemented; Windows and Android build verification in progress.

## 1. Audit result

The repository at `D:\Develop\ClassScheduleApp` did **not** contain a Flutter application when this correction arrived.

| Item | Finding |
|---|---|
| Flutter application structure | None. No `pubspec.yaml`, `lib/`, Dart sources, or Flutter platform folders. |
| Implemented product features | None. Only the toolchain report existed under `docs/`. |
| Existing business logic | None in the repository. |
| Existing database schema | None. No SQLite or other database files. |
| Existing UI components | None. |
| Existing platform-specific code | None. |
| Assets and resources | None beyond documentation. |
| Tests and build configuration | None. |
| User data | None. There is no database, export, or settings file to migrate. |

A Flutter SDK and a temporary Flutter smoke project exist outside this repository under `D:\Tools\`. They were environment verification only and are not part of Course Planner. No Flutter runtime, Dart source, or Flutter application shell is used by this project.

**Conclusion:** this is a greenfield Tauri implementation rather than a code/data migration. The mandatory Flutter stop condition is satisfied: no Flutter feature work exists to continue.

## 2. Reusable work

The following prior decisions remain reusable and are carried into Tauri:

- The Course Planner v0.2 product requirements.
- The platform responsibility matrix: Windows and Android, with email/AI restricted to Windows.
- Material 3 Expressive visual direction, light/dark/system themes, and zh/en localization.
- The proposed normalized domain model: Semester, Course, ClassSession, CalendarEvent, CanvasDeadline, AIResult, AIReview, and platform-private tables.
- SIS text-only import and the requirement to port the HKUST parser as an independent, testable module.
- Canvas ICS deadline rules, UID deduplication, and manual submission-state preservation.
- The Windows email/AI privacy boundary and retention policy.
- The requirement that all AI-generated activities enter `PENDING_CONFIRMATION`.

No Dart code, Flutter widget, or Flutter lifecycle code is carried forward.

## 3. Target architecture

```text
React + TypeScript (UI, M3 Expressive, i18n, client state)
        │
        ▼  Tauri IPC commands + explicit capabilities
Rust core (domain models, SQLite, parsing, sync, AI client)
        │
        ├── Windows native module (window effects, floating widget,
        │   notifications, Credential Manager, .NET email sidecar)
        └── Android native module (Kotlin AppWidget, notifications,
            lifecycle bridge)
```

### Repository mapping

| Course Planner capability | Target location |
|---|---|
| Shell, navigation, theme, language | `src/components`, `src/pages`, `src/i18n`, `src/styles` |
| Calendar views | `src/calendar` |
| Tauri client calls | `src/services` and `src/hooks` |
| Domain models | `src-tauri/src/models` |
| SQLite and migrations | `src-tauri/src/database` |
| Tauri commands | `src-tauri/src/commands` |
| SIS parser | `src-tauri/src/services/sis` (planned) |
| Canvas ICS parser | `src-tauri/src/services/canvas` (planned) |
| LAN synchronization | `src-tauri/src/sync` (planned) |
| Windows-only native features | `src-tauri/src/platform/windows` (planned) |
| Android Kotlin bridge/widgets | `src-tauri/gen/android` and a Kotlin plugin module (planned) |
| .NET Microsoft 365 sidecar | `windows-mail-service/` (planned, separate process) |

## 4. Data migration

No migration is required because no prior Course Planner database exists. The new database is created at runtime under the Tauri application data directory:

```text
%APPDATA%\com.courseplanner.desktop\course_planner.sqlite3
```

That path is resolved by Tauri, not hardcoded in the frontend. The SQLite schema is versioned with `schema_migrations`; v8 currently contains:

- `semesters`
- `courses`
- `class_sessions`
- `schedule_exceptions`
- `semester_dates`
- `sync_deletions`
- `lan_peers`
- `calendar_events`
- `canvas_deadlines`
- `app_settings`

Migration v3 normalizes legacy empty teaching-week markers to `all`. Manual sessions can select
every/odd/even/custom teaching weeks; the calendar projection applies the pattern using the semester
start date as week 1.

Windows-private email/AI tables will be added in a separate Windows-only database or a separately guarded migration set. They must never be exposed through Android synchronization or unrestricted frontend IPC.

If a legacy Course Planner database is discovered later, the migration procedure is:

1. Copy it to a timestamped backup and never delete the original.
2. Inspect its schema and record the source version.
3. Create an explicit, tested Rust migration command.
4. Import, verify row counts and representative records, then enable the new database.
5. Keep the backup until the user confirms the new data is correct.

## 5. Current foundation (implemented)

- Tauri 2 application shell with `tauri.conf.json`, capabilities, Rust entry point, and React/Vite frontend.
- SQLite v1 schema and a migration runner.
- Rust domain models for Semester, CalendarEvent, dashboard counts, and app info.
- Tauri commands:
  - `app_info`
  - `get_dashboard`
  - `list_semesters`
  - `create_semester`
- React app shell with desktop sidebar and mobile bottom navigation.
- Material 3 Expressive design tokens, light/dark/system themes, zh/en UI strings.
- Week calendar shell with time grid, today indicator, current-time line, all-day row, and empty state.
- Semester creation flow that persists through Rust into SQLite.
- Minimal capability: `core:default`; the frontend has no filesystem, shell, or network permission.

### Build results

- Windows release executable and NSIS installer generated successfully.
- Android aarch64 debug APK and signed release APK generated; APK v2/v3 signature verified.
- Rust tests: 28 passed (schema migrations, semester lifecycle, course/session CRUD, teaching-week patterns, schedule exceptions, academic dates, event CRUD, Canvas persistence, sync merge/tombstones, LAN identity registry, SIS/ICS parsers, feed URL validation, Windows Credential Manager).
- Windows interactive runtime verified: React UI renders and SQLite is created. An earlier
  `0x8000FFFF`/`Access denied` startup failure was caused by the workspace/exe being labelled
  **Low integrity** by sandbox ACL provisioning; restoring Medium integrity fixed it. See
  [QA_REPORT.md](QA_REPORT.md) and `scripts/fix-windows-webview-integrity.ps1`.

## 6. Migration sequence

| Step | Work | Status |
|---|---|---|
| 1 | Stop Flutter work; confirm no Flutter app/data in repo | Done |
| 2 | Audit and document reusable requirements | Done |
| 3 | Create Tauri 2 + React + TypeScript + Rust foundation | Done |
| 4 | Verify Windows development/production build | Build + installer + interactive runtime verified |
| 5 | Verify Android development/release APK build | Debug + signed release APK pass; device runtime pending |
| 6 | Reimplement semester/course/session management | Semester lifecycle, manual course CRUD, teaching-week patterns, schedule exceptions and academic dates complete |
| 7 | Port SIS parser to Rust with fixtures and tests | Parser + preview/import done; all fixtures passing |
| 8 | Calendar day/week/month/agenda views | Four views + event create/edit/details/delete implemented; course sessions and Canvas deadlines projected into all views |
| 9 | Canvas ICS import and deadline state | ICS parser, UID upsert, cancellation and submission preservation implemented; deadlines projected into all calendar views; Windows feed URL secure storage and automatic refresh implemented |
| 10 | LAN pairing and incremental sync | Windows HTTPS pairing (fingerprint + code), hashed bearer tokens, certificate pinning, mDNS discovery, incremental cursor sync, LWW merge and tombstones implemented; Android transport, QR pairing and conflict-review UI pending |
| 11 | Windows email sidecar, AI, retention | .NET sidecar with MSAL/DPAPI/IMAP metadata cache and metadata retention; AI activity extraction, review UI, hash-only audit, schema v9 implemented; full email bodies/attachments, background sync, AI email piping, raw-AI cleanup and real tenant login pending |
| 12 | Windows widget and Android AppWidget | Windows always-on-top widget verified; Android AppWidget source/Kotlin resources compile with a JSON snapshot bridge, but no APK/device runtime verification yet |

## 7. Risks and controls

| Risk | Control |
|---|---|
| Tauri Android NDK/Gradle mismatch | Pin a tested NDK/Gradle combination; verify both debug and release builds in CI and locally. |
| Windows floating widget needs native window behavior | Use a Windows-specific Rust/Tauri window implementation; keep it out of Android. |
| Android AppWidget cannot render the WebView | Implement the widget in Kotlin with native RemoteViews and a local data bridge. |
| Email/AI leakage into Android | Keep those modules in a Windows-only sidecar and a separate database; gate dependencies by target. |
| Large calendar custom rendering in WebView | Use semantic React components and virtualize only when necessary; prioritize readability. |
| IPC overexposure | Whitelist explicit commands, keep database access in Rust, never expose tokens or raw email data. |

## 8. Non-negotiable invariants

1. The application framework is Tauri 2.
2. The frontend is React + TypeScript.
3. Rust owns shared business logic and SQLite access.
4. Flutter/Dart is not part of the application.
5. Windows and Android both remain required targets.
6. Android uses native Android AppWidget APIs, not a WebView widget.
7. Email bodies, OAuth tokens, and raw AI data never synchronize to Android.
8. AI-generated activities never enter the confirmed calendar without explicit confirmation.
