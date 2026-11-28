$ErrorActionPreference = "Stop"
npx --yes playwright install webkit
$pwWebkit = Get-ChildItem "$env:LOCALAPPDATA\ms-playwright" -Directory -Filter "webkit-*" | Select-Object -First 1
if (-not $pwWebkit) {
    throw "Playwright WebKit runtime not found after install."
}
$dest = Join-Path $PSScriptRoot "..\runtime\webkit"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item "$($pwWebkit.FullName)\*" $dest -Recurse -Force
Write-Host "WebKit WinCairo runtime synced to $dest"
