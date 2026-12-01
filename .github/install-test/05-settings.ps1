. (Join-Path $PSScriptRoot 'lib.ps1')

$PageLabels = 'Home', 'General', 'Shortcuts', 'Apps', 'Model', 'About you', 'Memory', 'Privacy & data'


$PageSettleMs = 700
$ToggleSettleMs = 450
$SlowMs = 1500
$SearchText = 'pith install test'
$AboutText = 'I am testing the installer on a clean runner.'
$timings = New-Object System.Collections.Generic.List[string]

function Find-Control($window, $text, $style) {
    Controls $window | Where-Object { $_.Class -eq 'Button' -and $_.Style -eq $style -and $_.Text.Replace('&&', '&') -eq $text } | Sort-Object { $_.Rect[0] } | Select-Object -First 1
}

function Healthy($window) { (Pith-Responding) -and -not [Win]::Hung($window) }

function Open-Page($window, $label) {
    $nav = Find-Control $window $label $NavStyle
    if (-not $nav) { return $null }
    $ms = [Win]::Click($nav.Hwnd)
    $timings.Add("nav $label,$ms")
    Start-Sleep -Milliseconds $PageSettleMs
    return $ms
}

function Close-Dialogs($pidValue) {
    $found = @([Win]::TopWindows() | Where-Object { $_ -match '\|#32770\|' -and $_ -match "\|$pidValue\|" })
    if ($found.Count -gt 0) { [Win]::Press([Win]::VK_ESCAPE) }
    return $found
}

function Type-In($window, $edit, $text) {
    [Win]::Focus($window, $false)
    $r = $edit.Rect
    [Win]::Click([int](($r[0] + $r[2]) / 2), [int](($r[1] + $r[3]) / 2), $false)
    Start-Sleep -Milliseconds 300
    [Win]::TypeText($text)
    Start-Sleep -Milliseconds 800
}

function Clear-Field {
    [Win]::Chord([Win]::VK_CONTROL, 0x41)
    [Win]::Press(0x08)
    Start-Sleep -Milliseconds 500
}

function Visit-Page($window, $label) {
    $safe = ($label -replace '[^a-z]', '').ToLower()
    $ms = Open-Page $window $label
    Check "5.page.$safe" ($null -ne $ms -and $ms -ge 0) "opened $label in $ms ms"
    if ($null -eq $ms) { return }
    Shot "5-page-$safe" $window
    Check "5.page.$safe.healthy" (Healthy $window) "pith.exe responding after opening $label"
    if ($ms -gt $SlowMs) { Note "5.slow" "opening $label took $ms ms" }

    $names = @(Controls $window | Where-Object { $_.Class -eq 'Button' -and $_.Style -eq $ToggleStyle -and $_.Visible -and $_.Enabled } | ForEach-Object { $_.Text })
    Note "5.toggles.$safe" "toggles on $label : $($names -join ' | ')"
    foreach ($name in $names) {
        $control = Find-Control $window $name $ToggleStyle
        if (-not $control) { Check "5.toggle.$safe.$name" $false 'control disappeared before the click'; continue }
        $first = [Win]::Checked($control.Hwnd)
        $ms1 = [Win]::Click($control.Hwnd)
        Start-Sleep -Milliseconds $ToggleSettleMs
        $dialogs = Close-Dialogs $control.Pid
        $control = Find-Control $window $name $ToggleStyle
        $second = if ($control) { [Win]::Checked($control.Hwnd) } else { -2 }
        $ms2 = if ($control) { [Win]::Click($control.Hwnd) } else { -2 }
        Start-Sleep -Milliseconds $ToggleSettleMs
        $control = Find-Control $window $name $ToggleStyle
        $third = if ($control) { [Win]::Checked($control.Hwnd) } else { -2 }
        $timings.Add("toggle $label/$name,$ms1,$ms2")
        $worked = ($first -ne $second) -and ($first -eq $third)
        Check "5.toggle.$safe.$name" ($worked -and (Healthy $window)) "state $first -> $second -> $third, click $ms1 ms and $ms2 ms, dialogs $($dialogs.Count), healthy $(Healthy $window)"
        if ([Math]::Max($ms1, $ms2) -gt $SlowMs) { Note '5.slow' "toggle $name on $label took $ms1 and $ms2 ms" }
    }
}

Step '5' {
    $before = @(Pith-Processes | ForEach-Object { $_.ProcessId })
    $window = Home-Window
    Check '5.home' ([bool]$window) "Home window open: $([bool]$window)"
    if (-not $window) { return }
    [Win]::Focus($window, $false)
    Start-Sleep -Seconds 1
    ([Win]::Children($window)) | Set-Content (Join-Path $Out '5-home-controls.txt')

    foreach ($label in $PageLabels) {
        Visit-Page $window $label
        if ($label -eq 'Memory') {
            $edit = Controls $window | Where-Object { $_.Class -match 'Edit' -and $_.Visible } | Select-Object -First 1
            Check '5.memory-search.field' ([bool]$edit) "search field found: $([bool]$edit)"
            if ($edit) {
                Type-In $window $edit $SearchText
                Shot '5-memory-search' $window
                Check '5.memory-search' (Healthy $window) "typed a search, pith.exe responds"
                Clear-Field
            }
        }
        if ($label -eq 'About you') {
            $edit = Controls $window | Where-Object { $_.Class -match 'Edit' -and $_.Visible } | Select-Object -First 1
            Check '5.about-you.field' ([bool]$edit) "About you field found: $([bool]$edit)"
            if ($edit) {
                Type-In $window $edit $AboutText
                Shot '5-about-you' $window
                Check '5.about-you' (Healthy $window) 'typed in About you, pith.exe responds'
                Clear-Field
            }
        }
    }

    $after = @(Pith-Processes | ForEach-Object { $_.ProcessId })
    Check '5.no-crash' (($after -join ',') -eq ($before -join ',')) "pith pids before $($before -join ',') after $($after -join ',')"
    $timings | Set-Content (Join-Path $Out '5-timings.csv')
    $problems = Log-Problems
    Check '5.log-clean' ($problems.Count -eq 0) "problem lines in pith.log: $($problems -join ' || ')"
    Copy-Item $Log (Join-Path $Out 'pith-after-settings.log') -ErrorAction SilentlyContinue
}
