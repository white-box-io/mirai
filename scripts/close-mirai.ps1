# Closes Mirai (preview or release build) so a new build can replace the exe.
# Asks the window to close first, waits a few seconds, then stops anything still running.

$names = @('mirai', 'mirai_v*')
$waitSeconds = 5

$running = Get-Process -Name $names -ErrorAction SilentlyContinue
if (-not $running) {
    Write-Output 'Mirai is not running.'
    exit 0
}

foreach ($process in $running) {
    $process.CloseMainWindow() | Out-Null
}

$deadline = (Get-Date).AddSeconds($waitSeconds)
while ((Get-Process -Name $names -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 300
}

$stillRunning = Get-Process -Name $names -ErrorAction SilentlyContinue
if ($stillRunning) {
    $stillRunning | Stop-Process -Force
    Write-Output 'Mirai did not close in time, so it was stopped.'
} else {
    Write-Output 'Mirai closed.'
}

Get-Process -Name 'bun' -ErrorAction SilentlyContinue | Stop-Process -Force
