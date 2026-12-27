# The Preview build and Release build buttons of the hot Mirai's status window (scripts/hot.ps1) run this.
#   pwsh -File scripts/build-button.ps1 preview
# Closes only the Mirai that runs from the program it replaces, so the hot Mirai stays open.
param([Parameter(Mandatory)] [ValidateSet('preview', 'release')] [string]$Kind)

$project = Split-Path $PSScriptRoot
$program = Join-Path $project "target\$Kind\mirai.exe"
$waitSeconds = 5
$Host.UI.RawUI.WindowTitle = "Mirai $Kind build"
Set-Location $project

function Get-ReplacedMirai { Get-Process -Name 'mirai' -ErrorAction SilentlyContinue | Where-Object Path -eq $program }

Write-Host "1/2 Closing the $Kind Mirai" -ForegroundColor Cyan
Get-ReplacedMirai | ForEach-Object { $_.CloseMainWindow() | Out-Null }
$deadline = (Get-Date).AddSeconds($waitSeconds)
while ((Get-ReplacedMirai) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 300 }
Get-ReplacedMirai | Stop-Process -Force
Write-Host '✓ Closed, or was not running' -ForegroundColor Green

Write-Host "2/2 Building" -ForegroundColor Cyan
& pwsh -NoProfile -File (Join-Path $PSScriptRoot 'build.ps1') $Kind
if ($LASTEXITCODE -eq 0) {
    Write-Host "✓ All done: $program" -ForegroundColor Green
} else {
    Write-Host 'The build failed. The errors are above.' -ForegroundColor Red
}
Read-Host 'Press Enter to close'
