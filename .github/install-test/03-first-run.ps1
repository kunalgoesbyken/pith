. (Join-Path $PSScriptRoot 'lib.ps1')

$ModelWaitSeconds = 1500
$ProgressShotSeconds = 90

Step '3' {
    $welcome = Wait-Until { $w = [Win]::ByClass('PithOnboarding'); if ([Win]::Visible($w)) { $w } } 90
    Check '3.welcome-window' ([bool]$welcome) "welcome window (class PithOnboarding) visible: $([bool]$welcome); windows: $(([Win]::TopWindows() | ForEach-Object { ($_ -split '\|')[2..3] -join ':' }) -join '; ')"
    if (-not $welcome -and @(Pith-Processes).Count -eq 0) { Say (Log-Tail); return }
    if ($welcome) { Shot '3-welcome-first' $welcome }
    Shot '3-desktop-first' $null

    $started = Get-Date
    $shots = @{ next = $started.AddSeconds($ProgressShotSeconds) }
    $ready = Wait-Until {
        if ((Get-Date) -gt $shots.next) {
            $shots.next = (Get-Date).AddSeconds($ProgressShotSeconds)
            $w = [Win]::ByClass('PithOnboarding')
            if ([Win]::Visible($w)) { Shot ('3-welcome-' + [int]((Get-Date) - $started).TotalSeconds + 's') $w }
        }
        Log-Count 'ready \('
    } $ModelWaitSeconds 3
    $seconds = [int]((Get-Date) - $started).TotalSeconds
    $models = if (Test-Path "$Data\models") { (Get-ChildItem "$Data\models" -Recurse -File | ForEach-Object { "$($_.Name) $($_.Length)" }) -join '; ' } else { 'no models folder' }
    Check '3.model-download' ([bool]$ready) "log says ready after $seconds s; models: $models"
    if (-not $ready) { Say (Log-Tail); return }
    Check '3.download-started' ((Log-Count 'download|Download|loading') -gt 0) "log lines about the model: $(Log-Count 'download|Download|loading')"

    Start-Sleep -Seconds 3
    $welcome = [Win]::ByClass('PithOnboarding')
    if ([Win]::Visible($welcome)) { Shot '3-welcome-ready' $welcome }
    $done = $null
    if ([Win]::Visible($welcome)) { $done = Controls $welcome | Where-Object { $_.Text -eq 'Done' } | Select-Object -First 1 }
    Check '3.done-button' ([bool]$done) "Done button found: $([bool]$done); controls: $((Controls $welcome | ForEach-Object { $_.Text }) -join ', ')"
    if ($done) {
        [Win]::Click($done.Hwnd) | Out-Null
        $closed = Wait-Until { -not [Win]::Visible([Win]::ByClass('PithOnboarding')) } 15
        Check '3.done-closes' ([bool]$closed) "welcome window closed after Done: $([bool]$closed); onboarded marker: $(Test-Path "$Data\onboarded")"
    }

    Start-Pith $InstalledExe | Out-Null
    $window = Wait-Until { $h = [Win]::ByClass('PithHome'); if ([Win]::Visible($h)) { $h } } 30
    Check '3.home-opens' ([bool]$window) "starting pith.exe again opens Home in the running copy: $([bool]$window); pith processes: $(@(Pith-Processes).Count)"
    if ($window) { Start-Sleep -Seconds 2; Shot '3-home' $window }

    $process = @(Pith-Processes)
    Check '3.one-process' ($process.Count -eq 1) "pith.exe processes: $($process.Count)"
    Check '3.responding' (Pith-Responding) 'pith.exe responds'

    $labels = Tray-Labels
    if ($labels) { Check '3.tray-menu' (($labels -contains 'Quit') -and ($labels -contains 'Open Pith')) "tray menu: $($labels -join ' | ')" }
    else { Note '3.tray-menu' 'tray menu could not be opened by automation' }
    $icons = @(Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue | ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.ExecutablePath -like '*pith*' })
    $trayWindow = [Win]::ByClass('tray_icon_app')
    Note '3.tray-window' "tray-icon helper window exists in pith.exe: $($trayWindow -ne [IntPtr]::Zero); explorer running: $(@(Get-Process explorer -ErrorAction SilentlyContinue).Count -gt 0)"
    Note '3.notify-icons-all' "tray icons Windows knows: $((Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue | ForEach-Object { (Get-ItemProperty $_.PSPath).ExecutablePath }) -join '; ')"
    Note '3.notify-icon' "Windows lists a tray icon for pith.exe: $($icons.Count -gt 0); $(($icons | ForEach-Object { "$($_.ExecutablePath) promoted=$($_.IsPromoted)" }) -join '; ')"
    Shot '3-desktop-ready' $null

    $problems = Log-Problems
    Check '3.log-clean' ($problems.Count -eq 0) "problem lines in pith.log: $($problems -join ' || ')"
    Copy-Item $Log (Join-Path $Out 'pith-after-first-run.log') -ErrorAction SilentlyContinue
}
