# How-to guides

Step-by-step recipes for the common setup jobs.

## Add a worker account

1. Settings → **Accounts** → **Add account**.
2. Type the account's **email**.
3. Click the **provider** tile. A login tab opens in Windows Terminal.
4. Sign in there. Mirai picks up the new account by itself; it shows in Accounts and the leader drawer.

Each account gets its own data folder, so logins never mix.

## Add a Codex account

Add account → Codex. The login runs `codex login` with a new `CODEX_HOME` (`~/.codex-acctN`). Sign in with the ChatGPT account in the browser that opens.

## Add an OpenCode account

Add account → OpenCode. The login runs `opencode auth login` with a new `XDG_DATA_HOME` (`~/.opencode-NN`). Pick the provider and paste its key, or sign in.

## Add a Kiro account

Add account → Kiro. The login runs `kiro-cli login` with its own `KIRO_HOME`, `KIRO_DATA_DIR` and database under `~/.kiro-acctNN`. Each Kiro account has 50 free credits a month.

## Add a Qoder account

Add account → Qoder. The login runs `qodercli login` with a new `QODER_CONFIG_DIR` (`~/.qoder-acctN`).

## Add an Antigravity account

Antigravity keeps one Google login per Windows user, so each account is its own Windows user (`agy02`, `agy03`, …).

1. Add account → Antigravity.
2. Approve the admin prompt once. Mirai creates the Windows user and saves its password in `~/.agy-users/<user>.pass`, readable only by your Windows login.
3. `agy` opens as that user. Sign in with the Google account.

Needs the Antigravity CLI installed at `%LOCALAPPDATA%\agy\bin\agy.exe`. The account then works as a worker and as a leader (through `mirai-pty`).

## Give Antigravity accounts SSH access

Antigravity leaders run as their own Windows user, so they have no SSH keys of yours.

1. Settings → **Accounts** → **SSH for Antigravity**.
2. Approve the admin prompt.

Mirai copies only the keys your connectors use, the matching `~/.ssh/config` blocks (plus one `Host <connector id>` block each) and `known_hosts` into every Antigravity user's `.ssh`, readable by that user only. Run it again after adding a connector.

## Add an MCP server

Mirai keeps one list of MCP servers in `~/.mirai/mcp.json`. Leaders and workers both get them from there
(inside Mirai, Claude ignores the project's `.mcp.json`).

1. Settings → **MCP servers** → **Open mcp.json**.
2. Add the server, same shape as Claude Code's `.mcp.json`:

```json
{
  "mcpServers": {
    "my-tool": {
      "command": "node",
      "args": ["F:/mcp-tools/my-tool/dist/index.js"],
      "env": { "API_URL": "http://localhost:8080" }
    },
    "web-tool": { "type": "http", "url": "http://127.0.0.1:9000/mcp" }
  }
}
```

3. Switch it **on** in Settings → MCP servers to give it to every project, or pick it per project (below).

Local (stdio) servers run once inside Mirai and are shared by every agent; they stop after 10 idle minutes.
A value written as `"secret:<name>"` in `env` or `headers` is read from Mirai's encrypted secrets.

## Pick MCP servers for one project

Project **⋯** menu → **MCP servers…**. Tick the servers this project's workers and leaders get.
**Use defaults** goes back to every switched-on server. New sessions pick the change up.
The same drawer (also Settings → Projects → **MCP**) sets which Mirai tools workers get, scoped to the project:
Office files and Database (read-only) are on by default; Read Mirai state and Start other workers are off.
Workers never get upload or Mirai settings.

## Add an SFTP server

1. Settings → **Connectors** → **New connector**.
2. Name, Protocol **SFTP**, Host, Port `22`, User (the site's own user, not root).
3. Login with **Password** or **Key** (path to the private key, e.g. `C:\Users\you\.ssh\id_rsa`).
4. **Save**, then **Test connection**.
5. Link a project: Settings → **Projects** → pick the project → **Office server** → Server → **Remote root** → **Save**.

## Add an SSH server

Same as SFTP, with Protocol **SSH**. Use a key where you can. SSH checks many files faster and keeps file owners right after upload.

## Add an FTP server

Settings → Connectors → New connector → Protocol **FTP**, Port `21`, User and **Password** (FTP has no key login). **Save**, **Test connection**, then link the project in Settings → Projects.

## Link a project from VS Code settings

If the project has `.vscode/sftp.json`: Settings → Projects → pick the project → Office server → **Import from .vscode**. Mirai reuses a matching connector or adds one, saves any password encrypted, and fills the remote root and the ignore list.

## Watch a download

Right-click a file or folder → **Download from Server**. The status bar shows `Downloading <name> · done / total`. Click it to open **Transfers** with each file's result.

## See and edit a project's memory

Project **⋯** → **Memory…** (or **Edit** under Worker rules in Settings → Projects) shows the memory in four groups,
with a token count each:

- **Rules** and **Lessons** go to every session.
- **Playbooks** (`_Memory/design.md`, `_Memory/testing.md`, max 2k tokens each) go only with tasks tagged
  `#brain:ui`, `#brain:code`, `#brain:test` or `#brain:both`.
- **Knowledge** (`handoff.md`, `decisions.md`, `notes.md`, `log.md`) is never sent; agents search it.

**Preview what a session gets** opens a full view of that exact text, per task kind (Code, UI, Test) and role
(Worker, Leader). Over 6k tokens, pinned files are left out and the thread says which. Mirai keeps memory current:

- Approving a worker thread adds a short entry to `_Memory/log.md` (files and what it did).
- Sending a fix back (Review → Fix) adds the reason to `_Memory/lessons.md`; the latest 20 go to every session.
- Agents use the `mirai_memory` tools (see [mirai-mcp](05-mirai-mcp.md)), scoped to the project.

## Set up git checkpoints

Project **⋯** → **Set up git checkpoints…** runs `git init` with a `.gitignore` for server projects. Mirai then
commits before and after each worker turn and on every pull or upload, so each thread has an exact before and
after, and uploads compare against the last server copy. Nothing is pushed.

## Add a project-only worker rule

Project ⋯ menu → **Worker rules** (or Settings → Projects → Worker rules). Write the rule; it is added to every new worker thread in that project.
