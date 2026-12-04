# Deploys website/ and sync-vercel/ together to the single Vercel project "sen-browser".
# Both folders were linked to the same project, so deploying either one alone replaced the other
# (Dec 2026: a sync-vercel deploy wiped the download site). Always deploy through this script.
param([switch]$Preview)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$stage = Join-Path ([IO.Path]::GetTempPath()) "sen-vercel-stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory $stage | Out-Null

Copy-Item -Recurse (Join-Path $root 'website\*') $stage -Exclude '.vercel', '.env*'
foreach ($item in 'api', 'package.json', 'vercel.json') {
    Copy-Item -Recurse (Join-Path $root "sync-vercel\$item") $stage
}
New-Item -ItemType Directory (Join-Path $stage '.vercel') | Out-Null
Copy-Item (Join-Path $root 'website\.vercel\project.json') (Join-Path $stage '.vercel')

Push-Location $stage
try {
    if ($Preview) { npx --yes vercel@latest deploy --yes } else { npx --yes vercel@latest deploy --prod --yes }
} finally { Pop-Location }
