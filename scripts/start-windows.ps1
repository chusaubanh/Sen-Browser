$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'webkit-runtime.ps1')
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$runtime = Join-Path $root 'runtime'
$dest = Join-Path $runtime 'webkit'

if (-not (Test-Path -LiteralPath $dest -PathType Container)) {
    New-Item -ItemType Directory -Force -Path $runtime | Out-Null
    $stage = Join-Path $runtime ([Guid]::NewGuid().ToString('N'))
    $archive = Join-Path $stage 'webkit.zip'
    $extracted = Join-Path $stage 'webkit'
    New-Item -ItemType Directory -Path $stage | Out-Null
    try {
        Write-Host 'Downloading WebKit for the first launch. This only needs to run once.'
        $download = "https://cdn.playwright.dev/dbazure/download/playwright/builds/webkit/$SenWebKitRevision/webkit-win64.zip"
        Invoke-WebRequest -UseBasicParsing -Uri $download -OutFile $archive
        if ((Get-SenSHA256 $archive) -ne $SenWebKitArchiveHash) {
            throw 'The WebKit download failed its SHA-256 check.'
        }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [IO.Compression.ZipFile]::ExtractToDirectory($archive, $extracted)
        Assert-SenWebKitRuntime $extracted
        if (-not (Test-Path -LiteralPath $dest)) {
            [IO.Directory]::Move($extracted, $dest)
        }
    } finally {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}

Assert-SenWebKitRuntime $dest
Start-Process -FilePath (Join-Path $root 'sen-browser.exe') -WorkingDirectory $root -WindowStyle Hidden
