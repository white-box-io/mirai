param([Parameter(Mandatory = $true)][string]$Entries)
# Runs as the Antigravity account's Windows user: puts this session's MCP servers into that user's agy config.
# Entries with the same name are replaced; every other server the user added stays.
$ErrorActionPreference = "Stop"
$config = Join-Path $env:USERPROFILE ".gemini\config\mcp_config.json"
$current = if (Test-Path $config) { Get-Content $config -Raw | ConvertFrom-Json } else { $null }
# An empty file parses to nothing, and agy may write "mcpServers": null.
if ($null -eq $current) { $current = [pscustomobject]@{} }
if ($null -eq $current.mcpServers) { $current | Add-Member -NotePropertyName mcpServers -NotePropertyValue ([pscustomobject]@{}) -Force }
$session = Get-Content $Entries -Raw | ConvertFrom-Json
# Names from before the mirai- rename point at the same servers; agy would list every tool twice.
foreach ($oldName in @("hive", "hive_mysql", "hive_office", "hive_memory", "hive_admin", "hive_plans", "mirai-plans")) {
    $current.mcpServers.PSObject.Properties.Remove($oldName)
}
foreach ($server in $session.PSObject.Properties) {
    $current.mcpServers | Add-Member -NotePropertyName $server.Name -NotePropertyValue $server.Value -Force
}
New-Item -ItemType Directory -Force -Path (Split-Path $config) | Out-Null
$text = $current | ConvertTo-Json -Depth 20
# agy may hold the file for a moment while it reads it.
for ($attempt = 1; $attempt -le 5; $attempt++) {
    try { [System.IO.File]::WriteAllText($config, $text); break }
    catch { if ($attempt -eq 5) { throw }; Start-Sleep -Milliseconds 300 }
}
