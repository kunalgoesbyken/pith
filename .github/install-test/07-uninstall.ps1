. (Join-Path $PSScriptRoot 'lib.ps1')

$UninstallWaitSeconds = 90
$StartWaitSeconds = 120
$QuitWaitSeconds = 20
$AutostartToggle = 'Start with Windows'

function Leftovers {
    @(
        @{ name = 'program folder'; path = $InstallRoot },
        @{ name = 'shortcut'; path = $Shortcut },
        @{ name = 'Apps entry'; path = $UninstallKey }
    ) | Where-Object { Test-Path $_.path } | ForEach-Object { $_.name }
}

function Autostart-Value { (Get-ItemProperty $RunKey -Name Pith -ErrorAction SilentlyContinue).Pith }

function Test-Portable($label, $exe) {
    $readyBefore = Log-Count 'ready \('
    $started = Start-Pith $exe
    $window = Wait-Until { $w = [Win]::ByClass('PithHome'); if ([Win]::Visible($w)) { $w } } $StartWaitSeconds 1
    Check "7.$label.starts" ([bool]$window) "Home window appeared: $([bool]$window)"
    $ready = Wait-Until { (Log-Count 'ready \(') -gt $readyBefore } $StartWaitSeconds 1
    Check "7.$label.ready" ([bool]$ready) "model loaded again from the kept data folder: $([bool]$ready)"
    $process = @(Pith-Processes)
    Check "7.$label.path" (($process.Count -eq 1) -and ($process[0].ExecutablePath -eq $exe)) "running: $(($process | ForEach-Object { $_.ExecutablePath }) -join ', ')"
    if ($window) { Shot "7-$label-home" $window }
    Check "7.$label.responding" (Pith-Responding) 'pith.exe responds'
    $chosen = Tray-Choose '^Quit$'
    if ($chosen) {
        $gone = Wait-Until { @(Pith-Processes).Count -eq 0 } $QuitWaitSeconds 1
        Check "7.$label.quits" ([bool]$gone) "tray Quit ended the process: $([bool]$gone)"
    } else {
        Note "7.$label.quits" 'tray Quit could not be clicked by automation; the process is stopped by id'
    }
    Pith-Processes | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
    Start-Sleep -Seconds 2
}

