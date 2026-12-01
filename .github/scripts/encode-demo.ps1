param(
  [Parameter(Mandatory)][string]$Ffmpeg,
  [Parameter(Mandatory)][string]$Name,
  [Parameter(Mandatory)][string]$Directory
)

$ErrorActionPreference = "Stop"
$MaxMp4Bytes = 3MB
$MaxWebpBytes = 4000000
$Mp4Crfs = 14, 17, 20, 23, 26, 30
$WebpQualities = 70, 55, 40, 28
$WebpWidth = 960
$WebpFps = 12
$Fps = 30

function Invoke-Ffmpeg([string[]]$Arguments) {
  & $Ffmpeg -hide_banner -loglevel error -y @Arguments
  if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed: $Arguments" }
}

function Write-Smallest([string]$Path, [object[]]$Settings, [long]$Limit, [scriptblock]$Encode) {
  foreach ($setting in $Settings) {
    & $Encode $setting
    if ((Get-Item $Path).Length -le $Limit) { return }
  }
  Write-Warning "$Path is over $Limit bytes at the lowest setting"
}

$capture = Join-Path $Directory "$Name-capture.mkv"
$mp4 = Join-Path $Directory "pith-$Name.mp4"
$webp = Join-Path $Directory "pith-$Name.webp"

Write-Smallest $mp4 $Mp4Crfs $MaxMp4Bytes {
  param($crf)
  Invoke-Ffmpeg @("-i", $capture, "-vf", "fps=$Fps", "-c:v", "libx264", "-preset", "slow", "-crf", $crf, "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-an", $mp4)
}

Write-Smallest $webp $WebpQualities $MaxWebpBytes {
  param($quality)
  Invoke-Ffmpeg @("-i", $capture, "-vf", "fps=$WebpFps,scale=${WebpWidth}:-2:flags=lanczos", "-c:v", "libwebp", "-q:v", $quality, "-preset", "text", "-compression_level", "6", "-loop", "0", "-an", $webp)
}

"{0}: mp4 {1:N2} MB, webp {2:N2} MB" -f $Name, ((Get-Item $mp4).Length / 1MB), ((Get-Item $webp).Length / 1MB)
