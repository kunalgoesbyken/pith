. (Join-Path $PSScriptRoot 'lib.ps1')

$Typed = 'Hi Sarah, thanks for sending the revised contract. I reviewed the payment terms and they look good to'
$Continued = ' Let me know if that works for'
$MoreTyping = ' Thanks again for your help with'
$GhostWaitSeconds = 90
$ChangeWaitSeconds = 8
$QuietSeconds = 20
$Fixture = Join-Path $env:GITHUB_WORKSPACE 'crates\windows\fixtures\apps\field.html'
$ChromeExe = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
$NotepadExe = 'C:\Windows\System32\notepad.exe'

function Text-Grew($before, $seconds) {
    Wait-Until { $now = Field-Text; if ($now -and $now.Length -gt $before.Length) { $now } } $seconds 0.5
}

function Fresh-Ghost($text, $label) {
    [Win]::TypeText($text)
    $started = Get-Date
    $seen = Wait-Until { [Win]::OverlayVisible() } $GhostWaitSeconds 0.25
    $ms = [int]((Get-Date) - $started).TotalMilliseconds
    return @{ seen = [bool]$seen; ms = $ms }
}

function Exercise($label, $hwnd) {
    [Win]::Focus($hwnd, $true)
    Start-Sleep -Seconds 2
    [Win]::CenterClick($hwnd)
    Start-Sleep -Seconds 1

    $ghost = Fresh-Ghost $Typed $label
    Check "4.$label.ghost" $ghost.seen "ghost text overlay visible after typing: $($ghost.seen), $($ghost.ms) ms after the last key"
    Shot "4-$label-ghost" $null
    $reads = Field-Text
    Check "4.$label.reads" ($reads -and $reads.TrimEnd().EndsWith($Typed)) "text read back from the field ends with the typed text: $(if ($reads) { $reads.Substring([Math]::Max(0, $reads.Length - 50)) } else { 'nothing read' })"
    if (-not $ghost.seen) { Say (Log-Tail); return }

    $before = Field-Text
    [Win]::Press([Win]::VK_TAB)
    $after = Text-Grew $before $ChangeWaitSeconds
    $added = if ($after -and $after.StartsWith($before)) { $after.Substring($before.Length) } else { $null }
    Check "4.$label.tab" ($added -and $added.Trim().Length -gt 0) "Tab accepted: added text `"$added`""
    Shot "4-$label-after-tab" $null

    $ghost = Fresh-Ghost $Continued $label
    Check "4.$label.ghost-again" $ghost.seen "new suggestion after typing on: $($ghost.seen), $($ghost.ms) ms"
    if ($ghost.seen) {
        $before = Field-Text
        [Win]::Press([Win]::VK_ESCAPE)
        $hidden = Wait-Until { -not [Win]::OverlayVisible() } 4 0.25
        Start-Sleep -Seconds 2
        $after = Field-Text
        Check "4.$label.esc" ([bool]$hidden -and ($after -eq $before)) "Esc hid the suggestion: $([bool]$hidden); text unchanged: $($after -eq $before)"
    }

    $ghost = Fresh-Ghost $MoreTyping $label
    Check "4.$label.ghost-third" $ghost.seen "new suggestion after Esc and more typing: $($ghost.seen), $($ghost.ms) ms"
    if ($ghost.seen) {
        $before = Field-Text
        [Win]::Chord([Win]::VK_SHIFT, [Win]::VK_TAB)
        $after = Text-Grew $before $ChangeWaitSeconds
        $added = if ($after -and $after.StartsWith($before)) { $after.Substring($before.Length) } else { $null }
        $words = if ($added) { @($added.Trim() -split '\s+' | Where-Object { $_ }).Count } else { 0 }
        Check "4.$label.shift-tab" ($added -and $words -eq 1) "Shift+Tab accepted one word: added text `"$added`" ($words words)"
    }
    Check "4.$label.responding" (Pith-Responding) 'pith.exe responds'
}

function Stop-Own($ids) { foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } }

Step '4' {
    Check '4.pith-running' (@(Pith-Processes).Count -eq 1) "pith.exe processes: $(@(Pith-Processes).Count), path $((Pith-Processes | ForEach-Object { $_.ExecutablePath }) -join ', ')"

    $notepad = Start-Pith $NotepadExe
    $window = Wait-Until { $w = [Win]::TopByTitle('Notepad'); if ($w -ne [IntPtr]::Zero) { $w } } 30
    Check '4.notepad.window' ([bool]$window) "Notepad window: $([bool]$window); windows: $(([Win]::TopWindows() | ForEach-Object { ($_ -split '\|')[2..3] -join ':' }) -join '; ')"
    if ($window) {
        Step '4.notepad' { Exercise 'notepad' $window }
        Stop-Own @([Win]::PidOf($window), $notepad)
    }

    $profile = Join-Path $env:RUNNER_TEMP 'pith-chrome'
    Remove-Item $profile -Recurse -Force -ErrorAction SilentlyContinue
    foreach ($field in 'textarea', 'password') {
        $title = "pith-fixture-$field"
        $url = 'file:///' + $Fixture.Replace('\', '/') + "?field=$field&title=$title"
        $arguments = "--user-data-dir=`"$profile-$field`" --no-first-run --no-default-browser-check --no-sandbox `"$url`""
        Start-Pith $ChromeExe $arguments | Out-Null
        $window = Wait-Until { $w = [Win]::TopByTitle($title); if ($w -ne [IntPtr]::Zero) { $w } } 45
        Check "4.chrome-$field.window" ([bool]$window) "Chrome window titled ${title}: $([bool]$window)"
        if ($window -and $field -eq 'textarea') { Step '4.chrome' { Exercise 'chrome' $window } }
        if ($window -and $field -eq 'password') {
            Step '4.password' {
                [Win]::Focus($window, $true)
                Start-Sleep -Seconds 2
                [Win]::CenterClick($window)
                Start-Sleep -Seconds 1
                Wait-Until { -not [Win]::OverlayVisible() } 5 0.25 | Out-Null
                [Win]::TypeText($Typed)
                $leaked = Wait-Until { [Win]::OverlayVisible() } $QuietSeconds 0.25
                Shot '4-chrome-password' $null
                [Win]::Press([Win]::VK_TAB)
                Start-Sleep -Seconds 2
                Check '4.password.silent' (-not $leaked) "no suggestion was drawn for $QuietSeconds s in a password field: $(-not $leaked)"
                $chrome = @(Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -like "*pith-chrome-$field*" })
                Stop-Own ($chrome | ForEach-Object { $_.ProcessId })
            }
        }
        $chrome = @(Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -like "*pith-chrome-$field*" })
        Stop-Own ($chrome | ForEach-Object { $_.ProcessId })
    }
    Copy-Item $Log (Join-Path $Out 'pith-after-typing.log') -ErrorAction SilentlyContinue
}
