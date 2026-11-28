$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot 'ubo'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$runtime = Join-Path $root 'runtime/ubo'
$node = (Get-Command node.exe).Source
[IO.Directory]::CreateDirectory($runtime) | Out-Null

foreach ($file in 'package.json', 'package-lock.json', 'worker.mjs') {
    Copy-Item -LiteralPath (Join-Path $source $file) -Destination $runtime -Force
}

npm.cmd ci --prefix $runtime --ignore-scripts --omit=dev --no-audit --no-fund
if ($LASTEXITCODE -ne 0) { throw 'Unable to install the pinned uBlock Origin Core' }

$lists = @{
    'easylist.txt' = 'https://easylist.to/easylist/easylist.txt'
    'easyprivacy.txt' = 'https://easylist.to/easylist/easyprivacy.txt'
}
foreach ($file in $lists.Keys) {
    $destination = Join-Path $runtime $file
    $temp = $destination + '.download'
    Invoke-WebRequest -Uri $lists[$file] -OutFile $temp
    $sample = Get-Content -LiteralPath $temp -TotalCount 12
    if (-not ($sample -match 'Adblock Plus|Title:')) {
        throw "Unexpected response for $file"
    }
    Move-Item -LiteralPath $temp -Destination $destination -Force
}

Copy-Item -LiteralPath $node -Destination (Join-Path $runtime 'node.exe') -Force
Write-Output "uBlock Origin Core ready at $runtime"
