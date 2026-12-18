# Builds the release, packages the Velopack installer and update packages into dist/velopack,
# then prints the manual GitHub upload command (it does not upload).
#   pwsh -File scripts/release.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$cargoToml = Join-Path $root "crates/mirai/Cargo.toml"
$versionMatch = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionMatch) { throw "Could not read Mirai version from $cargoToml" }
$version = $versionMatch.Matches[0].Groups[1].Value

& pwsh -NoProfile -File (Join-Path $PSScriptRoot "build.ps1") release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$releaseDir = Join-Path $root "target/release"
$outputDir = Join-Path $root "dist/velopack"
$icon = Join-Path $root "assets/logo/mirai.ico"
New-Item -ItemType Directory -Force $outputDir | Out-Null

# Pack only the app files. target/release also holds build intermediates (many GB) that must not
# go into the installer.
$stageDir = Join-Path $root "target/velopack-stage"
if (Test-Path $stageDir) { Remove-Item -Recurse -Force -LiteralPath $stageDir }
New-Item -ItemType Directory -Force $stageDir | Out-Null
foreach ($exe in "mirai.exe", "mirai-cli.exe") {
    $file = Join-Path $releaseDir $exe
    if (Test-Path $file) { Copy-Item $file $stageDir }
}
if (-not (Test-Path (Join-Path $stageDir "mirai.exe"))) { throw "target/release/mirai.exe is missing" }

& vpk pack --packId Mirai --packVersion $version --packDir $stageDir --mainExe mirai.exe --icon $icon --outputDir $outputDir
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host ""
Write-Host "Mirai $version packaged in $outputDir"
Write-Host "Upload manually (not run by this script):"
Write-Host "vpk upload github --repoUrl https://github.com/white-box-io/mirai --token `$env:GITHUB_TOKEN --releaseName `"Mirai $version`" --tag v$version --publish --outputDir `"$outputDir`""
