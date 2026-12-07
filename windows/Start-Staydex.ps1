#Requires -Version 5.1
param([switch]$Lan, [switch]$Stop, [switch]$Headless)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms

$root = if ($env:STAYDEX_WINDOWS_DATA) { [IO.Path]::GetFullPath($env:STAYDEX_WINDOWS_DATA) } else { Join-Path $env:LOCALAPPDATA 'Staydex' }
$data = Join-Path $root 'data'
$shutdown = Join-Path $root 'stop.request'
$setupFile = Join-Path $data 'restaurant-setup-code.txt'
$launcher = 'http://127.0.0.1:17951/start'

function Show-Message([string]$message) {
    if ($Headless) { [Console]::Error.WriteLine($message) }
    else { [void][System.Windows.Forms.MessageBox]::Show($message, 'Staydex') }
}

function Get-LaunchUrl {
    $status = Invoke-RestMethod -Uri 'http://127.0.0.1:17950/api/v1/auth/setup-status' -TimeoutSec 3
    if ($status.setupTokenRequired) {
        $token = (Get-Content -LiteralPath $setupFile -Raw).Trim()
        if ($token -cnotmatch '^[0-9a-f]{48}$') { throw 'Staydex could not prepare restaurant setup.' }
        return "$launcher#setupToken=$token"
    }
    return $launcher
}

function Open-Staydex {
    for ($attempt = 0; $attempt -lt 180; $attempt++) {
        try {
            Invoke-WebRequest -UseBasicParsing -Uri 'http://127.0.0.1:17951/health' -TimeoutSec 2 | Out-Null
            $address = Get-LaunchUrl
            Start-Process $address
            return
        } catch {
            Start-Sleep -Seconds 1
        }
    }
    throw 'Staydex could not open the local apps. Check Staydex startup logs.'
}
if ($Stop) {
    if (Test-Path -LiteralPath $root) { New-Item -Force -ItemType File -Path $shutdown | Out-Null }
    exit
}

$mutex = New-Object System.Threading.Mutex($false, 'StaydexLocalServer')
$owned = $false
try { $owned = $mutex.WaitOne(0) } catch [System.Threading.AbandonedMutexException] { $owned = $true }
if (!$owned) {
    $mutex.Dispose()
    if (!$Headless) {
        try { Open-Staydex } catch { Show-Message $_.Exception.Message }
    }
    exit
}

function Run-Checked([string]$exe, [string[]]$toolArgs) {
    & $exe @toolArgs
    if ($LASTEXITCODE -ne 0) { throw "Failed to run $(Split-Path -Leaf $exe) (exit $LASTEXITCODE)." }
}

function New-Secret {
    $bytes = New-Object byte[] 32
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
    return ([BitConverter]::ToString($bytes)).Replace('-', '').ToLowerInvariant()
}

function Wait-Http([string]$address, [System.Diagnostics.Process]$process) {
    for ($attempt = 0; $attempt -lt 180; $attempt++) {
        if ($process.HasExited) { throw "A local service stopped while starting: $address" }
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri $address -TimeoutSec 2
            if ($response.StatusCode -eq 200) { return }
        } catch {}
        Start-Sleep -Seconds 1
    }
    throw "Local service startup timed out: $address"
}

$children = @()
$pgStarted = $false
$server = Join-Path $PSScriptRoot 'server'
$pgbin = Join-Path $server 'postgres\bin'
$pgdata = Join-Path $data 'postgres'
$pgctl = Join-Path $pgbin 'pg_ctl.exe'
$node = Join-Path $server 'node\node.exe'
$backend = Join-Path $server 'backend'
$web = Join-Path $server 'web'
$hotel = Join-Path $server 'hotel'
$python = Join-Path $server 'python\python.exe'
$logs = Join-Path $root 'logs'

