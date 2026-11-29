# Course Planner

Cross-platform academic calendar and productivity application for **Windows** and **Android**.

> **Stack correction applied:** the approved application framework is **Tauri 2**. The previous
> Flutter toolchain note is retained only as historical context in [docs/TOOLCHAIN.md](docs/TOOLCHAIN.md).
> There is no Flutter/Dart application code in this repository.

## Approved stack

| Layer | Technology |
|---|---|
| Application framework | Tauri 2 |
| Frontend | React + TypeScript + Vite |
| UI | Material 3 Expressive design tokens and React components |
| Backend | Rust |
| Database | SQLite via `rusqlite` (bundled) |
| Windows integrations | Rust/Tauri; .NET companion service for Microsoft 365 later |
| Android integrations | Kotlin/Android native APIs through Tauri plugins later |

## Current foundation

- Tauri 2 shell with explicit capabilities (`core:default` only).
- Rust domain models, versioned SQLite migration runner, and semester CRUD.
- SQLite v1 schema: semesters, courses, class_sessions, calendar_events, canvas_deadlines,
  app_settings.
- Tauri commands: `app_info`, `get_dashboard`, `list_semesters`, `create_semester`,
  `list_courses`, `parse_sis_text_command`, `import_sis_courses`.
- React shell with desktop sidebar/mobile bottom navigation.
- Material 3 Expressive design tokens, light/dark/system themes, zh/en localization.
- Week calendar grid with current-time marker, all-day row, and empty state.
- Day, week, month and agenda calendar views, including the mobile month heatmap.
- Personal event creation, completion toggle, details inspection, editing and deletion.
- SIS text parser (Rust) with multi-course, multi-section, missing-field, date-format and
  duplicate-block handling.
- Semester lifecycle: create, edit, switch active, archive/unarchive, and explicit delete with
  historical semesters retained.
- Manual course CRUD with multiple class sessions, weekday/time validation, classroom, first/last
  dates, teaching-week patterns (every/odd/even/custom ranges), color and notes; course sessions are
  projected into all calendar views.
- Per-occurrence schedule exceptions: cancelled, moved and make-up classes; the original recurring
  rule is never rewritten, and exceptions survive edits to retained class sessions.
- Semester holidays, special teaching days, exam periods and academic dates; holidays suppress
  recurring classes unless overridden by a special teaching day.
- Schedule-only LAN synchronization: versioned snapshots, transactional last-write-wins merge,
  conflict reporting and deletion tombstones.
- LAN pairing over HTTPS: one-time codes, certificate fingerprint confirmation, hashed bearer
  tokens, certificate pinning, manual peer address, mDNS discovery and incremental cursor sync.
  Windows is runtime-verified; Android LAN source uses app-private secure files and is compile-only
  pending an APK/device run and Keystore-backed storage.
- Windows-only .NET 10 mail sidecar: per-user Named Pipe IPC, MSAL device-code authentication with
  DPAPI token persistence, IMAP Inbox metadata + body-text SQLite cache, scheduled background sync,
  retention cleanup and cache statistics. Attachments and real tenant login verification remain
  pending.
- Windows-only AI activity review: OpenAI-compatible extraction from pasted text or cached email
  bodies, API key in Windows Credential Manager, structured pending suggestions, explicit accept/reject,
  calendar event creation only after approval, hash-only audit runs and reviewed-AI cleanup. Hosted
  provider verification remains pending.
- Windows desktop widget: transparent always-on-top next-class card, later-today items, Canvas due
  date, toggle from the top bar and persisted position.
- Android AppWidget source: native `RemoteViews` card fed by a Rust-written JSON snapshot, compiled
  without assembling an APK; launcher runtime is not verified yet.
- SIS import preview and confirmation; imported courses/sessions are persisted to SQLite.
- Canvas Calendar Feed (ICS) parsing with UTC/IANA time zones, all-day dates, UID dedupe and
  cancellation handling.
- Canvas deadline import preview, manual submission status and preservation across re-imports.
- Canvas calendars are added to Week, Day, Month and Agenda views with completion routing back to
  the deadline record.
