param(
    [Parameter(Mandatory)][string]$Exe,
    [int]$Seconds = 15
)

$ErrorActionPreference = 'Stop'
$process = Start-Process -FilePath (Resolve-Path $Exe) -PassThru
Start-Sleep -Seconds $Seconds
if ($process.HasExited) {
    Get-Process pith -ErrorAction SilentlyContinue | Format-Table Id, StartTime, Path | Out-String | Write-Host
    Get-ChildItem "$env:LOCALAPPDATA\Pith" -Recurse -Filter "*.log" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "--- $($_.FullName)"; Get-Content $_.FullName -Tail 40 }
    throw "$Exe exited with code $($process.ExitCode) within $Seconds s of starting"
}
$log = Join-Path $env:LOCALAPPDATA "Pith\data\pith.log"
if ((Test-Path $log) -and (Select-String -Path $log -Pattern "switching to the build for it" -Quiet)) { throw "Pith tried to switch builds on a CPU that has AVX2" }
Stop-Process -Id $process.Id -Force
$process.WaitForExit()
"$Exe was still running after $Seconds s"
