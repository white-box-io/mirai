# mirai-mcp tools

Mirai serves its tools as six MCP servers on one port, so an agent loads only the lists it needs.
Leaders get all six; workers get only the ones holding tools their project allows.

| Server | URL | Tools |
| --- | --- | --- |
| `mirai` | `http://127.0.0.1:10130/mcp` | agents, tasks, chains, threads, review, scorecard, `templates_list`, `projects_list`, `project_select`, `workspace` |
| `mirai_mysql` | `.../mcp/mysql` | `mysql_connections`, `mysql_query`, `mysql_schema`, `mysql_compare`, `mysql_pull_tables` |
| `mirai_office` | `.../mcp/office` | `office_*`, `connectors_list`, `connector_test` |
| `mirai_memory` | `.../mcp/memory` | `memory_read`, `memory_search`, `memory_add`, `lesson_add`, `rules_set`, `playbook_update`, `handoff_write`, `decision_add` |
| `mirai-browser` | `.../mcp/browser` | `browser_*`, `window_record_*`. Input is real (DevTools protocol): `browser_click` (selector or x, y), `browser_drag` (from, to, steps), `browser_press` (`f`, `shift+A`, `ctrl+d`), `browser_type`, `browser_paste_image` (Windows clipboard + ctrl+v). `browser_cdp` (raw protocol call) is for threads you started only. Old JS events are the fallback. |
| `mirai_admin` | `.../mcp/admin` | settings, usage, quotas, Kaggle, MCP router, project setup (leaders only) |

A tool called on the wrong server answers with the server it lives on.

## Project memory

| Group | Files | Sent |
|---|---|---|
| Rules | `~/.mirai/rules.md`, project rules | every session |
| Lessons | `~/.mirai/lessons.md`, `_Memory/lessons.md` (latest 20) | every session |
| Playbooks | `_Memory/design.md`, `_Memory/testing.md` (max 2k tokens each) | tasks tagged `#brain:ui` (design), `#brain:code` / `#brain:test` (testing), `#brain:both` |
| Knowledge | `_Memory/handoff.md`, `decisions.md`, `notes.md`, `log.md` | never; agents search it. Leader chats get `handoff.md` in their first message |

Workers may read, search, add notes and add lessons. Rules, playbooks, handoff and decisions are leader tools.

## The usual loop

1. `agent_pick` or `agents_list`: choose a free worker.
2. `task_start` (one) or `task_batch` (several): give the work. Set `owns` to the files the worker may change.
3. `thread_wait`: wait for the turn to end.
4. `review_list`, `thread_diff`: read what changed (this marks the thread reviewed).
5. `review_fix`: send a fix note if something is wrong.

## Upload safety net

Agents prepare uploads with `office_prepare_upload`, then you approve each upload in a dialog in the window.
