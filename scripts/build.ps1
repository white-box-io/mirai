# Builds Mirai at low CPU priority, so the PC stays smooth.
#   pwsh -File scripts/build.ps1            -> preview build (fast, target/preview/mirai.exe)
#   pwsh -File scripts/build.ps1 release    -> release build (target/release/mirai.exe)
# Every run is logged to target/build-logs/<kind>-<time>.log, and copied to target/build-logs/latest.log.
param([ValidateSet("preview", "release", "check")] [string]$Kind = "preview")

$arguments = switch ($Kind) {
    "preview" { @("build", "--profile", "preview", "-p", "mirai", "-p", "compress") }
    "release" { @("build", "--release", "-p", "mirai", "-p", "compress") }
    "check" { @("check", "-p", "workspace") }
}

$logFolder = Join-Path $PSScriptRoot "..\target\build-logs"
New-Item -ItemType Directory -Force $logFolder | Out-Null
$logFile = Join-Path $logFolder "$Kind-$(Get-Date -Format 'yyyy-MM-dd-HHmmss').log"
$latestLog = Join-Path $logFolder "latest.log"

(Get-Process -Id $PID).PriorityClass = "BelowNormal"
$startedAt = Get-Date
"cargo $($arguments -join ' ')  ($startedAt)" | Out-File $logFile -Encoding utf8

& cargo @arguments 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $logFile -Append
$exitCode = $LASTEXITCODE

$minutes = [math]::Round(((Get-Date) - $startedAt).TotalMinutes, 1)
"exit code $exitCode after $minutes min" | Tee-Object -FilePath $logFile -Append
Copy-Item $logFile $latestLog -Force
Write-Host "Log: $logFile"
exit $exitCode
