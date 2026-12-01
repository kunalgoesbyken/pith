. (Join-Path $PSScriptRoot 'lib.ps1')

Step '2' {
    $dumps = Join-Path $Out 'dumps'
    New-Item -ItemType Directory -Force $dumps | Out-Null
    $reporting = 'HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps'
    New-Item $reporting -Force | Out-Null
    Set-ItemProperty $reporting -Name DumpFolder -Value $dumps
    Set-ItemProperty $reporting -Name DumpType -Value 2 -Type DWord
    $before = @(Pith-Processes)
    $dialogsBefore = @([Win]::TopWindows() | Where-Object { $_ -match '\|#32770\|' })
    Check '2.clean' (($before.Count -eq 0) -and -not (Test-Path $InstallRoot)) "pith processes $($before.Count), install folder exists $(Test-Path $InstallRoot)"

    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    Note '2.account' "runner user $env:USERNAME, elevated token: $admin. The installer is started with a restricted medium-integrity token, like a normal user who clicks it."

    $setup = Join-Path $Downloads 'pith-setup.exe'
    $mark = Get-Content "$setup`:Zone.Identifier" -ErrorAction SilentlyContinue
    Note '2.smartscreen' "the download has no mark of the web (gh download), so SmartScreen and Smart App Control are not exercised here. Zone.Identifier: $([bool]$mark)"

    $started = Get-Date
    $code = [Win]::RunLimited($setup, '', $Downloads, 300000)
    Check '2.setup.exit' ($code -eq 0) "pith-setup.exe (no flags, like a double click) exit code $code after $([int]((Get-Date) - $started).TotalSeconds) s"

    $files = @($InstalledExe, $UpdateExe)
    $missing = @($files | Where-Object { -not (Test-Path $_) })
    Check '2.files' ($missing.Count -eq 0) "missing: $($missing -join ', '); tree: $((Get-ChildItem $InstallRoot -Recurse -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Replace($InstallRoot, '') }) -join '; ')"

    $linked = Wait-Until { Test-Path $Shortcut } 30
    $target = if ($linked) { (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut).TargetPath } else { '' }
    Check '2.shortcut' ([bool]$linked -and ($target -like "$InstallRoot*")) "Start menu shortcut exists $([bool]$linked), target $target"

    $uninstallEntry = Test-Path $UninstallKey
    Check '2.apps-entry' $uninstallEntry "Settings, Apps entry (HKCU Uninstall\PithApp) exists: $uninstallEntry"

    $running = Wait-Until { $p = Pith-Processes; if ($p.Count -gt 0) { $p } } 40
    Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine, CreationDate | Format-Table -AutoSize -Wrap | Out-String -Width 400 | Set-Content (Join-Path $Out '2-processes.txt')
    foreach ($dialog in @([Win]::TopWindows() | Where-Object { $_ -match '\|#32770\|' -and $dialogsBefore -notcontains $_ })) {
        $handle = [IntPtr][int64]($dialog -split '\|')[0]
        Shot '2-dialog' $handle
        Note '2.dialog' "$dialog; texts: $((Controls $handle | ForEach-Object { $_.Text }) -join ' / ')"
    }
    foreach ($place in $InstallRoot, $env:TEMP, "$env:LOCALAPPDATA\Velopack") {
        Get-ChildItem $place -Filter '*.log' -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -gt $started } | ForEach-Object { Copy-Item $_.FullName (Join-Path $Out ("2-" + $_.Name)) }
    }
    Shot '2-desktop-before-check' $null
    if (-not $running) {
        Note '2.log-after-setup' "pith.log after setup: $(Log-Tail)"
        Start-Pith $InstalledExe | Out-Null
        $again = Wait-Until { $p = Pith-Processes; if ($p.Count -gt 0) { $p } } 20
        Note '2.start-limited' "started again with a restricted token, running after 20 s: $([bool]$again); log: $(Log-Tail)"
        if (-not $again) {
            Start-Process $InstalledExe
            $elevated = Wait-Until { $p = Pith-Processes; if ($p.Count -gt 0) { $p } } 20
            Note '2.start-elevated' "started with the full runner token, running after 20 s: $([bool]$elevated); log: $(Log-Tail)"
            $running = $elevated
        } else { $running = $again }
    }
    Check '2.started' ([bool]$running) "pith process after setup: $(if ($running) { ($running | ForEach-Object { "$($_.ProcessId) $($_.ExecutablePath) [$($_.CommandLine)]" }) -join '; ' } else { 'none' })"
    if ($running) {
        $paths = @($running | ForEach-Object { $_.ExecutablePath })
        Check '2.installed-copy' (($paths | Where-Object { $_ -ne $InstalledExe }).Count -eq 0) "running from: $($paths -join ', '); expected $InstalledExe"
    }

    $same = (Get-FileHash $InstalledExe -Algorithm SHA256).Hash -eq (Get-FileHash (Join-Path $Downloads 'pith.exe') -Algorithm SHA256).Hash
    Check '2.same-exe' $same "installed pith.exe equals the release pith.exe asset: $same"

    Shot '2-desktop-after-install' $null
    $dialogs = @([Win]::TopWindows() | Where-Object { $_ -match '\|#32770\|' -and $dialogsBefore -notcontains $_ })
    Check '2.no-prompt' ($dialogs.Count -eq 0) "dialogs open: $($dialogs -join '; ')"
    ([Win]::TopWindows()) | Set-Content (Join-Path $Out '2-windows.txt')
}
