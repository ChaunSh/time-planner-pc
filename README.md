# Time Planner PC

Windows desktop build of Course Planner, built with Tauri 2, React 19, TypeScript and Rust.

## Requirements

- Node.js + npm
- Rust toolchain with the MSVC target
- Visual Studio Build Tools / WebView2 runtime
- .NET 10 SDK for the Windows mail sidecar

## Development

```powershell
npm install
npm run dev
```

Run the desktop shell:

```powershell
npm run tauri dev
```

## Build

Publish the self-contained mail sidecar first:

```powershell
pwsh -File scripts/publish-mail-sidecar.ps1
```

Then build the installer:

```powershell
npm run tauri build -- --bundles nsis
```

The Windows platform entry point is fixed to `src/platform/windows.tsx`; Android
sources and the Android project are kept in the separate Android repository.
