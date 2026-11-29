# QA and Build Report

Date: 2026-11-29 (Asia/Shanghai)  
Scope: Tauri 2 migration foundation, Windows/Android build and Windows runtime verification.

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
| Vite production bundle | `npm run build` | Pass, 59 modules |
| Rust compile | `cargo check` | Pass |
| Rust tests | `cargo test` | 34 passed, 0 failed |
| Windows mail service | `dotnet build -c Release` | Pass, 0 warnings |
| Android Rust target | `cargo check --target aarch64-linux-android` | Pass, no APK |
| Android widget Kotlin/resources | `:app:compileUniversalDebugKotlin` | Pass, no APK |
| Android lint | `:app:lintUniversalDebug` | Pass after removing Leanback/TV manifest requirements |
| Android debug build | `tauri android build -d --apk --target aarch64` | Pass |
| Android release build | `tauri android build --apk --target aarch64` | Pass |
| Android signature verification | `apksigner verify --verbose` | v2 and v3 verified |
| Windows release build | `tauri build --bundles nsis` | Pass |
| Windows installer | NSIS | Generated |

Rust tests cover:

- Migration idempotency and all v9 tables.
- v1 → v9 upgrade preserves an existing semester row.
- Semester insert/list/dashboard counts.
- Semester update, first-semester auto-activation, active switching, archive/unarchive and delete.
- Teaching-week patterns: every week, odd, even, normalized custom ranges, and invalid inputs.
- Schedule exceptions: cancelled/moved creation, duplicate rejection, list and delete.
- Course edits retain existing session IDs and their schedule exceptions; removing sessions cascades
  only those sessions' exceptions.
- Academic dates: holiday/exam creation, list, invalid range rejection, delete.
- Synchronization core: snapshot export/merge across two databases, idempotent same-timestamp merge,
  newer-local conflict preservation, event deletion tombstone and semester deletion tombstone.
- LAN device identity stability and paired-peer/token-hash registry.
- Incremental bundle export filters by cursor; unchanged entities are omitted.
- AI JSON validation, code-fence handling, invalid time ranges, HTTPS-only provider URLs, suggestion
  storage and hash-only audit storage.
- AI cleanup deletes old reviewed suggestions and audit runs while keeping old pending suggestions.
- LAN pairing requires the matching certificate fingerprint; the client recomputes SHA-256 from the
  certificate PEM and rejects both a wrong fingerprint and an advertised-fingerprint mismatch.
- Manual course creation with multiple sessions, transactional update, delete, and time/weekday validation.
- Invalid date range and duplicate semester rejection.
- SIS single course / multiple courses / multiple sections.
- Missing instructor, classroom and schedule warnings.
- Different date formats and duplicate block detection.
- SIS import into SQLite and duplicate import skipping.
- Calendar event create/list/complete/delete and invalid time-range rejection.
- Canvas ICS valid feed, all-day dates, IANA time zones, duplicate UID and cancellation.
- Canvas re-import preserving manual submission status.
- Canvas feed URL accepts HTTPS only and rejects relative/userinfo/insecure URLs.
- Windows Credential Manager write/read/delete round-trip for the Canvas feed secret.

## 3. Release artifacts

| Artifact | Size | Notes |
|---|---:|---|
| `release/CoursePlanner-0.1.0-windows-x64-setup.exe` | 2.53 MiB | NSIS installer |
| `release/CoursePlanner-0.1.0-android-arm64-release.apk` | 10.79 MiB | aarch64, dev-signed for testing |

Checksums: `release/SHA256SUMS.txt`.

These packaged artifacts were produced before the Tauri 2.13 upgrade and the Canvas calendar-view
integration. Per the current instruction, Windows installers and Android APKs are not regenerated
until the overall target is complete. The Windows exe is compiled and verified from source.

The Android release APK is signed with a **local development keystore**, not a production release
key. Replace the signing configuration before public distribution.

## 4. Windows WebView2 startup issue — resolved

The Windows executable and installer initially crashed while creating WebView2. The cause was
**not** a broken system WebView2 runtime. It was a workspace integrity-label problem introduced by
sandbox ACL provisioning:

- `D:\Develop\ClassScheduleApp` and the built exe were marked
  `Mandatory Label\Low Mandatory Level`.
