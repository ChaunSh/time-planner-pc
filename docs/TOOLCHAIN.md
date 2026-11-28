# Course Planner — Toolchain and Framework Selection (Historical)

> **SUPERSEDED 2026-11-29:** Flutter is no longer an approved technology for Course Planner.
> This document is retained only as a record of the earlier environment audit and is not an
> architectural decision. The current stack is Tauri 2 + React + TypeScript + Rust; see
> [MIGRATION_TO_TAURI.md](MIGRATION_TO_TAURI.md). No Flutter/Dart application code exists in the
> repository.

> Status: development environment setup, 2026-11-29 (Asia/Shanghai)
> Scope: repository audit and toolchain installation only. No product code has been implemented yet.

## 1. Repository audit

The workspace `D:\Develop\ClassScheduleApp` currently contains no application source code:

- No `pubspec.yaml`, `.csproj`, Gradle project, or database schema.
- No Git repository or commit history.
- Only environment-backup text files created by an earlier setup attempt.

Therefore there is no existing stable architecture to preserve. The framework decision below is a new architecture decision for Course Planner v0.2.

## 2. Framework decision (historical, superseded)

> The Flutter selection below is no longer valid. The approved stack is Tauri 2 + React +
> TypeScript + Rust + SQLite. This section is retained only to explain what was previously
> installed and must not be used for new development.

### Selected stack

| Layer | Technology |
|---|---|
| Shared UI and business logic | Flutter 3.50.1 / Dart 3.14 |
| Windows and Android UI | Flutter Material 3 (Material 3 Expressive tokens to be introduced in Phase 1) |
| Local database | SQLite (via Flutter/Dart packages and platform bindings) |
| Windows email background service | C# / .NET 10 (`net10.0`), MSAL.NET, MailKit, local SQLite cache |
| Windows IPC | Versioned named-pipe contract between Flutter Windows and the .NET service |
| Android widget | Native Kotlin/Java AppWidget bridged through a Flutter platform channel |
| Windows floating widget | Flutter multi-window/desktop plugin or a small native Win32 host, decided in Phase 9 |
| Synchronization | TLS + authenticated pairing over LAN; UUID entities and SyncChange log |

### Why Flutter

- One maintained UI codebase for Windows desktop and Android.
- Material 3 is the native design system; Material 3 Expressive tokens and components can be adopted incrementally.
- Strong desktop support on Windows with native build integration.
- Mature SQLite, secure-storage, local-network, and widget plugin ecosystem.
- Shared domain, validation, localization, and sync logic can live in pure Dart and be tested without platform APIs.
- The Windows-only email/AI features can remain isolated in a separate .NET process and native platform channel, which matches the required security boundary.

### Alternatives considered

| Option | Strengths | Why not selected |
|---|---|---|
| .NET MAUI | Excellent Windows/.NET integration; C# everywhere | Android UI ecosystem and Material 3 Expressive support are weaker; desktop widget and calendar custom rendering require more native work |
| React Native | Large ecosystem; fast UI iteration | Windows desktop support is less mature; heavy calendar/desktop widgets require substantial native code; mixed JS/native toolchain |
| Kotlin Multiplatform + Compose Multiplatform | Strong Android/Compose story | Windows desktop target is less mature for this widget-heavy, desktop-first product |
| Electron + web UI | Fast prototyping | Not a native cross-platform mobile solution; poor Android fit; high memory use; conflicts with the product's native widget requirements |

### Key trade-offs

1. Flutter desktop plugins are less uniform than Android plugins. The floating Windows widget may need a small native host or a well-maintained multi-window plugin. This will be prototyped before Phase 9.
2. The email service is deliberately a separate .NET process. This adds IPC and lifecycle complexity, but it enforces the requirement that the UI never owns IMAP connections or OAuth tokens.
3. Android must not contain email/AI code. The Flutter module must use conditional imports or platform-specific packages so those dependencies are absent from the Android build, not merely hidden in the UI.
4. SQLite schema ownership is split: synchronized domain tables are shared; Windows-private tables live only in the Windows database/service. Migrations must enforce this boundary.

## 3. Installed toolchain

