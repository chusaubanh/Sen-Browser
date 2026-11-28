$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $root
try {
    cargo test
    cargo build --release

    $dist = Join-Path $root "dist\SenBrowser"
    $runtimeDest = Join-Path $dist "runtime\webkit"
    New-Item -ItemType Directory -Force -Path $runtimeDest | Out-Null

    Copy-Item (Join-Path $root "target\release\sen-browser.exe") (Join-Path $dist "sen-browser.exe") -Force

    $runtimeSrc = Join-Path $root "runtime\webkit"
    if (-not (Test-Path (Join-Path $runtimeSrc "WebKit2.dll"))) {
        $pwWebkit = Get-ChildItem "$env:LOCALAPPDATA\ms-playwright" -Directory -Filter "webkit-*" | Select-Object -First 1
        if ($pwWebkit) { $runtimeSrc = $pwWebkit.FullName }
    }
    if (-not (Test-Path (Join-Path $runtimeSrc "WebKit2.dll"))) {
        throw "WebKit2.dll not found. Run .\scripts\setup-webkit.ps1 first."
    }
    Copy-Item "$runtimeSrc\*" $runtimeDest -Recurse -Force
    Write-Host "Packaged Sen Browser to $dist"

    $syncServerDir = Join-Path $root "sync-server"
    if (Test-Path (Join-Path $syncServerDir "Cargo.toml")) {
        Push-Location $syncServerDir
        try {
            cargo test
            cargo build --release
            $syncDist = Join-Path $root "dist\SenSyncServer"
            New-Item -ItemType Directory -Force -Path $syncDist | Out-Null
            Copy-Item (Join-Path $syncServerDir "target\release\sen-sync-server.exe") (Join-Path $syncDist "sen-sync-server.exe") -Force
            Write-Host "Packaged Sen Sync Server to $syncDist"
        } finally {
            Pop-Location
        }
    }
} finally {
    Pop-Location
}
