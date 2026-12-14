# Mirai

Run all your AI coding agents in one native window. **Save memory. Work more.**

Mirai is a pure Rust desktop app (GPUI, the UI engine behind Zed) that keeps many coding agents warm
(OpenCode, Codex, Kiro, Qoder, Antigravity, a built-in Kaggle worker) and lets **Claude Code lead them**:
Claude plans, hands tasks to free workers, reviews their diffs and sends fixes. Built for Zed users,
usable by anyone. Fully open source.

- **Native and light:** ~64 MB for the window, opens in about a second. Idle agents are trimmed and frozen.
- **Workspaces → projects → threads**, like Zed, with Zed's One Dark / One Light look.
- **Claude panel:** Claude Code through the official ACP adapter (`@agentclientprotocol/claude-agent-acp`,
  pinned), with your normal Claude login.
- **mirai-mcp** on `http://127.0.0.1:10130/mcp`: ~40 tools that control all of Mirai (agents, tasks, threads,
  projects, workspaces, settings, office tools). Claude's panel, Claude Code outside Mirai and Zed's agent can use it.
- **Shared MCP router** for workers: one copy of each stdio MCP server, off by default.
- **Office tools:** per-project server connection over SSH, SFTP or FTP: backup, check, pull, diff, folder
  download and full compare, an ignore list, a Transfers view, and an Upload button that only a person can press.
  Databases through the mirai_mysql tools.
- **Zed bridge:** one button adds mirai-mcp and the Kaggle worker to Zed's settings; "Open in Zed" everywhere.
- **Board and review queue:** every task as a card; finished work with file changes waits for Approve or Fix….
- **Quota-aware routing:** new work goes to the account with the most quota left; a limited thread moves itself.
- **Agents, scorecard and usage:** quotas per account, success rate per worker, and a daily token and cost page.
- **Composer:** `@` file picker, prompt templates, voice input through Koe, pinned files per project.
- **Task chains and live diff:** steps that run one after another; diffs while a worker writes.
- **Office lock:** workers start only on files that match the server.
- **Voice:** optional spoken "worker finished".
- **Docs:** the book icon in the title bar opens Mirai's docs in their own window (source: `docs/`).
- **Upload safety net:** an upload skips any file whose server copy changed since Mirai last saw it.

## Run

```bash
cargo run --release            # the window
cargo run --release -- serve   # no window: agents + mirai-mcp only
```

First run copies your setup from T3 (`~/.t3`) and pointx4 (`~/.pointx4`) into `~/.mirai`, once. Nothing there is
ever changed. Files Mirai keeps in `~/.mirai`: `agents.json`, `projects.json`, `threads.json`, `preferences.json`,
`mcp.json`, `rules.md`, `connectors.json`, `project_links.json`, `server_seen.json`, `turns.jsonl`,
`usage.db`, `brain/`, `templates/`, `backups/`, `claude-acp/`.
Passwords go to `~/.mirai/secrets.db`, encrypted with Windows DPAPI (only your Windows login can read them).

## Keys

| Key | Does |
|---|---|
| Ctrl+N | New thread |
| Ctrl+Shift+P | Command palette |
| Ctrl+P | Search threads |
| Ctrl+L | Message box |
| Ctrl+J | Claude panel |
| Ctrl+, | Settings |
| Ctrl+Shift+B | Board |
| Ctrl+Shift+A | Agents |
| Ctrl+Shift+U | Usage |
| Enter / Shift+Enter | Send (or pick the top `@` file) / new line |

## Crates

| Crate | What |
|---|---|
| `mirai` | the app binary |
| `workspace` | the window: title bar, sidebar, thread view, composer, settings, status bar |
| `claude_panel` | Claude Code leader panel |
| `ui` | shared chat pieces |
| `theme` | One Dark / One Light |
| `hub` | the brain: threads, sessions, turns, projects, workspaces |
| `mirai_mcp` | mirai-mcp server + MCP router endpoint |
| `agent` | agent processes (ACP, Codex), pool, threads, Kaggle mini worker, import |
| `office` | connections, backup, SSH check/pull/diff/upload, read-only MySQL, encrypted secrets.db |
| `zed_bridge` | Zed settings entries, open in Zed |
| `paths` | every `~/.mirai` path |

Windows only for now.

## License

Mirai is free software: you can redistribute it and/or modify it under the terms of the
GNU General Public License as published by the Free Software Foundation, either version 3
of the License, or (at your option) any later version. See [LICENSE](LICENSE).

Third-party code, assets and fonts keep their own licenses; see [NOTICE](NOTICE).
