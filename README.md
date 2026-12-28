<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/png/mirai-lockup-light.png">
  <img alt="Mirai" src="assets/logo/png/mirai-lockup.png" width="240">
</picture>

### A native IDE for running AI coding agents side by side.

**Mirai by WhiteBox** · Copyright © 2026 WhiteBox · [GPL-3.0](LICENSE)

[Download](https://github.com/white-box-io/mirai/releases/latest) · [Highlights](#highlights) · [Build](#build) · [Agents](#agents-and-accounts) · [Docs](docs/) · [License](LICENSE)

<br>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/hero-light.png">
  <img alt="Mirai 2.0" src="docs/images/hero-dark.png" width="100%">
</picture>

</div>

Mirai is a fast native desktop IDE built with Rust and GPUI, with AI agent orchestration built in. Open a project, write code, and run Codex, Claude, OpenCode, Kiro, Qoder, Antigravity, Cline and Mirai's own agent in parallel threads, on as many accounts as you have.

## Agents next to your code

Ask in the agent panel and watch the work happen. Every step sits on one line: what it read, what it ran, what it edited. Open an edit to see its diff, or a command to see its output.

![An agent working in Mirai](docs/images/agent-working.gif)

## Any agent, any model, any account

Pick the agent, account, model and thinking level right in the message box. Mirai shows which accounts are ready, so you never wait on a limit.

![The model picker](docs/images/model-picker.gif)

## Git built in

Stage files or single lines, write the commit, push and pull. The commit graph shows every branch, remote and tag, and you can search history by message, author or SHA.

![The Git panel](docs/images/git.png)

## VS Code extensions

Install VS Code extensions and run them inside Mirai: language support, linters, formatters, and agent extensions like Claude Code, Cline and Kilo Code in their own panels.

![VS Code extensions and Claude Code in Mirai](docs/images/extensions.png)

## A terminal that knows your project

Terminal tabs open in your project folder. Run any agent CLI there, and Claude Code finds Mirai as its editor.

![The terminal](docs/images/terminal.png)

## Make it yours

Dark and light themes, fonts, corners, keyboard shortcuts, accounts, models and servers, all in one Settings window.

![Settings](docs/images/settings.png)

## Highlights

- **A real editor.** Syntax colors, language servers for go to definition, find references, rename, quick fix and problems, Zed extensions for more languages, format on save with Prettier, split editors and a command palette.
- **Agents in parallel.** Every thread is its own agent on its own account and model. Run as many as you like and queue messages while they work.
- **One chat everywhere.** The agent panel and multi work mode share the same chat: steps on a rail, inline diffs, terminal blocks and a Changes card with Undo, Review and Keep.
- **Many accounts per provider.** Add as many Codex, OpenCode, Kiro, Qoder, Antigravity or Freebuff accounts as you have. Each gets its own data folder and login, so they never share a session.
- **Quota-aware.** Accounts show quota, limits and a 30-day scorecard. Smart routing moves a thread to a free account before a turn would hit a limit.
- **Restore points.** Each agent turn takes a snapshot first, so "Restore to here" puts your files back.
- **Git built in.** A GitHub Desktop style panel for staging files or single hunks, history, merge conflicts, AI commit messages and pull requests.
- **Terminal and browser.** Run any agent CLI in Terminal tabs (Ctrl+J). Links from chat open in Mirai's own browser tab, and agents can drive it to click, read and screenshot pages.
- **mirai-mcp.** 70+ tools over `http://127.0.0.1:10130/mcp` for threads, agents, projects and the browser, so any MCP agent inside or outside Mirai can start and review work in other threads.
- **Office tools.** Server backup, diff and upload over SSH/SFTP/FTP, plus a MySQL client. Uploads happen only when you click.
- **Native and light.** Opens in about a second. Idle agents are trimmed and frozen.

## Install

Download **Mirai-win-Setup.exe** from the [latest release](https://github.com/white-box-io/mirai/releases/latest). Mirai updates itself after that.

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
4. Start more threads for other tasks, or open multi work mode (**Ctrl+Alt+M**).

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

## Sponsor

<div align="center">

[![Sponsor white-box-io](https://img.shields.io/badge/Sponsor-white--box--io-ea4aaa?style=for-the-badge)](https://github.com/sponsors/white-box-io)

</div>

## License

Mirai is free software under the [GNU General Public License v3.0](LICENSE) (or later).
Third-party code, assets and fonts keep their own licenses; see [NOTICE](NOTICE).
