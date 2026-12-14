<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/png/mirai-lockup.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo/png/mirai-lockup-light.png">
    <img src="assets/logo/png/mirai-lockup.png" alt="Mirai" width="260">
  </picture>
</p>

<h3 align="center">Every AI coding agent. One native window.</h3>

<p align="center">
  <a href="#build">Build</a> ·
  <a href="#start-with-any-agent">Agents</a> ·
  <a href="docs/">Docs</a> ·
  <a href="LICENSE">License</a>
</p>

Mirai is a fast, native desktop app (Rust + GPUI, the engine behind Zed) for running many AI coding agents
side by side. One leader — Claude Code or any CLI — plans the work; free workers write it; every change waits
for your review. Office servers, databases and MCP tools live in the same window.

## Highlights

- **Leader and workers.** Claude Code leads; Codex, OpenCode, Kiro, Qoder, Antigravity and a built-in
  Kaggle worker take the tasks.
- **Quota-aware routing.** New work goes to the account with the most free quota; a limited thread moves itself.
- **Board and review queue.** Every task is a card; finished diffs wait for Approve or Fix.
- **mirai-mcp.** ~40 tools over `http://127.0.0.1:10130/mcp` for agents, threads, projects and more.
- **Office tools.** Server backup, diff and upload over SSH/SFTP/FTP, plus read-only MySQL — uploads only by
  your click.
- **Zed bridge.** One button adds mirai-mcp to Zed; "Open in Zed" everywhere.
- **Native and light.** Opens in about a second; idle agents freeze and trim.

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

## Start with any agent

1. Add a project folder in the sidebar (**Ctrl+N** for a new thread).
2. Open the leader panel (**Ctrl+J**) and start a session with **+** — Claude Code, or any CLI agent, plans here.
3. Add worker accounts under **Agents** (**Ctrl+Shift+A**). Each provider gets its own data folder, so accounts
   never share a login.

| Provider | Set up | Good for |
|---|---|---|
| Codex | `CODEX_HOME` | Careful code changes |
| OpenCode | `XDG_DATA_HOME` | Free DeepSeek models, bulk edits |
| Kiro | `KIRO_HOME` | Qwen3 Coder; 50 free credits a month |
| Qoder | `QODER_CONFIG_DIR` | Free plan, small tasks |
| Antigravity | its own Windows user | Gemini Flash, Claude Sonnet and Opus |
| Kaggle | — | Your own notebook model |

Any agent that speaks MCP can drive Mirai through **mirai-mcp**, even from outside the app.

## Documentation

The full guide opens from the book icon in the title bar, or read [`docs/`](docs/) directly.

## License

Mirai is free software under the [GNU General Public License v3.0](LICENSE) (or later).
Third-party code, assets and fonts keep their own licenses; see [NOTICE](NOTICE).
