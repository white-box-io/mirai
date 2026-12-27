# Runs a development Mirai that shows UI edits when you save, beside your normal Mirai.
#   pwsh -File scripts/hot.ps1
# Edits that need the compiler wait for "Build now" in the status window (or Enter here).
# It has its own data folder (~/.mirai-hot) and port (10390), so your threads and settings stay untouched.
# Do not start Antigravity agents in it: their settings file is shared, and would point at this Mirai's port.

$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot
$engine = Join-Path (Split-Path $project) 'gpui-hot-reload\Cargo.toml'
$dataFolder = Join-Path $HOME '.mirai-hot'
$preferences = Join-Path $dataFolder 'preferences.json'
$port = 10390
$profileFile = Join-Path $PSScriptRoot 'hot-profile.toml'

if (-not (Test-Path $engine)) {
    Write-Host "The live engine is missing: $engine" -ForegroundColor Red
    exit 1
}

Write-Host 'Mirai with live UI edits' -ForegroundColor Cyan
if (-not (Test-Path $preferences)) {
    New-Item -ItemType Directory -Force $dataFolder | Out-Null
    @{ mcp_port = $port; dev_mcp = $true } | ConvertTo-Json | Set-Content $preferences -Encoding utf8NoBOM
    Write-Host "Made a separate data folder: $dataFolder" -ForegroundColor Green
}

$env:MIRAI_HOME = $dataFolder
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
Write-Host 'Building. The first build takes minutes, later ones reuse it.' -ForegroundColor Cyan
$buttonScript = 'pwsh -NoProfile -File scripts/build-button.ps1'
$buttons = @('--button', "Preview build=$buttonScript preview", '--button', "Release build=$buttonScript release")
Push-Location $project
try {
    cargo run --quiet --manifest-path $engine -p cargo-gpui-hot -- @buttons --config $profileFile --profile hot -p mirai --bin mirai
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
