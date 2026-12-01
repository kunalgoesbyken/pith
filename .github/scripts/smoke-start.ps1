param(
    [Parameter(Mandatory)][string]$Exe,
    [int]$Seconds = 15
)

$ErrorActionPreference = 'Stop'
$process = Start-Process -FilePath (Resolve-Path $Exe) -PassThru
Start-Sleep -Seconds $Seconds
if ($process.HasExited) { throw "$Exe exited with code $($process.ExitCode) within $Seconds s of starting" }
Stop-Process -Id $process.Id -Force
$process.WaitForExit()
"$Exe was still running after $Seconds s"
