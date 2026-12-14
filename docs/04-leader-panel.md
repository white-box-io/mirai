# Leader panel

The right panel runs a real CLI in a terminal. That CLI is the leader: it plans, hands tasks to workers through mirai-mcp and reviews their work.

## Start a session

1. Open the panel with **Ctrl+J**.
2. Click **+** in the tab bar. A drawer opens on the right.
3. Pick the **project**, the **CLI** and the **account**.
4. Click **Start session**.

Ctrl+Shift+T starts a new tab with the last choices. Ctrl+Tab and Ctrl+Shift+Tab switch tabs; Ctrl+Shift+W closes one.

## The CLIs

All of them start in full-access (yolo) mode and get Mirai's six MCP servers scoped to the tab's project.

| CLI | Started as |
|---|---|
| Claude | `claude --dangerously-skip-permissions` |
| Codex | `codex --dangerously-bypass-approvals-and-sandbox` |
| OpenCode | `opencode` with all tools allowed |
| Kiro | `kiro-cli chat --trust-all-tools` |
| Antigravity | `agy --dangerously-skip-permissions` |
| Cline | `cline` (interactive coding agent) |

## Accounts

Non-Claude CLIs (Codex, OpenCode, Kiro, Antigravity, Cline) can run as any account from Settings → Accounts. "Main login" is your own login for that CLI.

Antigravity accounts are separate Windows users (own Google login). Mirai runs them through a small relay, `mirai-pty.exe`, so they still show in the tab. It is written to `C:\Users\Public\Mirai` on first use.

## MCP servers for leaders

Every leader Mirai starts (Claude, Codex, OpenCode, Kiro, Antigravity, Cline) gets one list: Mirai's six servers plus the servers in `~/.mirai/mcp.json` the project uses (Settings → MCP servers). Claude gets only that list. The others still read their own config files too.

## Reopens where you left it

Closing Mirai keeps the leader panel: Chat or Terminal, every terminal tab (CLI, account, project) and every chat tab. On the next start each comes back. Claude reopens the same conversation (its own session id); Codex, OpenCode, Kiro, Antigravity and Cline reopen their latest conversation for that account and folder. A saved tab starts its CLI only when you open it. A tab whose account was removed or disabled is dropped. Files: `~/.mirai/leader_sessions.json`, `~/.mirai/leader_chat_tabs.json`.

## One project per tab

Each tab's mirai-mcp link is scoped to its project, so the leader only sees and starts work there.

## Leader chat tools

When the leader is a chat model (Codex, OpenCode, Kiro, Qoder, Antigravity CLI, Kaggle), the chat view shows:

- **Model chip** — picks the model for this session
- **Effort dots** — sets the model's effort (low, medium, high)
- **Compact chip** — shows the model's context window size
- **Usage** — token usage and cost for Codex and OpenCode
- **MCP buttons** — quick access to the MCP servers the leader has
- **History** — shows the last 200 messages; click **Show earlier** to load older messages or **Latest** to jump to the newest