Step '7' {
    $script = Join-Path $env:TEMP 'probe.vbs'
    Set-Content $script 'CreateObject("WScript.Shell").RegWrite "HKCU\Software\Microsoft\Windows\CurrentVersion\Run\PithProbe", "probe", "REG_SZ"'
    $probeCode = [Win]::RunLimited((Join-Path $env:SystemRoot 'System32\wscript.exe'), "//B //Nologo `"$script`"", $env:TEMP, 15000)
    $probe = (Get-ItemProperty $RunKey -Name PithProbe -ErrorAction SilentlyContinue).PithProbe
    Note '7.harness-probe' "a restricted-token process wrote HKCU Run (exit $probeCode); the elevated shell sees it: $([bool]$probe)"
    Remove-ItemProperty $RunKey -Name PithProbe -ErrorAction SilentlyContinue
    $window = Home-Window
    $state = Set-Toggle $window 'General' $AutostartToggle $true
    $value = Wait-Until { Autostart-Value } 10
    $hives = (Get-ChildItem Registry::HKEY_USERS -ErrorAction SilentlyContinue | ForEach-Object { $run = Join-Path $_.PSPath 'Software\Microsoft\Windows\CurrentVersion\Run'; "$($_.PSChildName): $(((Get-ItemProperty $run -ErrorAction SilentlyContinue).PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' } | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ', ')" }) -join ' | '
    Note '7.run-keys' "user: $env:USERNAME $([Security.Principal.WindowsIdentity]::GetCurrent().User.Value); all loaded hives: $hives; pith log lines about start with Windows: $(@(Select-String -Path $Log -Pattern 'start with').Count)"
    Check '7.autostart-on' (($state -eq 1) -and $value) "Start with Windows on; Run value: $value; registry: $((reg.exe query 'HKCU\Software\Microsoft\Windows\CurrentVersion\Run') -join ' / '); log: $((Get-Content $Log -Tail 3) -join ' / ')"
    $runningBefore = @(Pith-Processes | ForEach-Object { $_.ProcessId })
    Shot '7-before-uninstall' $null

    $uninstall = Start-Process $UpdateExe -ArgumentList '--uninstall', '--silent' -WorkingDirectory $env:TEMP -PassThru
    $uninstall.WaitForExit($UninstallWaitSeconds * 1000) | Out-Null
    $code = $uninstall.ExitCode
    Check '7.uninstall.exit' ($code -eq 0) "Update.exe --uninstall --silent (full runner token) exit code $code, with Pith running (pids $($runningBefore -join ','))"
    Wait-Until { -not (Test-Path $InstalledExe) } $UninstallWaitSeconds 1 | Out-Null
    Wait-Until { -not (Test-Path $InstallRoot) } 30 1 | Out-Null
    $left = @(Leftovers)
    $errors = @([Win]::TopWindows() | Where-Object { $_ -match 'Application Error' })
    Check '7.uninstall.no-error-dialog' ($errors.Count -eq 0) "error dialogs: $($errors -join '; ')"
    Check '7.uninstall.files' ($left.Count -eq 0) "left behind: $($left -join ', '); install folder: $((Get-ChildItem $InstallRoot -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }) -join '; ')"
    Check '7.uninstall.autostart' (-not (Autostart-Value)) "Run value after uninstall: $(Autostart-Value)"
    $gone = Wait-Until { @(Pith-Processes).Count -eq 0 } 30 1
    Check '7.uninstall.process' ([bool]$gone) "pith processes left: $(((Pith-Processes) | ForEach-Object { "$($_.ProcessId) $($_.ExecutablePath)" }) -join '; ')"

    $kept = @{
        'pith.log' = (Test-Path $Log)
        'models' = (Test-Path "$Data\models")
        'onboarded' = (Test-Path "$Data\onboarded")
        'config.toml' = (Test-Path $Config)
    }
    Check '7.uninstall.data' (-not ($kept.Values -contains $false)) "docs/uninstall.md says settings, model and data stay: $(($kept.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ', ')"
    Shot '7-after-uninstall' $null

    $portable = Join-Path $env:RUNNER_TEMP 'portable'
    New-Item -ItemType Directory -Force $portable | Out-Null
    Copy-Item (Join-Path $Downloads 'pith.exe') $portable
    Step '7.portable-exe' { Test-Portable 'exe' (Join-Path $portable 'pith.exe') }

    $zip = Join-Path $Downloads "pith-$Version-x64-portable.zip"
    if (-not (Test-Path $zip)) { Note '7.zip' 'no portable zip in this run (only a Release workflow run builds it)' }
    else {
        $unpacked = Join-Path $env:RUNNER_TEMP 'unpacked'
        New-Item -ItemType Directory -Force $unpacked | Out-Null
        Expand-Archive $zip -DestinationPath $unpacked -Force
        $folder = Get-ChildItem $unpacked -Directory | Select-Object -First 1
        $zipExe = Join-Path $folder.FullName 'pith.exe'
        Check '7.zip.contents' (Test-Path $zipExe) "zip holds: $((Get-ChildItem $unpacked -Recurse -File | ForEach-Object { $_.FullName.Replace($unpacked, '') }) -join '; ')"
        Step '7.portable-zip' { Test-Portable 'zip' $zipExe }

    }

    $after = @(Leftovers)
    Note '7.after-portable' "after the portable runs: left $($after -join ', '); Run value: $(Autostart-Value); docs say Pith re-adds the Start menu shortcut at each start"
    Copy-Item $Log (Join-Path $Out 'pith-final.log') -ErrorAction SilentlyContinue
}
