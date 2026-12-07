#Requires -Version 7.0
[CmdletBinding()]
param([Parameter(Mandatory)] [string]$Installer)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Run this smoke test in a clean Windows VM.' }
$installer = (Resolve-Path -LiteralPath $Installer).Path
$stage = Join-Path $env:TEMP ('staydex-test-' + [Guid]::NewGuid().ToString('N'))
$install = Join-Path $stage 'app'
$env:STAYDEX_WINDOWS_DATA = Join-Path $stage 'state'
$process = $null
$ready = $false

try {
    New-Item -ItemType Directory -Path $stage | Out-Null
    $setup = Start-Process -FilePath $installer -Wait -PassThru -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOICONS', "/DIR=`"$install`"", "/LOG=`"$stage\setup.log`""
    if ($setup.ExitCode -ne 0) { throw "Installer failed with exit code $($setup.ExitCode)." }
    $desktopLauncher = Join-Path $install 'Staydex.exe'
    if (!(Test-Path -LiteralPath $desktopLauncher -PathType Leaf)) { throw 'The graphical Staydex launcher is missing.' }
    $script = Join-Path $install 'Start-Staydex.ps1'
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $process = Start-Process $ps -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'RemoteSigned', '-File', "`"$script`"", '-Headless'
    $deadline = (Get-Date).AddMinutes(7)
    do {
        if ($process.HasExited) { throw "Staydex stopped during startup. See $stage." }
        try {
            $shell = Invoke-WebRequest -Uri 'http://127.0.0.1:17951/start' -TimeoutSec 3
            $pos = Invoke-RestMethod -Uri 'http://127.0.0.1:17950/api/v1/auth/setup-status' -TimeoutSec 3
            $mobile = Invoke-RestMethod -Uri 'http://127.0.0.1:17951/launcher/manifest.webmanifest'
            $ready = $shell.Content -match 'Set up hotel' -and $pos.setupTokenRequired -and $mobile.start_url -eq '/start'
        } catch {}
        if (!$ready) { Start-Sleep -Seconds 2 }
    } until ($ready -or (Get-Date) -ge $deadline)
    if (!$ready) { throw "The desktop services did not become ready. See $stage." }

    $setupFile = Join-Path $env:STAYDEX_WINDOWS_DATA 'data\restaurant-setup-code.txt'
    $expiredToken = (Get-Content -Raw -LiteralPath $setupFile).Trim()
    (Get-Item -LiteralPath $setupFile).LastWriteTimeUtc = [DateTime]::UtcNow.AddDays(-2)
    $null = Invoke-RestMethod 'http://127.0.0.1:17950/api/v1/auth/setup-status'
    $token = (Get-Content -Raw -LiteralPath $setupFile).Trim()
    if ($token -cnotmatch '^[0-9a-f]{48}$' -or $token -eq $expiredToken) { throw 'The desktop setup token did not refresh.' }
    $restaurant = @{
        restaurantName='Windows Test Restaurant'; branchName='Main'; ownerName='Test Owner'
        email='owner@example.test'; password='Windows-Local-Test-Password'; setupToken=$token
    }
    $hotel = @{
        name='Windows Test Hotel'; slug='windows-test-hotel'; email='hotel@example.test'
        password='Windows-Hotel-Test-Password'
    }
    Invoke-RestMethod 'http://127.0.0.1:17950/api/v1/auth/register' -Method Post -ContentType 'application/json' -Body ($restaurant | ConvertTo-Json) | Out-Null
    Invoke-RestMethod 'http://127.0.0.1:17951/api/register' -Method Post -ContentType 'application/json' -Body ($hotel | ConvertTo-Json) | Out-Null
    $status = Invoke-RestMethod 'http://127.0.0.1:17950/api/v1/auth/setup-status'
    if ($status.signupOpen -or (Test-Path -LiteralPath $setupFile)) { throw 'Restaurant setup remained open after registration.' }
    $login = @{ email=$restaurant.email; password=$restaurant.password }
    Invoke-RestMethod 'http://127.0.0.1:17950/api/v1/auth/login' -Method Post -ContentType 'application/json' -Body ($login | ConvertTo-Json) | Out-Null
    $stop = Start-Process $desktopLauncher -ArgumentList '-Stop' -PassThru -Wait
    if ($stop.ExitCode -ne 0 -or !$process.WaitForExit(30000)) { throw 'The Windows launcher could not stop Staydex.' }
    Write-Host 'Native Windows installation, launcher, POS owner login and hotel account passed.'
} finally {
    if ($process -and !$process.HasExited) {
        New-Item -ItemType File -Path (Join-Path $env:STAYDEX_WINDOWS_DATA 'stop.request') -Force | Out-Null
        $process.WaitForExit(30000) | Out-Null
    }
    if ($install -and (Test-Path -LiteralPath (Join-Path $install 'unins000.exe'))) {
        Start-Process (Join-Path $install 'unins000.exe') -Wait -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
    }
}
