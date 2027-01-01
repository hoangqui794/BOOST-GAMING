# Runs the installer for real: on a PC without the app, then over published versions, which up to
# v0.7.0 lived in the user's own folder, with the arguments they pass when they update themselves.
# It removes ZapBoost and its data, so it refuses to run outside GitHub Actions.
param([Parameter(Mandatory)][string]$Setup)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (-not $env:GITHUB_ACTIONS) {
    throw 'This removes ZapBoost and its data from the PC. Run it on GitHub Actions only.'
}

$version = (Get-Content "$PSScriptRoot\..\..\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version
$folder = "$env:ProgramFiles\ZapBoost"
$app = "$folder\zapboost.exe"
$data = "$env:LOCALAPPDATA\ZapBoost"
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
$report = New-Object System.Collections.Generic.List[string]
if (-not (Test-Path $runKey)) { $null = New-Item $runKey }

function Check([string]$What, [bool]$Ok) {
    $report.Add("$(if ($Ok) { 'ok' } else { 'FAILED' }): $What")
}

function Wait-For([scriptblock]$Condition) {
    $end = (Get-Date).AddSeconds(120)
    while (-not (& $Condition)) {
        if ((Get-Date) -gt $end) { return $false }
        Start-Sleep -Milliseconds 500
    }
    $true
}

function Invoke-Setup([string]$File, [string]$Arguments) {
    $process = Start-Process $File $Arguments -PassThru
    $null = $process.Handle # Without this, Windows PowerShell loses the exit code.
    if (-not $process.WaitForExit(300000)) {
        $process.Kill()
        throw "$File $Arguments was still open after 5 minutes"
    }
    if ($process.ExitCode -ne 0) { throw "$File $Arguments ended with code $($process.ExitCode)" }
}

function Test-Running([string]$File) {
    $name = [IO.Path]::GetFileNameWithoutExtension($File)
    [bool](Get-Process $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $File })
}

function Get-Shortcut([string]$Place, [string]$Name) {
    $file = "$([Environment]::GetFolderPath($Place))\$Name.lnk"
    if (Test-Path $file) { (New-Object -ComObject WScript.Shell).CreateShortcut($file).TargetPath }
}

function Test-Installed([string]$Case) {
    Check "${Case}: version $version is in Program Files" ((Test-Path $app) -and
        (Get-Item $app).VersionInfo.ProductVersion -eq $version)
    $entry = Get-ItemProperty "HKLM:\$uninstallKey\ZapBoost" -ErrorAction SilentlyContinue
    Check "${Case}: Windows lists version $version" ($entry.DisplayVersion -eq $version)
    Check "${Case}: the Start menu opens it" ((Get-Shortcut CommonPrograms ZapBoost) -eq $app)
    Check "${Case}: the desktop shortcut opens it" ((Get-Shortcut CommonDesktopDirectory ZapBoost) -eq $app)
}

# The app is left running on purpose: uninstalling has to close it.
function Test-Uninstall([string]$Case) {
    Invoke-Setup "$folder\uninstall.exe" '/S'
    # The uninstaller goes on from a copy of itself; the start-with-Windows entry is the last to go.
    $done = Wait-For {
        -not (Test-Path "HKLM:\$uninstallKey\ZapBoost") -and -not (Get-ItemProperty $runKey).ZapBoost
    }
    Check "${Case}: uninstalling removes the app and its entries" ($done -and -not (Test-Path $folder))
    Check "${Case}: uninstalling removes the shortcuts" (
        -not (Get-Shortcut CommonPrograms ZapBoost) -and -not (Get-Shortcut CommonDesktopDirectory ZapBoost))
}

