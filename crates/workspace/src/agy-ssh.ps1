param(
    [Parameter(Mandatory = $true)][string]$Source,
    [Parameter(Mandatory = $true)][string]$Users,
    [Parameter(Mandatory = $true)][string]$Log
)
# Runs elevated (one admin prompt). Copies Mirai's staged .ssh files into each Antigravity account user's profile
# and makes them readable by that user only, as OpenSSH requires for private keys.
$ErrorActionPreference = "Stop"
$lines = @()
foreach ($user in $Users.Split(",")) {
    try {
        $sshFolder = "C:\Users\$user\.ssh"
        New-Item -ItemType Directory -Force $sshFolder | Out-Null
        Copy-Item -Path (Join-Path $Source "*") -Destination $sshFolder -Recurse -Force
        icacls $sshFolder /inheritance:r /grant:r "${user}:(OI)(CI)F" "SYSTEM:(OI)(CI)F" "Administrators:(OI)(CI)F" /T /Q | Out-Null
        icacls $sshFolder /setowner $user /T /Q | Out-Null
        $lines += "$user ok"
    } catch {
        $lines += "$user failed: $($_.Exception.Message)"
    }
}
Set-Content -Path $Log -Value ($lines -join "`n")
