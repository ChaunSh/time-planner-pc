# Implementation Status (v0.2.0 source)

Updated after Round 27. This is a readiness matrix, not a claim that the v0.2 specification is fully
verified.

## Verified

| Area | Evidence |
| --- | --- |
| Tauri 2.13 / React 19 / TypeScript / Rust | Windows exe built and launched repeatedly |
| SQLite schema v9 | 34 Rust tests, fresh create, v1→v9 data-preservation upgrade |
| Semesters/courses/sessions/exceptions/academic dates | CRUD + E2E calendar verification |
| SIS parser and import | Rust tests |
| Calendar Week/Day/Month/Agenda | Runtime verified |
| Canvas ICS import/deadlines | Parser tests + runtime views |
| LAN Windows | HTTPS pairing (code + recomputed fingerprint), token hash, mTLS-pinned client, incremental sync, tombstones, mDNS; Python TLS peer and Tauri client verified |
| Windows mail sidecar | Named Pipe health/config/auth status; MSAL device-code code path; IMAP metadata/body fetch; DPAPI token cache; scheduled sync; SQLite cache; retention; self-contained bundled resource started from release exe |
| AI review | OpenAI-compatible extraction, text + cached-email pipeline, pending suggestions, explicit accept/reject, hash-only audit, cleanup; verified with local mock |
| Windows desktop widget | Transparent always-on-top second webview with today's data, hide/show, position persistence |
| Android source compile | `cargo build --target aarch64-linux-android --release` linked `libcourse_planner_lib.so` (16,296,216 bytes); Kotlin/resources `:app:compileUniversalDebugKotlin`; `:app:lintUniversalDebug` passes |
| Version | App and bundled mail sidecar both report 0.2.0 |
| Android AppWidget source | Provider/layout/manifest, snapshot bridge, app-alive 5s refresh |
| Android LAN source | App-private 0600 TLS/token files, LAN UI, permissions, Android-target compile |

## Not verified / not implemented

| Item | State |
| --- | --- |
| Real Microsoft 365 sign-in and live IMAP | Unverified; no tenant/client ID/account available |
| Android runtime/device | No APK/device run; widget, LAN, permissions untested |
| Android Keystore-backed secrets | Not implemented; app-private files only |
| Attachments | Not downloaded or cached |
| AI PDF processing | Not implemented |
| QR pairing / replay nonce / conflict-review UI | Not implemented |
| Final Windows NSIS installer | Not generated per instruction |
| Final Android APK | Not generated per instruction |
| Real hosted AI provider | Not called |
| Android AppWidget system refresh beyond app process | 30-minute fallback only |

## Build artifacts (current)

- Windows executable: `src-tauri/target/release/course-planner.exe`
- Windows sidecar resource: `src-tauri/target/release/resources/mail-service/CoursePlanner.MailService.exe`
- Android Rust library: `src-tauri/target/aarch64-linux-android/release/libcourse_planner_lib.so`
- No NSIS installer, no APK.

## Final packaging gate

`docs/BUILDING.md` documents the commands. Packaging is intentionally deferred until the overall goal
is complete; the remaining external blockers are a real Microsoft tenant/account and an Android
device/APK run.
