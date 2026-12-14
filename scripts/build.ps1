# Builds Mirai at low CPU priority, so the PC stays smooth.
#   pwsh -File scripts/build.ps1            -> preview build (fast, target/preview/mirai.exe)
#   pwsh -File scripts/build.ps1 release    -> release build (target/release/mirai.exe)
param([ValidateSet("preview", "release", "check")] [string]$Kind = "preview")

$arguments = switch ($Kind) {
    "preview" { @("build", "--profile", "preview", "-p", "mirai", "-p", "compress") }
    "release" { @("build", "--release", "-p", "mirai", "-p", "compress") }
    "check" { @("check", "-p", "workspace") }
}

$process = Start-Process cargo -ArgumentList $arguments -NoNewWindow -PassThru
$process.PriorityClass = "BelowNormal"
$process.WaitForExit()
exit $process.ExitCode
