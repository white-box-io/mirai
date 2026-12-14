# Welcome to Mirai

Mirai is a native desktop app that runs AI agents in one window. One leader (Claude Code, or another CLI you pick) plans and reviews. Free workers (Codex, OpenCode, Kiro, Qoder, Antigravity, Kaggle) write the code.

## The idea

- The leader makes the plan and splits it into small tasks.
- Each task goes to one worker through the `mirai` MCP tools.
- The leader reviews the diff, then approves it or sends a fix note.
- You stay in control: uploads to a server are a button only you press.

## The window

- **Left: threads.** Every worker session, grouped by project and workspace.
- **Middle: tabs.** The open thread and any files you opened.
- **Right: Leader panel.** Terminal tabs running the leader CLI, one project per tab.
- **File tree.** On the right by default; switch sides in Settings → Appearance.
- **Status bar.** Running agents, language server, notices.

## Title bar buttons

- **Settings** (gear), **Board**, **Usage**, **Agents**.
- **Docs** (book): opens this window.

## Where to start

1. Add a project folder in the sidebar.
2. Open the Leader panel (Ctrl+J) and start a session with "+".
3. Tell the leader what you want built. It hands the work to workers.
