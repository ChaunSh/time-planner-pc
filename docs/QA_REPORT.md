# QA and Build Report

Date: 2026-11-29 (Asia/Shanghai)  
Scope: Tauri 2 migration foundation, Windows/Android build verification.

## 1. Audit and data migration

- No Flutter/Dart application code, database, or user data existed in the repository before the
  Tauri migration.
- No data migration was required. The new SQLite database is created at runtime by Rust.
- The existing Flutter toolchain and smoke project outside the repository were not reused and are
  not part of the application.

Details: [MIGRATION_TO_TAURI.md](MIGRATION_TO_TAURI.md).

## 2. Automated checks

| Check | Command | Result |
|---|---|---|
| TypeScript type check | `npm run build` (`tsc`) | Pass |
| Vite production bundle | `npm run build` | Pass, 43 modules |
| Rust compile | `cargo check` | Pass |
| Rust tests | `cargo test` | 16 passed, 0 failed |
| Android debug build | `tauri android build -d --apk --target aarch64` | Pass |
| Android release build | `tauri android build --apk --target aarch64` | Pass |
| Android signature verification | `apksigner verify --verbose` | v2 and v3 verified |
| Windows release build | `tauri build --bundles nsis` | Pass |
| Windows installer | NSIS | Generated |

Rust tests cover:

- Migration idempotency and all v1 tables.
- Semester insert/list/dashboard counts.
- Invalid date range and duplicate semester rejection.
- SIS single course / multiple courses / multiple sections.
- Missing instructor, classroom and schedule warnings.
- Different date formats and duplicate block detection.
- SIS import into SQLite and duplicate import skipping.
- Calendar event create/list/complete/delete and invalid time-range rejection.
- Canvas ICS valid feed, all-day dates, IANA time zones, duplicate UID and cancellation.
- Canvas re-import preserving manual submission status.

## 3. Release artifacts

| Artifact | Size | Notes |
|---|---:|---|
| `release/CoursePlanner-0.1.0-windows-x64-setup.exe` | 2.56 MiB | NSIS installer |
| `release/CoursePlanner-0.1.0-android-arm64-release.apk` | 10.84 MiB | aarch64, dev-signed for testing |

Checksums: `release/SHA256SUMS.txt`.

The Android release APK is signed with a **local development keystore**, not a production release
key. Replace the signing configuration before public distribution.

## 4. Windows runtime limitation on this host

The Windows executable and installer build successfully. Interactive UI verification is currently
blocked by a **host-level WebView2 renderer crash**:

```text
Faulting application: msedgewebview2.exe
Faulting module:      msedge.dll
Exception code:       0x80000003 (STATUS_BREAKPOINT)
```

Observed with:

- Installed WebView2 Evergreen 158.0.4370.45.
- WebView2 fixed runtime 150.0.4078.83.
- WebView2 fixed runtime 139.0.3405.125.

The crash is reproducible with a blank Tauri window, so it is not caused by the React page or the
Course Planner Rust commands. Microsoft Edge itself launches successfully in headless mode, and
`flutter doctor`/Tauri builds are unaffected because they do not open a WebView2 window.

This corresponds to known WebView2 renderer assertion reports on Windows 11 26H2, for example
[QwenPaw #6427](https://github.com/agentscope-ai/QwenPaw/issues/6427) and
[Microsoft Q&A: Win+S results pane blank on Windows 11 26H2](https://learn.microsoft.com/en-au/answers/questions/6065616/win-s-results-pane-blank-on-windows-11-26h2-inbox).
No application-side workaround has been accepted as a fix.

Recommended next action on the host:

1. Install current Windows 11/WebView2 updates (or repair the WebView2 runtime).
2. Re-test the built Windows installer on a clean Windows 11 machine.
3. Do not treat Windows interactive QA as passed until the WebView2 renderer stays alive.

**Status: Windows build = verified; Windows interactive runtime = blocked by host WebView2.**

## 5. Android limitation

The APK was built and signature-verified, but no Android emulator image/AVD or physical device is
available in this session, so runtime UI and native widget behavior are not yet tested on Android.

Next action:

1. Install an Android 36 system image or connect a device.
2. Install the signed APK.
3. Verify SQLite creation, semester creation, and UI navigation.

## 6. Known warnings

- Tauri warns that the identifier `com.courseplanner.app` ends in `.app`; this is a macOS-specific
  convention warning and does not affect Windows/Android. It can be renamed before release.
- Android Gradle uses Tauri's generated legacy AGP compatibility settings; warnings are from the
  generated project/Tauri plugin, not app code.
- Gradle/Kotlin incremental caching is disabled in the generated Android project because the Tauri
  sources are on C: while the project is on D:, which caused Kotlin cache path assertion failures.
