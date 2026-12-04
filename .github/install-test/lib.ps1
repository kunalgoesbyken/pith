$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Path (Join-Path $PSScriptRoot 'Win.cs') -ReferencedAssemblies System.Drawing

$Repo = 'kunalgoesbyken/pith'
$Tag = $env:PITH_TAG
$Version = $Tag.TrimStart('v')
$RunId = $env:PITH_RUN
$Out = Join-Path $env:GITHUB_WORKSPACE 'install-test-out'
$Downloads = Join-Path $env:RUNNER_TEMP 'pith-release'
$Results = Join-Path $Out 'results.jsonl'
$InstallRoot = Join-Path $env:LOCALAPPDATA 'PithApp'
$InstalledExe = Join-Path $InstallRoot 'current\pith.exe'
$UpdateExe = Join-Path $InstallRoot 'Update.exe'
$Data = Join-Path $env:LOCALAPPDATA 'Pith\data'
$Config = Join-Path $env:APPDATA 'Pith\config\config.toml'
$Log = Join-Path $Data 'pith.log'
$Shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Pith.lnk'
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PithApp'
$Automation = [Windows.Automation.AutomationElement]

New-Item -ItemType Directory -Force $Out | Out-Null

function Say($text) { Write-Host $text }

function Check($id, $ok, $evidence) {
    $status = if ($ok) { 'PASS' } else { 'FAIL' }
    Say "[$status] $id : $evidence"
    $row = [pscustomobject]@{ id = $id; status = $status; evidence = [string]$evidence }
    Add-Content -Path $Results -Value ($row | ConvertTo-Json -Compress) -Encoding UTF8
}

function Note($id, $evidence) {
    Say "[NOTE] $id : $evidence"
    $row = [pscustomobject]@{ id = $id; status = 'NOTE'; evidence = [string]$evidence }
    Add-Content -Path $Results -Value ($row | ConvertTo-Json -Compress) -Encoding UTF8
}

function Step($id, [scriptblock]$body) {
    try { & $body }
    catch {
        Check "$id.crash" $false ($_ | Out-String)
        try { [Win]::ShotScreen((Join-Path $Out "$id-crash.png")) } catch { }
    }
}

function Wait-Until([scriptblock]$condition, $seconds, $every = 1) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $value = & $condition
        if ($value) { return $value }
        Start-Sleep -Milliseconds ([int]($every * 1000))
    }
    return $null
}

function Shot($name, $hwnd) {
    $path = Join-Path $Out "$name.png"
    if ($hwnd -and $hwnd -ne [IntPtr]::Zero) { [Win]::ShotWindow($hwnd, $path) } else { [Win]::ShotScreen($path) }
}

function Pith-Processes { @(Get-CimInstance Win32_Process -Filter "Name='pith.exe'") }

function Pith-Responding {
    $all = @(Get-Process pith -ErrorAction SilentlyContinue)
    return ($all.Count -gt 0) -and -not ($all | Where-Object { -not $_.Responding })
}

function Log-Tail { if (Test-Path $Log) { (Get-Content $Log -Tail 40) -join "`n" } else { 'no pith.log' } }

function Log-Count($pattern) {
    if (-not (Test-Path $Log)) { return 0 }
    return @(Select-String -Path $Log -Pattern $pattern).Count
}

function Log-Problems {
    if (-not (Test-Path $Log)) { return @() }
    return @(Select-String -Path $Log -Pattern 'panic|error|fatal|failed|could not|not (created|refreshed|applied|staged)' | ForEach-Object { $_.Line })
}

function Parse-Controls($rows) {
    foreach ($row in $rows) {
        if ($row -match '^(-?\d+)\|(\d+)\|([^|]*)\|(.*)\|(-?\d+),(-?\d+),(-?\d+),(-?\d+)\|style=(\d+)\|visible=(\w+)\|enabled=(\w+)$') {
            [pscustomobject]@{
                Hwnd = [IntPtr][int64]$Matches[1]; Pid = [int]$Matches[2]; Class = $Matches[3]; Text = $Matches[4]
                Rect = @([int]$Matches[5], [int]$Matches[6], [int]$Matches[7], [int]$Matches[8])
                Style = [int]$Matches[9]; Visible = ($Matches[10] -eq 'True'); Enabled = ($Matches[11] -eq 'True')
            }
        }
    }
}

function Controls($hwnd) { @(Parse-Controls ([Win]::Children($hwnd))) }

function Start-Pith($exe, $arguments = '') {
    $started = [Win]::StartLimited($exe, $arguments, (Split-Path $exe))
    Say "started $exe as pid $started"
    return $started
}

function Home-Window {
    $window = [Win]::ByClass('PithHome')
    if (-not [Win]::Visible($window)) {
        Start-Pith $InstalledExe | Out-Null
        $window = Wait-Until { $found = [Win]::ByClass('PithHome'); if ([Win]::Visible($found)) { $found } } 60
    }
    return $window
}

