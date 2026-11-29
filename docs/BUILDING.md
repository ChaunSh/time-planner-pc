# Build and Packaging

## Windows executable (current verification mode)

```powershell
pwsh -File scripts/publish-mail-sidecar.ps1
npm run tauri build -- --no-bundle
```

`publish-mail-sidecar.ps1` publishes the .NET mail service as a self-contained single-file
`CoursePlanner.MailService.exe` into `src-tauri/resources/mail-service/`. The file is generated and
gitignored. `tauri.windows.conf.json` includes that directory as a Windows-only bundle resource, so
Android does not embed the 80 MB Windows executable.

At runtime the Rust bridge resolves:

1. `COURSE_PLANNER_MAIL_SERVICE` environment variable;
2. `<resource_dir>/resources/mail-service/CoursePlanner.MailService.exe`;
3. `<resource_dir>/mail-service/...`;
4. `<exe_dir>/mail-service/...`;
5. the development build path.

This path was verified with the unbundled release exe: the sidecar started from the copied resources
and reported protocol version 1.

## Windows installer (only when the overall goal is complete)

```powershell
pwsh -File scripts/publish-mail-sidecar.ps1
npm run tauri build -- --bundles nsis
```

Output: `src-tauri/target/release/bundle/nsis/`. Do not produce the installer until the final goal is
complete per the current instruction.

## Android APK (only when the overall goal is complete)

```powershell
npm run tauri android build -- --apk
```

- Tauri regenerates the Android Rust `jniLibs`; the old prebuilt `.so` must not be trusted for the
  final APK.
- The current source was linked with
  `cargo build --target aarch64-linux-android --release`, producing a 16,296,216-byte
  `libcourse_planner_lib.so`; this is not an APK.
- Android Kotlin/resources currently compile with
  `:app:compileUniversalDebugKotlin` (no APK).
- `:app:lintUniversalDebug` passes after removing the unused Android-TV Leanback launcher and
  declaring touchscreen/RTL explicitly.
- Release signing is optional via `src-tauri/gen/android/key.properties`
  (`storeFile`, `storePassword`, `keyAlias`, `keyPassword`). Without it, the release APK is unsigned
  and must not be distributed; the final build must provide a production keystore.
- Signing uses the local development keystore unless replaced with a production key.
- The Android AppWidget, LAN permissions and secure-file fallback need an APK/device run to verify.
- The Windows mail sidecar is excluded from Android by the platform config split.

## Data preservation

The runtime database is outside the repository:

- Windows: `%APPDATA%\com.courseplanner.desktop\course_planner.sqlite3`
- Windows mail: `%LOCALAPPDATA%\CoursePlannerMail\mail.db`, `msal.cache`, `settings.json`
- Android: app-private Tauri data directory

Packaging must not delete or replace these files. No migration/import from Flutter was required because
no Flutter app data existed in the repository.

## Current restrictions

- No NSIS installer or APK is generated in Rounds 26 and earlier.
- Windows exe and Android target/Kotlin compile checks are allowed and have been used.
- A real Microsoft 365 tenant login and an Android device run remain unverified.