try {
    New-Item -Force -ItemType Directory -Path $data, $logs, (Join-Path $data 'uploads') | Out-Null
    Remove-Item -LiteralPath $shutdown -ErrorAction SilentlyContinue
    $stateFile = Join-Path $data 'server-secrets.json'
    if (!(Test-Path -LiteralPath $stateFile)) {
        if (Test-Path (Join-Path $pgdata 'PG_VERSION')) { throw 'The local database exists, but its saved credentials are missing.' }
        $secret = @{ PgPassword = New-Secret; Jwt = New-Secret }
        [IO.File]::WriteAllText("$stateFile.new", ($secret | ConvertTo-Json))
        Move-Item -LiteralPath "$stateFile.new" -Destination $stateFile
    }
    $secret = Get-Content -LiteralPath $stateFile -Raw | ConvertFrom-Json
    $env:Path = "$pgbin;$env:Path"
    $env:PGHOST = '127.0.0.1'
    $env:PGPORT = '55432'
    $env:PGUSER = 'staydex'
    $env:PGPASSWORD = $secret.PgPassword

    if (!(Test-Path (Join-Path $pgdata 'PG_VERSION'))) {
        $passwordFile = Join-Path $data 'init-password.tmp'
        [IO.File]::WriteAllText($passwordFile, $secret.PgPassword)
        try {
            Run-Checked (Join-Path $pgbin 'initdb.exe') @('-D', $pgdata, '-U', 'staydex', '--auth=scram-sha-256', '--encoding=UTF8', "--pwfile=$passwordFile")
        } finally { Remove-Item -LiteralPath $passwordFile -ErrorAction SilentlyContinue }
    }

    & $pgctl status -D $pgdata *> $null
    if ($LASTEXITCODE -ne 0) {
        Run-Checked $pgctl @('start', '-D', $pgdata, '-l', (Join-Path $logs 'postgres.log'), '-o', '-h 127.0.0.1 -p 55432', '-w', '-t', '60')
    }
    $pgStarted = $true
    $exists = & (Join-Path $pgbin 'psql.exe') -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='staydex'"
    if ($LASTEXITCODE -ne 0) { throw 'Could not check the local database.' }
    if ("$exists".Trim() -ne '1') {
        Run-Checked (Join-Path $pgbin 'createdb.exe') @('staydex')
    }

    $env:DATABASE_URL = "postgresql://staydex:$($secret.PgPassword)@127.0.0.1:55432/staydex"
    $env:JWT_SECRET = $secret.Jwt
    $env:SETUP_TOKEN_FILE = $setupFile
    $env:UPLOADS_DIR = Join-Path $data 'uploads'
    $env:STAYDEX_BACKEND_BIND = '127.0.0.1'
    $env:COOKIE_SECURE = 'false'
    $env:CORS_ORIGIN = 'http://127.0.0.1:17950'
    $env:PORT = '4001'
    Push-Location $backend
    try {
        Run-Checked $node @('node_modules/prisma/build/index.js', 'migrate', 'deploy')
    } finally { Pop-Location }
    $api = Start-Process -FilePath $node -WorkingDirectory $backend -ArgumentList 'dist/src/main.js' -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logs 'api.log') -RedirectStandardError (Join-Path $logs 'api-error.log') -PassThru
    $children += $api

    $listen = if ($Lan) { '0.0.0.0' } else { '127.0.0.1' }
    $env:HOSTNAME = $listen
    $env:PORT = '17950'
    $env:NEXT_TELEMETRY_DISABLED = '1'
    $pos = Start-Process -FilePath $node -WorkingDirectory $web -ArgumentList 'apps/web/server.js' -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logs 'pos.log') -RedirectStandardError (Join-Path $logs 'pos-error.log') -PassThru
    $children += $pos

    $env:HOTEL_BIND = $listen
    $env:PORT = '17951'
    $env:STAYDEX_POS_PORT = '17950'
    $env:HOTEL_DB = Join-Path $data 'hotel.sqlite3'
    $frontDesk = Start-Process -FilePath $python -WorkingDirectory $hotel -ArgumentList '-B', 'app.py' -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logs 'hotel.log') -RedirectStandardError (Join-Path $logs 'hotel-error.log') -PassThru
    $children += $frontDesk

    Wait-Http 'http://127.0.0.1:4001/api/health' $api
    Wait-Http 'http://127.0.0.1:17950/api/v1/auth/setup-status' $pos
    Wait-Http 'http://127.0.0.1:17951/health' $frontDesk
    $address = Get-LaunchUrl
    if (!$Headless) { Start-Process $address }
    while (!(Test-Path -LiteralPath $shutdown)) {
        if ($children.Where({ $_.HasExited }).Count) { throw "A Staydex service stopped. See $logs." }
        Start-Sleep -Seconds 2
    }
} catch {
    Show-Message "$($_.Exception.Message)`n`nLogs: $logs"
    exit 1
} finally {
    foreach ($process in $children) {
        if (!$process.HasExited) { Stop-Process -InputObject $process -ErrorAction SilentlyContinue }
        $process.Dispose()
    }
    if ($pgStarted) { & $pgctl stop -D $pgdata -m fast -w *> $null }
    Remove-Item -LiteralPath $shutdown -ErrorAction SilentlyContinue
    $mutex.ReleaseMutex()
    $mutex.Dispose()
}
