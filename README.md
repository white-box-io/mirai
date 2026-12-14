<!-- Mirai README -->

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/png/mirai-lockup-light.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo/png/mirai-lockup.png">
    <img src="assets/logo/png/mirai-lockup.png" alt="Mirai" width="260">
  </picture>
</p>

<h3 align="center">A native IDE for running AI coding agents side by side.</h3>

<p align="center">
  <a href="#highlights">Highlights</a> ·
  <a href="#build">Build</a> ·
  <a href="#agents-and-accounts">Agents</a> ·
  <a href="docs/">Docs</a> ·
  <a href="LICENSE">License</a>
</p>

Mirai is a fast native desktop IDE built with Rust and GPUI, with AI agent orchestration built in. Open a project, write code, and run Codex, Claude, OpenCode, Kiro, Qoder, Antigravity, Cline and Mirai's own agent in parallel threads, on as many accounts as you have.

## Highlights

- **A real editor.** Syntax colors, language servers for go to definition, find references, rename, quick fix and problems, Zed extensions for more languages, format on save with Prettier, split editors and a command palette.
- **Agents in parallel.** Every thread is its own agent on its own account and model. Run as many as you like and queue messages while they work.
- **Race a task.** Send the same task to 2–3 accounts, each in its own git worktree, and keep the best result.
- **Many accounts per provider.** Add as many Codex, OpenCode, Kiro, Qoder, Antigravity or Freebuff accounts as you have. Each gets its own data folder and login, so they never share a session.
- **Quota-aware.** Accounts show quota, limits and a 30-day scorecard. Smart routing moves a thread to a free account before a turn would hit a limit.
- **Restore points.** Each agent turn takes a snapshot first, so "Restore to here" puts your files back.
- **Git built in.** A GitHub Desktop style panel for staging files or single hunks, history, merge conflicts, AI commit messages and pull requests.
- **Terminal and browser.** Run any agent CLI in Terminal tabs (Ctrl+J). Agents can drive a built-in browser pane to click, read and screenshot pages.
- **mirai-mcp.** 70+ tools over `http://127.0.0.1:10130/mcp` for threads, agents, projects and the browser, so any MCP agent inside or outside Mirai can start and review work in other threads.
- **Office tools.** Server backup, diff and upload over SSH/SFTP/FTP, plus a MySQL client. Uploads happen only when you click.
- **Native and light.** Opens in about a second. Idle agents are trimmed and frozen.

## Build

Windows only for now. Requires [Rust](https://rustup.rs) 1.85+ and the MSVC toolchain.

```powershell
git clone https://github.com/white-box-io/mirai.git
cd mirai
cargo build --release
```

Run `target\release\mirai.exe`.

> `.cargo/config.toml` wraps the compiler with `sccache`. Install it once with `cargo install sccache`, or
> skip it for one shell with `$env:RUSTC_WRAPPER=""`.

## Get started

1. Open a project folder (**File → Open folder…**).
2. Add your accounts under **Accounts** (**Ctrl+Shift+A**). Adding one opens that provider's login in a terminal tab.
3. Start a thread (**Ctrl+N**), pick the account, model and effort, and send your task.
4. Start more threads for other tasks, or use **Race on 2–3 agents** in the message box to compare accounts on one task.

## Agents and accounts

| Agent | Accounts | Good for |
|---|---|---|
| Codex | many, each with its own `CODEX_HOME` | Careful code changes |
| OpenCode | many, each with its own `XDG_DATA_HOME` | Free DeepSeek models, bulk edits |
| Kiro | many, each with its own `KIRO_HOME` | Qwen3 Coder; 50 free credits a month |
| Qoder | many, each with its own `QODER_CONFIG_DIR` | Free plan, small tasks |
| Antigravity | many, each as its own Windows user | Gemini, plus Claude Sonnet and Opus |
| Freebuff | many, each with its own `FREEBUFF_HOME` | Free DeepSeek Flash |
| Claude | your Claude Code login | Chat threads (with `claude-agent-acp`) and Terminal tabs |
| Cline | profiles in `agents.json` | Different thinking and auto-approve settings |
| Mirai Agent | one per API key (NVIDIA, Cloudflare, OpenRouter, DigitalOcean or a local model) | Mirai's own lightweight agent |
| Kaggle | — | Your own notebook model |

Accounts live in `~/.mirai/agents.json`. Any agent that speaks MCP can drive Mirai through **mirai-mcp**, even from outside the app.

## Documentation

The full guide opens from **Help → Mirai docs** in the title bar, or read [`docs/`](docs/) directly.

## License

Mirai is free software under the [GNU General Public License v3.0](LICENSE) (or later).
Third-party code, assets and fonts keep their own licenses; see [NOTICE](NOTICE).
