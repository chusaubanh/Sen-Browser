$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot 'webkit-runtime.ps1')
npx.cmd --yes "playwright@$SenPlaywrightVersion" install webkit
if ($LASTEXITCODE -ne 0) { throw "Unable to install WebKit revision $SenWebKitRevision." }
$cache = if ($env:PLAYWRIGHT_BROWSERS_PATH) { $env:PLAYWRIGHT_BROWSERS_PATH } else { Join-Path $env:LOCALAPPDATA 'ms-playwright' }
$source = Join-Path $cache "webkit-$SenWebKitRevision"
Assert-SenWebKitRuntime $source
$dest = Join-Path $PSScriptRoot "..\runtime\webkit"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item "$source\*" $dest -Recurse -Force
Assert-SenWebKitRuntime $dest
Write-Host "WebKit WinCairo runtime synced to $dest"
