param([Parameter(Mandatory = $true)][string]$UserName)
# New Antigravity account for Mirai: a Windows user of its own (agy keeps one login per Windows user),
# its password saved for this Windows login only (DPAPI), then `agy` opens signed in as that user.
$ErrorActionPreference = "Stop"
$passwordFolder = Join-Path $env:USERPROFILE ".agy-users"
$passwordFile = Join-Path $passwordFolder "$UserName.pass"
$agy = Join-Path $env:LOCALAPPDATA "agy\bin\agy.exe"

if (-not (Test-Path $agy)) { Write-Host "agy is not installed at $agy. Install Antigravity CLI first."; exit 1 }

if (-not (Get-LocalUser -Name $UserName -ErrorAction SilentlyContinue)) {
    $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    if (-not $isAdmin) {
        Write-Host "Creating Windows user $UserName needs admin rights. Approve the prompt that opens."
        $arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -UserName $UserName"
        Start-Process powershell.exe -Verb RunAs -ArgumentList $arguments -Wait
        exit 0
    }
    $characters = [char[]]"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!#%+=?"
    $plainPassword = -join (1..24 | ForEach-Object { $characters | Get-Random })
    $securePassword = ConvertTo-SecureString $plainPassword -AsPlainText -Force
    New-LocalUser -Name $UserName -Password $securePassword -PasswordNeverExpires -AccountNeverExpires -Description "Mirai Antigravity account" | Out-Null
    New-Item -ItemType Directory -Force $passwordFolder | Out-Null
    $securePassword | ConvertFrom-SecureString | Set-Content $passwordFile
    Write-Host "Windows user $UserName created."
}

if (-not (Test-Path $passwordFile)) { Write-Host "No saved password at $passwordFile. Remove the user $UserName and try again."; exit 1 }
$agyFolder = Split-Path (Split-Path $agy)
icacls $agyFolder /grant "${UserName}:(RX)" | Out-Null
icacls (Split-Path $agy) /grant "${UserName}:(OI)(CI)(RX)" | Out-Null
$credential = New-Object System.Management.Automation.PSCredential($UserName, (Get-Content $passwordFile | ConvertTo-SecureString))
Write-Host "Opening agy as $UserName. Sign in there; Mirai uses the account on its first task."
Start-Process $agy -Credential $credential -LoadUserProfile -WorkingDirectory "C:\Users\Public"
