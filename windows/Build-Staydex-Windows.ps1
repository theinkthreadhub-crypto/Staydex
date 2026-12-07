#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$RepoRoot,
    [string]$OutputDir = (Join-Path $PSScriptRoot 'dist'),
    [string]$InnoCompiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    [string]$CertificateThumbprint,
    [string]$TimestampUrl = 'http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'Building the native installer requires a Windows x64 build machine.'
}
if (!(Test-Path -LiteralPath $InnoCompiler)) { throw 'Inno Setup 6 was not found. Pass -InnoCompiler with the path to ISCC.exe.' }

$repo = (Resolve-Path -LiteralPath $RepoRoot).Path
$stageScript = Join-Path $repo 'windows\msix\stage-server-assets.ps1'
if (!(Test-Path -LiteralPath $stageScript)) { throw 'Point -RepoRoot to the modified Staydex Restaurant POS checkout.' }
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$output = (Resolve-Path -LiteralPath $OutputDir).Path
$work = Join-Path $output ("build-" + [Guid]::NewGuid().ToString('N'))
$payload = Join-Path $work 'payload'
$cache = Join-Path $output 'download-cache'
New-Item -ItemType Directory -Force -Path $payload, $cache | Out-Null

try {
    & git -C $repo apply --ignore-space-change (Join-Path $PSScriptRoot 'first-run.patch')
    if ($LASTEXITCODE -ne 0) { throw 'The Windows first-run changes could not be applied.' }
    # The branded PNG metadata supplies the favicon. Turbopack rejects the
    # legacy ICO generated from an RGB PNG on Windows.
    $favicon = Join-Path $repo 'apps\web\app\favicon.ico'
    if (Test-Path -LiteralPath $favicon) { Remove-Item -LiteralPath $favicon }
    $source = Join-Path $payload 'source\orderrestro'
    New-Item -ItemType Directory -Path $source | Out-Null
    $paths = & git -C $repo -c core.quotepath=false ls-files
    if ($LASTEXITCODE -ne 0 -or !$paths) { throw 'A Git checkout is required to collect the corresponding source without local configuration.' }
    foreach ($name in $paths) {
        $from = Join-Path $repo $name
        if (!(Test-Path -LiteralPath $from -PathType Leaf)) { continue }
        $to = Join-Path $source $name
        New-Item -Force -ItemType Directory -Path (Split-Path -Parent $to) | Out-Null
        Copy-Item -LiteralPath $from -Destination $to
    }
    $productSource = Join-Path $payload 'source\staydex'
    New-Item -ItemType Directory -Path $productSource | Out-Null
    foreach ($name in 'Build-Staydex-Windows.ps1','Staydex.iss','StaydexLauncher.cs','Start-Staydex.ps1','Test-Staydex-Windows.ps1','first-run.patch','README.md') {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $productSource
    }

    $previousBackendUrl = $env:BACKEND_URL
    $env:BACKEND_URL = 'http://127.0.0.1:4001'
    try {
        & $stageScript -StageDir $payload -RepoRoot $repo -DownloadCacheDir $cache
    } finally {
        $env:BACKEND_URL = $previousBackendUrl
    }

    $pythonVersion = '3.13.11'
    $pythonHash = '1EC066FB61BA5E8C73E29E048CD07C26850F74585E3A116005135B31B8004890'
    $pythonZip = Join-Path $cache "python-$pythonVersion-embed-amd64.zip"
    if (!(Test-Path -LiteralPath $pythonZip)) {
        Invoke-WebRequest -Uri "https://www.python.org/ftp/python/$pythonVersion/python-$pythonVersion-embed-amd64.zip" -OutFile "$pythonZip.part"
        if ((Get-FileHash -LiteralPath "$pythonZip.part").Hash -ne $pythonHash) {
            Remove-Item -LiteralPath "$pythonZip.part"
            throw 'The official Python runtime did not match the pinned SHA-256.'
        }
        Move-Item -LiteralPath "$pythonZip.part" -Destination $pythonZip
    }
    if ((Get-FileHash -LiteralPath $pythonZip).Hash -ne $pythonHash) { throw 'The cached Python runtime has the wrong SHA-256.' }
    $pythonStage = Join-Path $payload 'server\python'
    Expand-Archive -LiteralPath $pythonZip -DestinationPath $pythonStage

    $hotelSource = Join-Path (Split-Path -Parent $PSScriptRoot) 'hotel'
    $hotelStage = Join-Path $payload 'server\hotel'
    New-Item -ItemType Directory -Path $hotelStage | Out-Null
    foreach ($name in 'app.py','index.html','start.html') {
        Copy-Item -LiteralPath (Join-Path $hotelSource $name) -Destination $hotelStage
    }
    Copy-Item -LiteralPath (Join-Path $hotelSource 'launcher') -Destination $hotelStage -Recurse
    Copy-Item -LiteralPath $hotelStage -Destination $productSource -Recurse
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Start-Staydex.ps1') -Destination $payload
    $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    & $csc /nologo /target:winexe /platform:x64 /reference:System.Windows.Forms.dll "/out:$payload\Staydex.exe" (Join-Path $PSScriptRoot 'StaydexLauncher.cs')
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile the Staydex launcher.' }
    & (Join-Path $pythonStage 'python.exe') -c 'import sqlite3, ssl; print(sqlite3.sqlite_version)'
    if ($LASTEXITCODE -ne 0) { throw 'The bundled Python is missing a hotel dependency.' }

    & $InnoCompiler "/DPayloadDir=$payload" "/O$output" (Join-Path $PSScriptRoot 'Staydex.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)." }
    $installer = Join-Path $output 'Staydex-Setup-Windows-x64.exe'
    if ($CertificateThumbprint) {
        & signtool.exe sign /sha1 $CertificateThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $installer
        if ($LASTEXITCODE -ne 0) { throw 'Code signing failed.' }
        & signtool.exe verify /pa $installer
        if ($LASTEXITCODE -ne 0) { throw 'The Windows signature did not verify.' }
    }
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $installer).Hash.ToLowerInvariant()
    "$hash  Staydex-Setup-Windows-x64.exe" | Set-Content -Encoding ascii "$installer.sha256"
    Write-Output $installer
} finally {
    Remove-Item -LiteralPath $work -Force -Recurse
}
