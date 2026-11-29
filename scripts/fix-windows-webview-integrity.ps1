#Requires -RunAsAdministrator
<#
Restores the repository's Windows integrity label to Medium.

Why: DSH/sandbox ACL provisioning can mark the workspace (including the built
exe) as "Low Mandatory Level". A low-integrity executable starts a low-integrity
WebView2 process, which cannot open the normal user profile and fails with
"Access denied" / 0x8000FFFF. Tauri itself is fine; the exe copied to a normal
folder starts normally. This script only changes the integrity label; it does
not modify file contents or DACL ownership.
#>
param(
    [string]$Path = (Split-Path -Parent $PSScriptRoot)
)

$resolved = (Resolve-Path -LiteralPath $Path).Path
Write-Host "Restoring Medium integrity label under: $resolved"
& icacls.exe $resolved /setintegritylevel Medium /T /C
if ($LASTEXITCODE -ne 0) {
    throw "icacls failed with exit code $LASTEXITCODE"
}

Write-Host "Checking built executable label..."
$exe = Join-Path $resolved 'src-tauri\target\release\course-planner.exe'
if (Test-Path -LiteralPath $exe) {
    & icacls.exe $exe | Select-String -Pattern 'Mandatory Label'
}

Write-Host "Done. Rebuild/run the app from this workspace."
