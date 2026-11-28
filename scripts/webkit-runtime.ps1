$SenPlaywrightVersion = '1.65.1'
$SenWebKitRevision = '2388'
$SenWebKitArchiveUrl = "https://cdn.playwright.dev/dbazure/download/playwright/builds/webkit/$SenWebKitRevision/webkit-win64.zip"
$SenWebKitArchiveHash = '0B390661995316D8F90FE0F7A0498F3A88C451C097FC8E4047342E1FBD36548B'
$SenWebKitTreeHash = '607239897F9526574ABF5098595D97DBDC668E018F35BD2AF76E86617DD3E1F8'

function Get-SenSHA256([string]$File) {
    $stream = [IO.File]::OpenRead($File)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
    } finally {
        $sha.Dispose()
        $stream.Dispose()
    }
}

function Get-SenWebKitTreeHash([string]$Directory) {
    $base = (Resolve-Path -LiteralPath $Directory -ErrorAction Stop).Path.TrimEnd('\')
    [string[]]$names = @(Get-ChildItem -LiteralPath $base -Recurse -File -Force | ForEach-Object {
        $_.FullName.Substring($base.Length + 1).Replace('\', '/')
    } | Where-Object { $_ -notin @('INSTALLATION_COMPLETE', 'DEPENDENCIES_VALIDATED') })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    $manifest = [Text.StringBuilder]::new()
    foreach ($name in $names) {
        $hash = Get-SenSHA256 (Join-Path $base $name)
        [void]$manifest.Append($name).Append([char]0).Append($hash).Append([char]10)
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes($manifest.ToString())
        return [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-', '')
    } finally { $sha.Dispose() }
}

function Assert-SenWebKitRuntime([string]$Directory) {
    if ((Get-SenWebKitTreeHash $Directory) -ne $SenWebKitTreeHash) {
        throw "WebKit runtime differs from the approved Windows x64 revision $SenWebKitRevision."
    }
}
