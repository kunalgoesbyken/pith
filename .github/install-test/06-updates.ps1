. (Join-Path $PSScriptRoot 'lib.ps1')

$CheckLabel = 'Check for updates|check again'
$CheckWaitSeconds = 90
$DailyToggle = 'Check for updates daily'

function Update-Lines { if (Test-Path $Log) { @(Select-String -Path $Log -Pattern 'update check:' | ForEach-Object { $_.Line }) } else { @() } }

function Package-Names { if (Test-Path "$InstallRoot\packages") { @(Get-ChildItem "$InstallRoot\packages" | ForEach-Object { "$($_.Name) $($_.Length)" }) } else { @() } }

function Manual-Check($label) {
    $before = (Update-Lines).Count
    $chosen = Tray-Choose $CheckLabel
    if (-not $chosen) { return @{ clicked = $false; lines = @() } }
    $arrived = Wait-Until { (Update-Lines).Count -gt $before } $CheckWaitSeconds 1
    $lines = @(Update-Lines | Select-Object -Skip $before)
    return @{ clicked = $true; chosen = $chosen; lines = $lines; arrived = [bool]$arrived }
}

Step '6' {
    $pidBefore = @(Pith-Processes | ForEach-Object { $_.ProcessId })
    $packagesBefore = Package-Names
    $startup = Update-Lines
    Check '6.startup-check' (($startup.Count -ge 1) -and ($startup -match 'UpToDate')) "update checks in the log since start: $($startup -join ' || ')"

    $manual = Manual-Check 'daily on'
    if ($manual.clicked) { Check '6.manual-clicked' $true "tray item clicked: $($manual.chosen)" }
    else { Note '6.manual-clicked' 'the tray icon could not be reached by automation on this runner, so the manual click was not exercised' }
    if ($manual.clicked) {
        Check '6.manual-up-to-date' ($manual.arrived -and ($manual.lines -match 'UpToDate')) "log after the click: $($manual.lines -join ' || ')"
        $labels = Tray-Labels
        Check '6.label' ($labels -match ('Up to date \(Pith ' + [regex]::Escape($Version) + '\)')) "tray update label: $(($labels -match 'date|Check') -join ' | ')"
    }
    Check '6.nothing-downloaded' ((((Package-Names) -join ';') -eq ($packagesBefore -join ';'))) "packages folder before: $($packagesBefore -join '; ') after: $((Package-Names) -join '; ')"

    $window = Home-Window
    $state = Set-Toggle $window 'General' $DailyToggle $false
    Wait-Until { (Test-Path $Config) -and ((Get-Content $Config -Raw) -match 'check_updates\s*=\s*false') } 10 | Out-Null
    $config = if (Test-Path $Config) { Get-Content $Config -Raw } else { '' }
    Check '6.daily-off' (($state -eq 0) -and ($config -match 'check_updates\s*=\s*false')) "toggle state $state; config.toml check_updates line: $(($config -split "`n" | Where-Object { $_ -match 'check_updates' }) -join '')"
    $off = Manual-Check 'daily off'
    if ($off.clicked) {
        Check '6.manual-off-up-to-date' ($off.arrived -and ($off.lines -match 'UpToDate')) "log after the click with the daily check off: $($off.lines -join ' || ')"
    } else { Note '6.manual-off' 'tray item could not be clicked' }
    Check '6.off-nothing-downloaded' ((((Package-Names) -join ';') -eq ($packagesBefore -join ';'))) "packages folder after: $((Package-Names) -join '; ')"
    $state = Set-Toggle $window 'General' $DailyToggle $true
    Check '6.daily-on-again' ($state -eq 1) "toggle state back on: $state"

    $pidAfter = @(Pith-Processes | ForEach-Object { $_.ProcessId })
    Check '6.no-restart' (($pidBefore -join ',') -eq ($pidAfter -join ',')) "pith pids before $($pidBefore -join ',') after $($pidAfter -join ',')"
    Check '6.no-updater-process' (@(Get-Process Update -ErrorAction SilentlyContinue).Count -eq 0) 'no Update.exe running'
    Note '6.look-only' 'the release is the newest one, so the look-only path for a newer release (found but not downloaded) cannot be exercised on a published build.'
    Copy-Item $Log (Join-Path $Out 'pith-after-updates.log') -ErrorAction SilentlyContinue
}
