. (Join-Path $PSScriptRoot 'lib.ps1')

$rows = @(Get-Content $Results -ErrorAction SilentlyContinue | ForEach-Object { $_ | ConvertFrom-Json })
$crashes = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error', 'Windows Error Reporting' } -MaxEvents 50 -ErrorAction SilentlyContinue | Where-Object { $_.Message -match 'pith' })
$crashText = if ($crashes.Count -gt 0) { ($crashes | ForEach-Object { ($_.Message -replace '\s+', ' ') }) -join '; ' } else { 'none' }
$crashes | ForEach-Object { $_.TimeCreated.ToString('o') + ' ' + $_.ProviderName + "`n" + $_.Message + "`n" } | Set-Content (Join-Path $Out 'crash-events.txt')
Check 'crash-events' ($crashes.Count -eq 0) "Windows application crash events naming pith: $crashText"
$rows = @(Get-Content $Results | ForEach-Object { $_ | ConvertFrom-Json })

$lines = @("## Installed Pith $Tag on a clean Windows runner", '', '| Check | Result | Evidence |', '|---|---|---|')
foreach ($row in $rows) {
    $evidence = ($row.evidence -replace '\|', '/' -replace "`r?`n", ' ')
    if ($evidence.Length -gt 400) { $evidence = $evidence.Substring(0, 400) + '...' }
    $lines += "| $($row.id) | $($row.status) | $evidence |"
}
$lines | Out-File $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8
$lines | Set-Content (Join-Path $Out 'summary.md')
$failed = @($rows | Where-Object { $_.status -eq 'FAIL' })
Say "$($failed.Count) failed checks"
if ($failed.Count -gt 0) { exit 1 }
