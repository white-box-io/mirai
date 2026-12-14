# Files and command line

## Mirai's data (`~/.mirai`)

| File | What it holds |
|---|---|
| `agents.json` | Worker accounts |
| `preferences.json` | Window and editor preferences |
| `connections.json` | Connectors and project links |
| `secrets.db` | Passwords and keys, encrypted |
| `mcp.json` | MCP servers for workers |
| `turns.jsonl` | Every worker turn (scorecard) |
| `server_seen.json` | Server file states, for safe uploads |
| `backups/` | Default backup folder |

Set `MIRAI_HOME` to use another folder (handy for tests).

## mirai-cli

| Command | What it does |
|---|---|
| `mirai-cli serve` | Agents and mirai-mcp without a window |
| `mirai-cli usage [days]` | Tokens and cost from the CLI logs |
| `mirai-cli install` / `uninstall` | Copy to `%LOCALAPPDATA%\Programs\Mirai` and a Start menu entry |
| `mirai-cli zed-connect` | Add mirai-mcp and the Kaggle agent to Zed |
| `mirai-cli secret-set <name>` | Save a secret from stdin |
