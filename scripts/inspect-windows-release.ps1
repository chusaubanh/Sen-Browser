param([string]$InnoSetupCompiler)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'webkit-runtime.ps1')
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$runtime = Join-Path $root 'dist\SenBrowser\runtime\webkit'
Assert-SenWebKitRuntime $runtime

$files = @(
    'dist/release/SenBrowser-Setup-Windows-x64.exe'
    'dist/release/SenBrowser-Windows-x64.zip'
    'dist/release/SenSyncServer-Windows-x64.zip'
    'dist/release/browser/sen-browser.exe'
    'dist/SenSyncServer/sen-sync-server.exe'
) | ForEach-Object { Get-Item -LiteralPath (Join-Path $root $_) }
$files += @(Get-ChildItem -LiteralPath (Join-Path $root 'dist\release\browser') -Recurse -File |
    Where-Object { $_.Extension -in '.cmd', '.ps1', '.mjs' })
$files += @(Get-ChildItem -LiteralPath $runtime -Recurse -File |
    Where-Object { $_.Extension -in '.exe', '.dll' })

$commit = git -C $root rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Could not identify the source commit.' }
$rust = rustc --version
if ($LASTEXITCODE -ne 0) { throw 'Could not identify the Rust toolchain.' }
$installer = (Get-Item -LiteralPath (Join-Path $root 'dist\release\SenBrowser-Setup-Windows-x64.exe')).VersionInfo
$browser = (Get-Item -LiteralPath (Join-Path $root 'dist\release\browser\sen-browser.exe')).VersionInfo
$installerVersion = ([string]$installer.ProductVersion).Trim()
$browserVersion = ([string]$browser.ProductVersion).Trim()
if (([string]$installer.ProductName).Trim() -ne 'Sen Browser' -or
    ([string]$browser.ProductName).Trim() -ne 'Sen Browser' -or
    -not $installerVersion -or $installerVersion -ne $browserVersion) {
    throw 'The installer and browser must both identify Sen Browser with the same Windows product version.'
}
$version = if ($InnoSetupCompiler) {
    (Get-Item -LiteralPath $InnoSetupCompiler).VersionInfo.ProductVersion
}

$inventory = @{
    commit = $commit
    rust = $rust
    innoSetupVersion = $version
    productVersion = $browserVersion
    webkit = @{
        playwrightVersion = $SenPlaywrightVersion
        revision = $SenWebKitRevision
        source = $SenWebKitArchiveUrl
        archiveSha256 = $SenWebKitArchiveHash
        extractedSha256 = $SenWebKitTreeHash
    }
    files = @($files | Sort-Object FullName | ForEach-Object {
        $relative = $_.FullName.Substring($root.Length + 1).Replace('\', '/')
        $signature = if ($_.Extension -in '.exe', '.dll', '.ps1') {
            (Get-AuthenticodeSignature -LiteralPath $_.FullName).Status.ToString()
        }
        @{
            path = $relative
            sha256 = Get-SenSHA256 $_.FullName
            authenticode = $signature
        }
    })
}
$inventory | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $root 'dist\release\windows-inventory.json') -Encoding utf8