- Canvas Calendar Feed URL configuration on Windows with Windows Credential Manager storage,
  HTTPS/ICS validation, manual sync, and configurable automatic refresh.
- Generated Windows and Android app icons.

## Development

```powershell
npm install
npm run tauri dev          # Windows desktop development
npm run tauri build        # Windows production build + installer
npm run tauri android init # one-time Android project generation
npm run tauri android dev  # Android development
npm run tauri android build -- --apk --target aarch64
```

The Android build requires:

```text
ANDROID_HOME      = C:\Users\ChaunSh\AppData\Local\Android\Sdk
NDK_HOME          = C:\Users\ChaunSh\AppData\Local\Android\Sdk\ndk\28.2.13676358
JAVA_HOME         = C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot
```

This machine needs the local proxy for Cargo/Gradle downloads:

```powershell
$env:HTTP_PROXY='http://127.0.0.1:7890'
$env:HTTPS_PROXY='http://127.0.0.1:7890'
$env:CARGO_HTTP_PROXY='http://127.0.0.1:7890'
$env:CARGO_HTTP_CHECK_REVOKE='false'
$env:GRADLE_OPTS='-Dhttps.proxyHost=127.0.0.1 -Dhttps.proxyPort=7890 -Dhttp.proxyHost=127.0.0.1 -Dhttp.proxyPort=7890'
```

### Windows WebView2 integrity note

If the Windows app fails to open a WebView2 window with `Access denied` or `0x8000FFFF`, check that
the project folder/exe is not marked `Low Mandatory Level`. DSH sandbox ACL provisioning can set
that label, and a low-integrity exe cannot start a normal WebView2 profile. Run an elevated shell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fix-windows-webview-integrity.ps1
```

This only restores the integrity label to Medium; it does not change file contents or add broad
permissions.

## Verification status

See [docs/QA_REPORT.md](docs/QA_REPORT.md) for the full report and known limitations.

- Frontend TypeScript/Vite production build: **pass**
- Rust `cargo check` and 28 tests: **pass**
- Windows release exe: **built and verified** (Tauri 2.13, React UI, SQLite, Canvas feed)
- Windows installer: **not regenerated** while the overall target is in progress
- Windows startup caveat: workspace integrity must be Medium; use
  `scripts/fix-windows-webview-integrity.ps1` if DSH marks it Low
- Android debug/release APK: previously built; **not regenerated** after the latest source changes
- Android runtime on emulator/device: **not yet tested**

## Repository layout

```text
src/                  React UI, calendar, hooks, services, i18n, styles
src-tauri/            Rust core, SQLite, Tauri config, capabilities
src-tauri/gen/android Tauri-generated Android Gradle project
release/              Current Windows installer and Android release APK
scripts/              Windows runtime/integrity maintenance scripts
docs/                 Architecture, migration plan, toolchain and QA docs
```

## Documentation

- [Migration plan](docs/MIGRATION_TO_TAURI.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Tauri toolchain](docs/TOOLCHAIN_TAURI.md)
- [Canvas feed security](docs/CANVAS_FEED.md)
- [Schedule exceptions](docs/SCHEDULE_EXCEPTIONS.md)
- [Academic dates and holidays](docs/ACADEMIC_DATES.md)
- [Synchronization core](docs/SYNC_CORE.md)
- [LAN pairing and synchronization](docs/LAN_SYNC.md)
- [Windows mail service IPC](docs/MAIL_IPC.md)
- [AI activity review](docs/AI_REVIEW.md)
- [Windows desktop widget](docs/DESKTOP_WIDGET.md)
- Windows mail sidecar is published self-contained and resolved from bundled Tauri resources; see
  [Build and packaging](docs/BUILDING.md). No installer/APK is generated before final completion.
- [Android AppWidget](docs/ANDROID_WIDGET.md)
- [QA report](docs/QA_REPORT.md)
- [Historical Flutter toolchain note](docs/TOOLCHAIN.md) — superseded
