param(
    [string]$InnoSetupCompiler,
    [string]$WindowsSignTool,
    [ValidatePattern('^[0-9a-fA-F]{40}$')]
    [string]$SigningThumbprint,
    [switch]$BundleWebKit,
    [ValidateRange(1, 65535)]
    [int]$PreviewNumber = 3
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot 'webkit-runtime.ps1')
$signed = $PSBoundParameters.ContainsKey('SigningThumbprint') -or $PSBoundParameters.ContainsKey('WindowsSignTool')
if ($BundleWebKit -and -not $InnoSetupCompiler) {
    throw '-BundleWebKit requires -InnoSetupCompiler.'
}
if ($signed) {
    if (-not ($InnoSetupCompiler -and $WindowsSignTool -and $SigningThumbprint)) {
        throw 'A signed build requires -InnoSetupCompiler, -WindowsSignTool and -SigningThumbprint.'
    }
    $InnoSetupCompiler = (Resolve-Path -LiteralPath $InnoSetupCompiler).Path
    $WindowsSignTool = (Resolve-Path -LiteralPath $WindowsSignTool).Path
    if ($WindowsSignTool.Contains('$')) {
        throw 'Use a SignTool path without dollar signs for Inno Setup substitution.'
    }
    $certificate = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
        $_.Thumbprint -eq $SigningThumbprint -and $_.HasPrivateKey -and
        $_.NotBefore -le (Get-Date) -and $_.NotAfter -gt (Get-Date)
    } | Select-Object -First 1
    if (-not $certificate) {
        throw 'The requested code-signing certificate with a private key is unavailable in CurrentUser\My.'
    }
    $signArguments = @('sign', '/sha1', $SigningThumbprint, '/fd', 'SHA256',
        '/tr', 'http://timestamp.digicert.com', '/td', 'SHA256')
}

function Assert-SenSignature([string]$File) {
    $signature = Get-AuthenticodeSignature -LiteralPath $File
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $SigningThumbprint -or
        -not $signature.TimeStamperCertificate) {
        throw "Authenticode signature or timestamp verification failed for $File."
    }
}

function Protect-SenExecutable([string]$File) {
    & $WindowsSignTool @signArguments $File
    if ($LASTEXITCODE -ne 0) { throw "SignTool failed for $File." }
    Assert-SenSignature $File
}

$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$previousPreview = $env:SEN_BUILD_PREVIEW
$env:SEN_BUILD_PREVIEW = $PreviewNumber.ToString()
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
    if ($signed) { Protect-SenExecutable (Join-Path $dist 'sen-browser.exe') }

    Copy-Item "$runtimeSrc\*" $runtimeDest -Recurse -Force
    Assert-SenWebKitRuntime $runtimeDest
    Write-Host "Packaged Sen Browser to $dist"

    $release = Join-Path $root 'dist\release'
    $browser = Join-Path $release 'browser'
    $scripts = Join-Path $browser 'scripts'
    New-Item -ItemType Directory -Force -Path $scripts | Out-Null
    Copy-Item (Join-Path $dist 'sen-browser.exe') $browser -Force
    Copy-Item 'Start-Sen.cmd', 'README.md', 'README.vi.md', 'LICENSE' $browser -Force
    Copy-Item 'scripts/start-windows.ps1', 'scripts/webkit-runtime.ps1', 'scripts/agent-mcp.mjs', 'scripts/setup-ubo.ps1' $scripts -Force
    Copy-Item 'scripts/ubo' $scripts -Recurse -Force
    tar.exe -a -cf (Join-Path $release 'SenBrowser-Windows-x64.zip') -C $browser sen-browser.exe Start-Sen.cmd README.md README.vi.md LICENSE scripts
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the browser archive' }
    if ($InnoSetupCompiler) {
        $compilerArguments = @("/DPreviewNumber=$PreviewNumber")
        $installer = 'SenBrowser-Setup-Windows-x64.exe'
        if ($BundleWebKit) {
            $compilerArguments += '/DSenBundleWebKit=1'
            $installer = 'SenBrowser-Setup-Offline-Windows-x64.exe'
        } else {
            $compilerArguments += @("/DSenWebKitUrl=$SenWebKitArchiveUrl", "/DSenWebKitHash=$SenWebKitArchiveHash")
        }
        if ($signed) {
            $signingCache = "signing-$SigningThumbprint"
            New-Item -ItemType Directory -Force -Path (Join-Path $release $signingCache) | Out-Null
            $signCommand = '/sSenPublisher=$q{0}$q {1} $f' -f $WindowsSignTool, ($signArguments -join ' ')
            $compilerArguments += @("/DSenSigningCache=$signingCache", $signCommand)
        }
        & $InnoSetupCompiler @compilerArguments (Join-Path $PSScriptRoot 'sen-browser.iss')
        if ($LASTEXITCODE -ne 0) { throw 'Could not build the Windows installer' }
        if ($signed) { Assert-SenSignature (Join-Path $release $installer) }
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
            if ($signed) { Protect-SenExecutable (Join-Path $syncDist 'sen-sync-server.exe') }
            Copy-Item (Join-Path $root 'LICENSE') $syncDist -Force
            tar.exe -a -cf (Join-Path $release 'SenSyncServer-Windows-x64.zip') -C $syncDist sen-sync-server.exe LICENSE
            if ($LASTEXITCODE -ne 0) { throw 'Could not create the sync server archive' }
            Write-Host "Packaged Sen Sync Server to $syncDist"
        } finally {
            Pop-Location
        }
    }
} finally {
    Pop-Location
    $env:SEN_BUILD_PREVIEW = $previousPreview
}