function Install-Published([string]$Name, [string]$From, [string]$Sha256) {
    $file = "${Name}_${From}_x64-setup.exe"
    Invoke-WebRequest -UseBasicParsing -OutFile "$env:RUNNER_TEMP\$file" `
        "https://github.com/hoangqui794/BOOST-GAMING/releases/download/v$From/$file"
    if ((Get-FileHash "$env:RUNNER_TEMP\$file").Hash -ne $Sha256) { throw "$file is not the file that was published" }
    Invoke-Setup "$env:RUNNER_TEMP\$file" '/S'
}

# From v0.8.0 on, the app is in Program Files already and is replaced there.
function Test-UpdateInPlace([string]$From, [string]$Sha256) {
    $case = "update from ZapBoost $From"
    Install-Published ZapBoost $From $Sha256
    $null = Start-Process $app
    Check "${case}: the old version was open" (Wait-For { (Test-Running $app) -and (Test-Path "$data\state.db") })
    Set-ItemProperty $runKey ZapBoost "`"$app`" --minimized"

    Invoke-Setup $Setup '/P /UPDATE /R /ARGS'
    Test-Installed $case
    Check "${case}: it still starts with Windows" ((Get-ItemProperty $runKey).ZapBoost -eq "`"$app`" --minimized")
    Check "${case}: the app opens again" (Wait-For { Test-Running $app })
    Check "${case}: settings are kept" (Test-Path "$data\state.db")
    Test-Uninstall $case
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
}

function Test-Update([string]$Name, [string]$From, [string]$Sha256) {
    $case = "update from $Name $From"
    $old = "$env:LOCALAPPDATA\$Name"
    $oldApp = "$old\$($Name.ToLower()).exe"

    # The PC as the old version leaves it: in use, with a backup, shortcuts and start with Windows.
    Install-Published $Name $From $Sha256
    Check "${case}: the old version had both shortcuts" (
        (Get-Shortcut Programs $Name) -eq $oldApp -and (Get-Shortcut Desktop $Name) -eq $oldApp)
    $null = Start-Process $oldApp
    Check "${case}: the old version was open" (Wait-For { (Test-Running $oldApp) -and (Test-Path "$old\state.db") })
    $null = New-Item "$old\backups" -ItemType Directory -Force
    Set-Content "$old\backups\test.ini" 'keep me'
    Set-ItemProperty $runKey $Name "`"$oldApp`" --minimized"

    Invoke-Setup $Setup '/P /UPDATE /R /ARGS'
    Test-Installed $case
    Check "${case}: the old copy is gone" (-not (Test-Path $oldApp) -and
        -not (Test-Path "$old\uninstall.exe") -and -not (Test-Path "HKCU:\$uninstallKey\$Name"))
    Check "${case}: its shortcuts are gone" (-not (Get-Shortcut Programs $Name) -and -not (Get-Shortcut Desktop $Name))
    Check "${case}: it still starts with Windows" ((Get-ItemProperty $runKey).ZapBoost -eq "`"$app`" --minimized")
    Check "${case}: the app opens again" (Wait-For { Test-Running $app })
    Check "${case}: settings and backups are kept" (Wait-For {
            (Test-Path "$data\state.db") -and (Test-Path "$data\backups\test.ini") })
    Start-Sleep 10
    Check "${case}: the app stays open" (Test-Running $app)

    Test-Uninstall $case
    Remove-Item $data, $old -Recurse -Force -ErrorAction SilentlyContinue
}

try {
    Invoke-Setup $Setup '/S'
    Test-Installed 'new install'
    $process = Start-Process $app -PassThru
    Check 'new install: the app opens' (-not $process.WaitForExit(10000))
    Test-Uninstall 'new install'
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue

    Test-UpdateInPlace '0.8.0' '7a7c5eab3b3e7bba202d8d3034e27b7f0da19c8838275450c44903edb6e931dc'
    Test-Update 'ZapBoost' '0.7.0' 'e7edc2ab9fa6d94679ac146ba58e659596bb9271ce4ac84799117932b0ff86e1'
    Test-Update 'RiotBoost' '0.5.5' '82d167a0adfaf3b5074318519982779277edbbadc4283b57a928c9dbeea6a9de'
} catch {
    Check ("$_ (line $($_.InvocationInfo.ScriptLineNumber))" -replace '\s+', ' ') $false
}

$report
$failed = [bool]($report -match '^FAILED')
# Unlike the log, this note can be read without signing in to GitHub.
"::$(if ($failed) { 'error' } else { 'notice' }) title=Installer test::$($report -join '%0A')"
exit [int]$failed
