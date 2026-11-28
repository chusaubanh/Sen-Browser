param([string]$InnoSetupCompiler)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot 'webkit-runtime.ps1')
$root = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $root
try {
    $runtimeSrc = Join-Path $root "runtime\webkit"
    Assert-SenWebKitRuntime $runtimeSrc
    cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw 'Browser tests failed' }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Browser build failed' }

    $dist = Join-Path $root "dist\SenBrowser"
    $runtimeDest = Join-Path $dist "runtime\webkit"
    New-Item -ItemType Directory -Force -Path $runtimeDest | Out-Null

    Copy-Item (Join-Path $root "target\release\sen-browser.exe") (Join-Path $dist "sen-browser.exe") -Force

    Copy-Item "$runtimeSrc\*" $runtimeDest -Recurse -Force
    Assert-SenWebKitRuntime $runtimeDest
    Write-Host "Packaged Sen Browser to $dist"

    $release = Join-Path $root 'dist\release'
    $browser = Join-Path $release 'browser'
    $scripts = Join-Path $browser 'scripts'
    New-Item -ItemType Directory -Force -Path $scripts | Out-Null
    Copy-Item (Join-Path $dist 'sen-browser.exe') $browser -Force
    Copy-Item 'Start-Sen.cmd', 'README.md', 'README.vi.md' $browser -Force
    Copy-Item 'scripts/start-windows.ps1', 'scripts/webkit-runtime.ps1', 'scripts/agent-mcp.mjs', 'scripts/setup-ubo.ps1' $scripts -Force
    Copy-Item 'scripts/ubo' $scripts -Recurse -Force
    tar.exe -a -cf (Join-Path $release 'SenBrowser-Windows-x64.zip') -C $browser sen-browser.exe Start-Sen.cmd README.md README.vi.md scripts
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the browser archive' }
    if ($InnoSetupCompiler) {
        & $InnoSetupCompiler (Join-Path $PSScriptRoot 'sen-browser.iss')
        if ($LASTEXITCODE -ne 0) { throw 'Could not build the Windows installer' }
    }

    $syncServerDir = Join-Path $root "sync-server"
    if (Test-Path (Join-Path $syncServerDir "Cargo.toml")) {
        Push-Location $syncServerDir
        try {
            cargo test --locked
            if ($LASTEXITCODE -ne 0) { throw 'Sync server tests failed' }
            cargo build --locked --release
            if ($LASTEXITCODE -ne 0) { throw 'Sync server build failed' }
            $syncDist = Join-Path $root "dist\SenSyncServer"
            New-Item -ItemType Directory -Force -Path $syncDist | Out-Null
            Copy-Item (Join-Path $syncServerDir "target\release\sen-sync-server.exe") (Join-Path $syncDist "sen-sync-server.exe") -Force
            tar.exe -a -cf (Join-Path $release 'SenSyncServer-Windows-x64.zip') -C $syncDist sen-sync-server.exe
            if ($LASTEXITCODE -ne 0) { throw 'Could not create the sync server archive' }
            Write-Host "Packaged Sen Sync Server to $syncDist"
        } finally {
            Pop-Location
        }
    }
} finally {
    Pop-Location
}
