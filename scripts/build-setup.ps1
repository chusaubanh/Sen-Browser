$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$distBrowser = Join-Path $root "dist\SenBrowser"
if (-not (Test-Path (Join-Path $distBrowser "sen-browser.exe"))) {
    & (Join-Path $PSScriptRoot "package.ps1")
}

$zipPath = Join-Path $root "dist\SenBrowser.zip"
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }

Push-Location $distBrowser
try {
    tar -a -cf $zipPath *
} finally {
    Pop-Location
}

$installerDir = Join-Path $root "installer"
Push-Location $installerDir
try {
    cargo build --release
    $setupOut = Join-Path $root "dist\SenBrowser-Setup.exe"
    Copy-Item (Join-Path $installerDir "target\release\sen-browser-setup.exe") $setupOut -Force
    Get-Item $setupOut | Select-Object Name, @{N='Size_MB';E={[math]::Round($_.Length/1MB,2)}}
} finally {
    Pop-Location
}