function Field-Text {
    $element = $Automation::FocusedElement
    $texts = @()
    $pattern = $null
    if ($element.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) { $texts += $pattern.Current.Value }
    if ($element.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern, [ref]$pattern)) { $texts += $pattern.DocumentRange.GetText(-1) }
    $texts += [Win]::FocusedText()
    return ($texts | Where-Object { $_ } | Sort-Object Length -Descending | Select-Object -First 1)
}

function Class-Condition($class) {
    [Windows.Automation.PropertyCondition]::new($Automation::ClassNameProperty, $class)
}

function Type-Condition($type) {
    [Windows.Automation.PropertyCondition]::new($Automation::ControlTypeProperty, $type)
}

function Buttons-In($windowFilter) {
    $kind = Type-Condition ([Windows.Automation.ControlType]::Button)
    $buttons = @()
    foreach ($window in $Automation::RootElement.FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) {
        if ($window.Current.ClassName -match $windowFilter) {
            foreach ($button in $window.FindAll('Descendants', $kind)) { $buttons += $button }
        }
    }
    return $buttons
}

function Tray-Buttons { @(Buttons-In 'Shell_TrayWnd|Overflow|NotifyIcon') }

function Tray-Icon {
    $chevron = Buttons-In 'Shell_TrayWnd' | Where-Object { $_.Current.Name -match 'Hidden Icons' } | Select-Object -First 1
    if ($chevron) {
        $chevron.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Seconds 1
        $icon = Buttons-In 'Overflow|NotifyIcon' | Where-Object { $_.Current.Name -like '*Pith*' } | Select-Object -First 1
        if ($icon) { return $icon }
    }
    return (Buttons-In 'Shell_TrayWnd' | Where-Object { $_.Current.Name -like '*Pith*' -and $_.Current.Name -notmatch 'running window|pinned' } | Select-Object -First 1)
}

function Tray-Menu-Items {
    @($Automation::RootElement.FindAll('Descendants', (Type-Condition ([Windows.Automation.ControlType]::MenuItem))))
}

function Open-Tray-Menu {
    $icon = Tray-Icon
    if (-not $icon) {
        Note 'tray' ('no Pith icon in the tray. Buttons seen: ' + ((Tray-Buttons | ForEach-Object { $_.Current.Name }) -join '; '))
        [Win]::Press([Win]::VK_ESCAPE)
        return $false
    }
    $rect = $icon.Current.BoundingRectangle
    [Win]::Click([int]($rect.X + $rect.Width / 2), [int]($rect.Y + $rect.Height / 2), $true)
    $opened = Wait-Until { Tray-Menu-Items | Where-Object { $_.Current.Name -eq 'Quit' } } 8 1
    if ($opened) { Shot ('tray-menu-' + (Get-Date -Format HHmmss)) $null }
    return [bool]$opened
}

function Tray-Choose($label) {
    if (-not (Open-Tray-Menu)) { return $null }
    $item = Tray-Menu-Items | Where-Object { $_.Current.Name -match $label } | Select-Object -First 1
    if (-not $item) { return $null }
    $name = $item.Current.Name
    $invoke = $null
    if ($item.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$invoke)) { $invoke.Invoke() }
    else {
        $rect = $item.Current.BoundingRectangle
        [Win]::Click([int]($rect.X + $rect.Width / 2), [int]($rect.Y + $rect.Height / 2), $false)
    }
    return $name
}

function Tray-Labels {
    if (-not (Open-Tray-Menu)) { return $null }
    $labels = @(Tray-Menu-Items | ForEach-Object { $_.Current.Name })
    [Win]::Press([Win]::VK_ESCAPE)
    return $labels
}

$NavRole = 'ControlType.RadioButton'
$ToggleRole = 'ControlType.CheckBox'

function Role-Of($control) {
    try { $Automation::FromHandle($control.Hwnd).Current.ControlType.ProgrammaticName } catch { '' }
}

function Buttons-With-Role($window, $role) {
    Controls $window | Where-Object { $_.Class -eq 'Button' -and (Role-Of $_) -eq $role }
}

function Find-Control($window, $text, $role) {
    Controls $window | Where-Object { $_.Class -eq 'Button' -and $_.Text.Replace('&&', '&') -eq $text -and (Role-Of $_) -eq $role } | Sort-Object { $_.Rect[0] } | Select-Object -First 1
}

function Set-Toggle($window, $page, $text, $want) {
    [Win]::Focus($window, $false)
    $nav = Find-Control $window $page $NavRole
    [Win]::Click($nav.Hwnd) | Out-Null
    Start-Sleep -Milliseconds 800
    $toggle = Find-Control $window $text $ToggleRole
    if ($toggle -and ([Win]::Checked($toggle.Hwnd) -ne [int]$want)) { [Win]::Click($toggle.Hwnd) | Out-Null; Start-Sleep -Milliseconds 800 }
    $toggle = Find-Control $window $text $ToggleRole
    return [Win]::Checked($toggle.Hwnd)
}