| Tool | Version | Location |
|---|---|---|
| Flutter | 3.50.1 stable | `D:\Tools\flutter` |
| Dart | 3.14.0 | `D:\Tools\flutter\bin\cache\dart-sdk` |
| .NET SDK | 10.0.404 | `C:\Program Files\dotnet\sdk\10.0.404` |
| Java | Temurin JDK 17.0.20.1 | `C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot` |
| Android SDK | API 36 / build-tools 36.0.0 | `C:\Users\ChaunSh\AppData\Local\Android\Sdk` |
| Gradle | 9.5.0 (Flutter wrapper cache) | `C:\Users\ChaunSh\.gradle\wrapper\dists\gradle-9.5.0-all` |
| Android NDK | 28.2.13676358 | `C:\Users\ChaunSh\AppData\Local\Android\Sdk\ndk\28.2.13676358` |
| Android CMake | 3.22.1 | `C:\Users\ChaunSh\AppData\Local\Android\Sdk\cmake\3.22.1` |
| Git | 2.56.0 | `C:\Program Files\Git\cmd\git.exe` |
| Node.js | 26.8.1 | WinGet package directory |
| Python | 3.14.7 | `C:\Users\ChaunSh\AppData\Local\Programs\Python\Python314` |
| Visual Studio Build Tools | 17.14 (C++ workload) | `C:\Program Files\Microsoft Visual Studio\2022\BuildTools` |

Android Studio is already installed and detected by Flutter; it is not required for command-line builds.

## 4. Global environment

The following machine-level variables were set and the previous `PATH` was backed up under `D:\Tools\setup`:

```text
ANDROID_HOME      = C:\Users\ChaunSh\AppData\Local\Android\Sdk
ANDROID_SDK_ROOT  = C:\Users\ChaunSh\AppData\Local\Android\Sdk
FLUTTER_ROOT      = D:\Tools\flutter
JAVA_HOME         = C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot
```

`PATH` now contains, in order:

```text
D:\Tools\flutter\bin
C:\Users\ChaunSh\AppData\Local\Android\Sdk\cmdline-tools\latest\bin
C:\Users\ChaunSh\AppData\Local\Android\Sdk\platform-tools
C:\Users\ChaunSh\AppData\Local\Android\Sdk\emulator
D:\Tools\bin
```

Open a new terminal (or restart the editor/IDE) after installation so it inherits the new environment. The currently running DSH process may keep its old environment until restarted.

Flutter configuration is stored in the user profile:

```powershell
flutter config --enable-windows-desktop
flutter config --enable-android
flutter config --jdk-dir "C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot"
```

## 5. Network and proxy note

This machine uses a local proxy at `http://127.0.0.1:7890`. Direct HTTPS may fail certificate-revocation checks when the proxy is active. For command-line downloads in this environment:

```powershell
curl.exe -x http://127.0.0.1:7890 --ssl-no-revoke -L -o <file> <url>
```

The proxy is an environment detail, not an application dependency. Do not commit proxy credentials or bake the proxy into Course Planner.

Android `sdkmanager` downloaded large NDK/system-image ZIPs corruptly through the Java HTTP stack. The workaround used for the NDK was a direct `curl` download plus extraction into the SDK directory. Future large SDK packages should be verified by size/hash before installation.

Gradle's official distribution URL redirects to a GitHub release asset that repeatedly reset in this network. Gradle 9.5.0 was downloaded from the Tencent Cloud mirror and installed into the wrapper cache:

```text
https://mirrors.cloud.tencent.com/gradle/gradle-9.5.0-all.zip
C:\Users\ChaunSh\.gradle\wrapper\dists\gradle-9.5.0-all\aca6g93cdtcf0oapcfka748qh\gradle-9.5.0
```

The APK build used these Java proxy system properties (required for Gradle dependency downloads):

```powershell
$env:GRADLE_OPTS='-Dhttps.proxyHost=127.0.0.1 -Dhttps.proxyPort=7890 -Dhttp.proxyHost=127.0.0.1 -Dhttp.proxyPort=7890'
$env:JAVA_TOOL_OPTIONS=$env:GRADLE_OPTS
```

Do not put the proxy credentials or local mirror settings into application code. They are build-environment configuration only.

`Chrome` is not installed, so `flutter doctor` reports a web-only warning. Course Planner targets Windows and Android; this warning is not a blocker.

## 6. Verification checklist

- [x] `flutter --version` reports Flutter 3.50.1 / Dart 3.14.0.
- [x] `flutter doctor` reports Android toolchain healthy and all licenses accepted.
- [x] `dotnet --version` reports 10.0.404; a console project builds and runs.
- [x] Flutter Windows build: `course_planner_smoke.exe` built successfully in Debug.
- [x] Flutter Android APK build: `app-debug.apk` built successfully (compileSdk/targetSdk 36, minSdk 24).
- [ ] Android emulator image / AVD (optional; system image download was cancelled because it competed with the Visual Studio install).

## 7. Next implementation step

After the smoke builds pass, proceed with Phase 0/1:

1. Initialize the Flutter application at the repository root with `android` and `windows` platforms.
2. Add the shared domain layer, SQLite schema/migrations, localization, theme, and navigation.
3. Add the versioned IPC contract and the .NET mail service skeleton.
4. Keep Windows-private tables and Android synchronization scope separated from day one.
