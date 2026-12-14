# Settings

Open with **Ctrl+,** or the gear icon.

## Pages

- **Appearance:** dark theme, file tree side, Windows notifications, voice replies, start with Windows, word wrap, format on save, language servers.
- **Accounts:** worker accounts, grouped by provider, with a status mark (ready, working, at limit, off). Each row's "…" menu starts, stops, restarts, logs in again, makes it the default, or hides it. A hidden account stops and never takes work; it waits under **Hidden** at the bottom until you pick **Show account**.
- **Workspaces:** create, rename, order; which projects belong where.
- **Projects:** one project at a time: general, office server (connector, remote root, backup, ignore list), database, MCP servers, worker rules.
- **MCP servers:** servers shared with workers through the router (off by default), and where each leader CLI keeps its MCP config.
- **API keys:** model keys (NVIDIA, OpenRouter free models only as `or-free`, DigitalOcean, Cloudflare Workers AI with its account ID, or any OpenAI-style service). **Add key** opens a sheet: pick the service, type the account email, paste one or many keys. Each key becomes its own provider in OpenCode's global config (`nvidia`, `nvidia-2`…, shown as "NVIDIA", "NVIDIA 2"); emails live in `~/.mirai/api_key_accounts.json`. Mirai checks each key, keeps only coding models, and restarts OpenCode. Cloudflare rows show today's free neurons left (of 10,000), OpenRouter rows today's free requests left (50, or 1,000 after $10 bought), and when they reset (00:00 UTC); the token needs Account Analytics: Read for that. Test and remove per key.

Every dropdown menu in Mirai filters as you type; long ones show a search row on top.
- **Kaggle:** the Kaggle mini worker.
- **Connectors:** server logins (SSH, SFTP, FTP) and the database connections projects can use.
- **MySQL:** mirai_mysql connections, queries, compare and table pulls.

Global worker rules (`~/.mirai/rules.md`) are edited in a project's memory drawer (Rules group).

## MCP config files per CLI

| CLI | File |
|---|---|
| Claude (one project) | `<project>/.mcp.json` |
| Claude (all projects) | `~/.claude.json` → `mcpServers` |
| Antigravity | `~/.gemini/config/mcp_config.json` |
| Codex | `~/.codex/config.toml` → `[mcp_servers.<name>]` |
| OpenCode | `~/.config/opencode/opencode.json` → `mcp` |
| Kiro | `~/.kiro/settings/mcp.json` |

Mirai gives leader sessions Claude's list automatically, so adding a server for Claude is usually enough.
