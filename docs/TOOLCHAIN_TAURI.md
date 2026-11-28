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
| React | 19.x |
| TypeScript | 6.x |
| Vite | 8.x |
| SQLite | `rusqlite` 0.43 with bundled SQLite |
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

## Verification status

- [x] Windows `tauri build` and NSIS installer generated
- [ ] Windows interactive runtime — host WebView2 renderer crash, see [QA_REPORT.md](QA_REPORT.md)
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

