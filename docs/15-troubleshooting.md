# Troubleshooting

## A leader does not see an MCP server

- Check the server is in `~/.mirai/mcp.json` (Settings → MCP servers).
- Check the project's list: project **⋯** → MCP servers…
- Start a new session tab; servers are read when a session starts.

## Upload says "Mirai never saw this server copy"

The file was pulled outside Mirai (for example with remote-sync), so Mirai cannot tell if the server changed since.
Diff it first, or use right-click → **Force Upload to Server** (the server copy is still backed up).

## mirai tools missing in a leader

mirai-mcp runs inside Mirai. Keep the Mirai window (or `mirai-cli serve`) open. Check `http://127.0.0.1:10130/mcp` answers.

## Antigravity account tab closes at once

- The account's Windows user needs its password file in `~/.agy-users/<user>.pass`. Re-run the account login from Settings → Accounts.
- The project folder must be readable by that Windows user.

## Import from .vscode says nothing found

Pick the right project in Settings → Projects first. The project folder needs `.vscode/sftp.json` or `.vscode/remote-dir-diff.json`.

## Diff with Server says not found

The remote root is wrong. Fix it in Settings → Projects → Office server.

## Format on save does nothing

Prettier is not installed for that project. Run `npm i -D prettier` in the project, or `npm i -g prettier`.

## Leader terminal cursor in the wrong place

When it happens, click the leader tab and press **Ctrl+Shift+F12**. Mirai writes the screen, cursor and sizes to `~/.mirai/terminal-debug.txt` for a bug report.

## A worker is stuck

Open the thread. Stop it, then send a smaller step. Or move it to another account.
