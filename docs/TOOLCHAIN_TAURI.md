# Tauri 2 Toolchain

> Current approved stack: Tauri 2 + React + TypeScript + Rust + SQLite.  
> Flutter is not used by the application. See [MIGRATION_TO_TAURI.md](MIGRATION_TO_TAURI.md).

## Installed components

| Component | Version / path |
|---|---|
| Node.js | 26.8.1; npm 11.19.0 |
| Rust | 1.100.1, `stable-x86_64-pc-windows-msvc` |
| Rust Android targets | `aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android`, `x86_64-linux-android` |
| Tauri CLI | 2.13.0, npm dev dependency `@tauri-apps/cli` |
| Tauri API | 2.13.0, `@tauri-apps/api` |
| Tauri Rust crate | 2.13.0, `wry` 0.58.2, `tao` 0.38.0 |
| React | 19.x |
| TypeScript | 6.x |
| Vite | 8.x |
| SQLite | `rusqlite` 0.43 with bundled SQLite |
| HTTP | `reqwest` 0.12 with rustls (Canvas ICS fetch) |
| Windows secret storage | `keyring` 3 with `windows-native` (Credential Manager) |
| LAN HTTPS | `axum` 0.8, `axum-server` 0.9 (rustls), `rcgen` 0.14 |
| Hashing/network info | `sha2` 0.11, `hex` 0.4, `local-ip-address` 0.6 |
| Windows mail service | .NET SDK 10.0.404 (sidecar project `windows-mail-service`) |
| Mail auth / IMAP | `Microsoft.Identity.Client` 4.92, `MailKit` 5.0 |
| Mail cache / token protection | `Microsoft.Data.Sqlite` 11.0, `System.Security.Cryptography.ProtectedData` 11.0 |
| LAN discovery | `mdns-sd` 0.22 (`_courseplanner._tcp.local.`) |
| Windows C++ | Visual Studio Build Tools 2022 17.14, Windows SDK 10.0.26100 |
| Android SDK | API 36, build-tools 36.0.0 |
| Android NDK | 28.2.13676358 |
| JDK | Temurin 17.0.20.1 |
| WebView2 | Installed (Edge WebView2 runtime) |

## Environment

```text
ANDROID_HOME      = C:\Users\ChaunSh\AppData\Local\Android\Sdk
ANDROID_SDK_ROOT  = C:\Users\ChaunSh\AppData\Local\Android\Sdk
JAVA_HOME         = C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot
NDK_HOME          = C:\Users\ChaunSh\AppData\Local\Android\Sdk\ndk\28.2.13676358
```

`NDK_HOME` must be set before `tauri android init` / `tauri android build`. If Tauri reports
that it cannot find the NDK, verify this value and that
`...\ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64` exists.

## Development commands

```powershell
npm install
npm run tauri dev          # Windows desktop development
npm run tauri build        # Windows production build + installer

npm run tauri android init
npm run tauri android dev  # Android development
npm run tauri android build -- --apk  # Android APK
```

## Windows WebView2 integrity requirement

If DSH/sandbox ACL provisioning marks the workspace or exe as
`Mandatory Label\Low Mandatory Level`, the built exe starts a low-integrity WebView2 process and
fails with `Access denied` / `0x800700AA` / `0x8000FFFF`. This is not a Tauri or WebView2 runtime
failure. Restore the label from an elevated PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fix-windows-webview-integrity.ps1
```

The script only changes the integrity label to Medium. It does not modify file contents or add
broad ACL permissions. After the fix, `src-tauri\target\release\course-planner.exe` starts with the
React UI and creates the SQLite database.

## Verification status

- [x] Windows `tauri build` and NSIS installer generated
- [x] Windows interactive runtime — verified; if sandbox marks the repo Low integrity, run
  `scripts/fix-windows-webview-integrity.ps1`, see [QA_REPORT.md](QA_REPORT.md)
- [x] Android `tauri android init`
- [x] Android aarch64 debug APK
- [x] Android aarch64 signed release APK (dev keystore)
- [ ] Android runtime on emulator/device
- [ ] Windows floating widget
- [ ] Android native AppWidget
- [ ] Microsoft 365 .NET sidecar
- [ ] LAN synchronization

The frontend production build (`npm run build`) and Rust backend tests are validated separately
before platform packages are generated.

