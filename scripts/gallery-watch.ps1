# Watches crates/ui and vendor/gpui-component; on save it rebuilds and relaunches the gallery.
#   pwsh -File scripts/gallery-watch.ps1              -> preview profile (fast)
#   pwsh -File scripts/gallery-watch.ps1 -Debug       -> normal debug profile

param([switch]$Debug)

$root = Split-Path -Parent $PSScriptRoot
$watchPaths = @((Join-Path $root 'crates/ui'), (Join-Path $root 'vendor/gpui-component')) | Where-Object { Test-Path $_ }
$profileArgs = if ($Debug) { @() } else { @('--profile', 'preview') }
$exePath = if ($Debug) { 'target/debug/examples/gallery.exe' } else { 'target/preview/examples/gallery.exe' }

$script:galleryProcess = $null

function Stop-Gallery {
    Get-Process -Name gallery -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    if ($script:galleryProcess -and -not $script:galleryProcess.HasExited) {
        Stop-Process -Id $script:galleryProcess.Id -Force -ErrorAction SilentlyContinue
    }
    $script:galleryProcess = $null
}

function Rebuild-And-Launch {
    Stop-Gallery
    Write-Host 'Building gallery...' -ForegroundColor Cyan
    & cargo build -p ui --example gallery @profileArgs
    if ($LASTEXITCODE -ne 0) {
        Write-Host 'Build failed; waiting for the next save.' -ForegroundColor Red
        return
    }
    $exe = Join-Path $root $exePath
    if (-not (Test-Path $exe)) {
        Write-Host "Gallery exe not found: $exe" -ForegroundColor Red
        return
    }
    Write-Host 'Launching gallery.' -ForegroundColor Green
    $script:galleryProcess = Start-Process $exe -WorkingDirectory $root -PassThru
}

Write-Host 'Gallery watcher' -ForegroundColor White
Write-Host "Watching: $($watchPaths -join ', ')" -ForegroundColor DarkGray

if (Get-Command cargo-watch -ErrorAction SilentlyContinue) {
    Write-Host 'Using cargo watch.' -ForegroundColor DarkGray
    $watchArgs = @()
    foreach ($path in $watchPaths) { $watchArgs += @('-w', $path) }
    $watchArgs += @('-x', "run -p ui --example gallery $($profileArgs -join ' ')")
    & cargo watch @watchArgs
    exit $LASTEXITCODE
}

$watchers = @()
foreach ($path in $watchPaths) {
    $watcher = New-Object System.IO.FileSystemWatcher $path
    $watcher.IncludeSubdirectories = $true
    $watcher.Filter = '*.rs'
    $watcher.NotifyFilter = [System.IO.NotifyFilters]'LastWrite, FileName, DirectoryName'
    $watcher.EnableRaisingEvents = $true
    $watchers += $watcher
}

Rebuild-And-Launch
try {
    while ($true) {
        $changed = $false
        foreach ($watcher in $watchers) {
            $result = $watcher.WaitForChanged([System.IO.WatcherChangeTypes]::All, 500)
            if (-not $result.TimedOut) { $changed = $true }
        }
        if ($changed) {
            Start-Sleep -Milliseconds 500
            Rebuild-And-Launch
        }
    }
}
finally {
    Stop-Gallery
}