- A low-integrity executable starts a low-integrity WebView2 process, which cannot open the normal
  user profile and fails with `Access denied` / `0x8000FFFF` / `0x800700AA`.
- The same exe copied to the Desktop (Medium integrity, no low label) started correctly.

Fix (administrator PowerShell, repository script provided):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fix-windows-webview-integrity.ps1
```

The script runs `icacls <repo> /setintegritylevel Medium /T /C`. It does not alter file contents,
DACL ownership, or add broad package permissions. Only the integrity label is restored.

Verification after the fix:

- The full Tauri app starts from `src-tauri\target\release\course-planner.exe`.
- Window title `Course Planner`, process responsive.
- React UI rendered (verified by desktop screenshot).
- SQLite database created at
  `%APPDATA%\com.courseplanner.desktop\course_planner.sqlite3`.
- No `msedgewebview2` crash event on successful startup.
- Canvas deadline projection into the Week view was verified with a temporary seeded deadline
  (all-day row); the test rows were removed afterward.
- Canvas feed commands were exercised through the WebView2 debug protocol: HTTP was rejected,
  an HTTPS test URL was stored in Windows Credential Manager, status returned only its host,
  connection failure produced an actionable error, and the credential was removed.
- The Canvas feed card rendered with a password-type URL field and automatic-refresh selector.
- Semester lifecycle was exercised through the running Tauri app: create, automatic first
  activation, edit, archive (active pointer cleared), reject activating an archived semester,
  unarchive, set active and delete. The temporary test semester was removed.
- Manual course lifecycle was exercised through the running Tauri app: create with one session,
  list/dashboard counts, update name/room, and confirm the recurring session rendered in the Week
  calendar at the correct day/time. Test data was removed.
- Event editing was exercised through the running Tauri app: clicking a Week event opened the edit
  dialog with populated title, type and times; backend update moved it and preserved completion
  state. Test data was removed.
- Odd-week filtering was verified through the running Tauri app: the course appeared in week 13,
  disappeared in week 14, and reappeared in week 15. Custom week fields are exposed in the course
  session editor. Test data was removed.
- Schedule exceptions were verified through the running Tauri app: cancellation produced 0 events
  in week 13, a moved occurrence produced 1 event in week 14, and a make-up added a second event in
  week 15. The exception dialog rendered session, date, type and note fields. Test data was removed.
- Academic dates were verified through the running Tauri app: a Monday holiday removed the course
  and showed a holiday all-day chip; adding a special teaching day on the same date restored the
  course while keeping both chips. The academic dates dialog rendered all four types. Test data was
  removed.
- Course/session linkage was verified through the running Tauri app: editing a course with an
  existing session ID updated the room/name while the cancelled occurrence exception remained
  attached. Test data was removed.
- Sync bundle commands were verified through the running Tauri app: export contained the schedule
  arrays and no private data; merging the same snapshot was idempotent; deleting a semester produced
  a tombstone. Test data was removed.
- LAN transport was verified in both directions: a Python TLS peer completed `/info`, one-time-code
  `/pair` and bearer `/sync` against the Tauri server; the Tauri client paired with a Python HTTPS
  peer only with the correct fingerprint, rejected a wrong fingerprint, and imported the peer's
  schedule bundle. All test peers and data were removed.
- The Settings LAN card rendered device name, server status, addresses, port, full fingerprint,
  pairing code, peer list and sync controls.
- Incremental sync was verified through the running Tauri app: after a full bundle, updating one
  semester produced a delta containing only that semester; the unchanged event was not resent.
- The Windows mail sidecar was verified over its Named Pipe: health, config, auth status, retention
  read and shutdown all returned valid JSON. The Tauri bridge started/stopped the service, reported
  its real dynamic pipe name, and the Settings card displayed service version, protocol, auth status
  and retention controls. The UI explicitly reports that OAuth/IMAP is not implemented.
- Mail service configuration and retention were exercised without any mailbox data; no email, token
  or attachment was created or stored.
- MSAL device-code and IMAP paths were exercised only on unauthenticated/error cases: missing
  configuration, “Sign in first”, and invalid client configuration produced safe errors without
  tokens. A real Microsoft 365 login/IMAP fetch was not executed because no tenant/client ID or
  account was available; this remains unverified and is not claimed as working.
- SQLite mail metadata cache and retention were verified with seeded rows: one old and one recent
  record; cleanup deleted exactly the old record and kept the recent one. Test rows and metadata were
  removed afterward.
- DPAPI token-cache persistence could not be exercised without a successful sign-in; the code path
  compiles, but persistence across a real session is unverified.
- AI activity extraction was verified end-to-end against a local OpenAI-compatible mock, not a real
  hosted provider: two pending suggestions were stored, accepting one created a calendar event and
  linked its ID, rejecting the other created no event, and a success audit run stored hashes only.
  The test key, suggestions, runs and events were removed afterward.
- The Windows desktop widget was opened as a separate 360 × 404 WebView, displayed the next event,
  later-today events and semester name, and hid through its command while the main window stayed
  usable. Test events and semester were removed afterward.
- The widget initially deadlocked when created from a synchronous command; switching the window
  commands to async fixed it and the second webview loaded correctly.
- Android AppWidget source compiled through Kotlin/resource tasks and the Android Rust target passed
  `cargo check`; no APK was assembled, so launcher rendering, 30-minute refresh, resize and reboot
  behavior remain unverified.
- Android lint initially failed on the generated TV Leanback banner/touchscreen declarations. The
  unused TV launcher was removed, touchscreen/RTL were declared explicitly, and lint then passed with
  warnings only.
- Standalone Gradle native-lib merging is not a supported Tauri path: `rustBuildArm64Debug` requires a
  running `tauri android build/dev` CLI options server. It failed with the expected missing
  `cli-options-server.json`; final APK generation must go through the Tauri CLI.
- The product version was bumped to 0.2.0; the Windows app reported 0.2.0 and the bundled sidecar
  reported service version 0.2.0 over its Named Pipe.
- Android LAN source now shares the LAN UI and uses app-private 0600 files for TLS material/tokens;
  `cargo check --target aarch64-linux-android` passes. This is not Android Keystore-backed and has not
  been APK/device verified.
- Windows LAN regression after the secure-store refactor: server started with the same device
  identity/fingerprint and stopped normally.
- The .NET sidecar was published as a self-contained single-file executable (79,855,672 bytes) and
  copied by the unbundled Tauri build into `target/release/resources/mail-service/`. Starting the
  mail service from that release exe returned protocol version 1 and stopped cleanly, confirming the
  production resource resolver path.
- Windows-only resource configuration was split into `tauri.windows.conf.json` so the Android bundle
  does not include the Windows sidecar; the split still needs a final Windows installer/APK build
  check.
- Cached email → AI was verified with a seeded body row and the local OpenAI-compatible mock:
  `list_cached_mail` exposed the cached message, `analyze_cached_email` read its body through the
  named pipe, produced email-sourced suggestions, and accepting one created an event. The seeded
  email, suggestions, runs and event were removed afterward.
- Background sync scheduling was verified at the IPC level without an account: `get_sync_status`
  reported the interval, no last sync and the next attempt; changing the interval to 20 minutes was
  persisted; cleanup returned zero deletions. Actual signed-in background IMAP sync remains
  unverified because no Microsoft account was available.
- mDNS discovery was verified with a temporary advertised `_courseplanner._tcp.local.` service; the
  Tauri discovery command and Settings UI returned ID, name, address, port and fingerprint, and the
  “Use” action filled the pairing form.

**Status: Windows build + interactive runtime = verified on this host.**

## 5. Android limitation

The APK was built and signature-verified, but no Android emulator image/AVD or physical device is
available in this session, so runtime UI and native widget behavior are not yet tested on Android.

Next action:

1. Install an Android 36 system image or connect a device.
2. Install the signed APK.
3. Verify SQLite creation, semester creation, and UI navigation.

## 6. Known warnings

- The application identifier is now `com.courseplanner.desktop`, avoiding the previous `.app`
  suffix warning.
- Android Gradle uses Tauri's generated legacy AGP compatibility settings; warnings are from the
  generated project/Tauri plugin, not app code.
- Gradle/Kotlin incremental caching is disabled in the generated Android project because the Tauri
  sources are on C: while the project is on D:, which caused Kotlin cache path assertion failures.
