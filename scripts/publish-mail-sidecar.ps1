param(
    [string]$Configuration = "Release",
    [string]$Runtime = "win-x64"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$project = Join-Path $root "windows-mail-service"
$output = Join-Path $root "src-tauri/resources/mail-service"

Write-Host "Publishing Windows mail sidecar (self-contained single file)..."
dotnet publish $project `
    -c $Configuration `
    -r $Runtime `
    --self-contained true `
    -p:PublishSingleFile=true `
    -p:IncludeNativeLibrariesForSelfExtract=true `
    -p:DebugType=None `
    -p:DebugSymbols=false `
    -o $output

if (-not (Test-Path (Join-Path $output "CoursePlanner.MailService.exe"))) {
    throw "Sidecar executable was not produced."
}
Write-Host "Sidecar ready at $output/CoursePlanner.MailService.exe"
