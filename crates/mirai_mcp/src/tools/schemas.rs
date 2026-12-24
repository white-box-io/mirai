use super::*;

pub(super) fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

pub(super) fn flag(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

pub(super) fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "required": required, "properties": properties } })
}

pub(super) fn task_properties() -> Value {
    json!({
        "agent_id": text("Agent id from agents_list (e.g. kiro-03), or 'auto', or a provider name to pick its best free account"),
        "prompt": text("Full task text"),
        "cwd": text("Absolute project folder the agent works in"),
        "model": text("Optional model id; default is the provider's cheap fast model"),
        "owns": { "type": "array", "items": { "type": "string" }, "description": "Files or folders this worker may change (relative to cwd). Others touched are flagged." },
        "template": text("Optional template name from templates_list; its rules are added to the prompt")
    })
}

pub fn tool_list() -> Value {
    let mut tools = mirai_tools();
    if let Value::Array(list) = &mut tools {
        list.push(super::roadmap::schema());
        list.extend(super::team::schemas());
        list.extend(crate::office_tools::tool_list());
        list.extend(crate::browser::tool_list());
        list.extend(crate::context_tools::tool_list());
        if agent::context_prefs::brain_enabled() {
            list.extend(project_brain::tools::schemas());
        }
    }
    tools
}

pub(super) fn mirai_tools() -> Value {
    let thread_id = || json!({ "thread_id": text("Thread id") });
    let none = || json!({});
    json!([
        // agents
        tool("agents_list", "Usable workers (id, provider, state, model, turns today) and limited ones (id, reset time). Short by default; detailed=true for every field. agent_pick chooses one for you.", &[], json!({ "detailed": { "type": "boolean" } })),
        tool(
            "agent_activate",
            "Start an agent account now (agents are stopped until needed) and wait until it is ready. Call it just before assigning work to skip the start delay; task_start also starts it by itself.",
            &["agent_id"],
            json!({ "agent_id": text("Agent id") }),
        ),
        tool("agent_stop", "Stop an agent account's process to free memory. It starts again on its next task.", &["agent_id"], json!({ "agent_id": text("Agent id") })),
        tool("agent_pick", "Best free account now (not limited, not busy, fewest turns today). Optional provider filter. Without a filter it never picks Antigravity; ask for agy by name when the user wants it.", &[], json!({ "provider": text("codex, kiro, opencode, qoder, agy, kaggle; empty = any") })),
        tool("agent_restart", "Restart one agent account's process.", &["agent_id"], json!({ "agent_id": text("Agent id") })),
        tool("usage", "Per account: state, limit and reset time, quota (Codex: used %, window, reset), turns started today, RAM.", &[], none()),
        tool("quota_refresh", "Ask every Codex account for its current quota now (others have no quota API). Read usage a few seconds later.", &[], none()),
        // tasks and threads
        tool("task_start", "Open a new thread on an agent and send the task. Returns threadId. After the turn, touched .js/.php/.json files are syntax-checked (see thread_read checks).", &["agent_id", "prompt"], task_properties()),
        tool("task_batch", "Start several tasks at once (each like task_start). With wait=true, waits for all and returns each summary.", &["tasks"], json!({
            "tasks": { "type": "array", "items": { "type": "object", "required": ["agent_id", "prompt"], "properties": task_properties() } },
            "wait": flag("Wait for all to finish (default false)"),
            "timeout_seconds": { "type": "number", "description": "Max wait, default 300" } })),
        tool(
            "task_chain",
            "Run steps one after another in one project, each on its own thread. The next step starts when the one before finishes well and gets its last reply. A failed step stops the chain.",
            &["steps"],
            json!({
                "cwd": text("Project folder (default: the selected one)"),
                "steps": { "type": "array", "items": { "type": "object", "required": ["prompt"], "properties": {
                    "agent_id": text("Account id, provider or auto (default auto)"),
                    "prompt": text("Task text"),
                    "template": text("Optional template name") } } }
            }),
        ),
        tool("chain_list", "Task chains still going: current thread and the steps waiting.", &[], none()),
        tool("chain_cancel", "Drop the steps of a chain that have not started (the running step goes on).", &["chain_id"], json!({ "chain_id": text("Chain id") })),
        tool("chain_resume", "Start the next waiting step of a chain that was paused when Mirai restarted (chain_list shows paused: true).", &["chain_id"], json!({ "chain_id": text("Chain id") })),
        tool("thread_new", "Open an empty thread (no message yet). agent_id empty = the default agent.", &[], json!({ "agent_id": text("Agent id, provider or 'auto'"), "cwd": text("Project folder") })),
        tool("threads_list", "Newest threads first with state. Default limit 15; reply has total and hasMore.", &[], json!({ "limit": { "type": "number" } })),
        tool("thread_send", "Send a follow-up message to a thread. While it runs, the message is queued (queued: true) and sent, joined with any other queued ones, when the turn ends.", &["thread_id", "prompt"], json!({ "thread_id": text("Thread id"), "prompt": text("Message") })),
        tool("thread_wait", "Wait until the thread's turn ends (max timeout_seconds, default 300), then return its state and last reply.", &["thread_id"], json!({ "thread_id": text("Thread id"), "timeout_seconds": { "type": "number" } })),
        tool("thread_read", "State, last reply, files touched, checks and error of a thread. Returns model (id) and modelName (display name, null while session loads).", &["thread_id"], thread_id()),
        tool("thread_stop", "Stop the running turn of a thread.", &["thread_id"], thread_id()),
        tool("thread_diff", "Line diffs of every file the thread edited, plus files touched without a diff (written by shell).", &["thread_id"], thread_id()),
        tool("thread_rename", "Rename a thread.", &["thread_id", "title"], json!({ "thread_id": text("Thread id"), "title": text("New title") })),
        tool("thread_move", "Move a thread to another account or provider; the chat carries over.", &["thread_id", "agent_id"], json!({ "thread_id": text("Thread id"), "agent_id": text("Agent id, provider or 'auto'") })),
        tool("thread_set_model", "Switch the thread's model (ids from thread_read / agents_list).", &["thread_id", "model"], json!({ "thread_id": text("Thread id"), "model": text("Model id") })),
        tool("thread_set_effort", "Switch the thread's thinking level (low, medium, high when the agent offers them).", &["thread_id", "effort"], json!({ "thread_id": text("Thread id"), "effort": text("Thinking level") })),
        tool("thread_archive", "Hide (archived=true, default) or show a thread in the list.", &["thread_id"], json!({ "thread_id": text("Thread id"), "archived": flag("Default true") })),
        tool("review_list", "Finished worker threads with file changes you have not read yet (state, last reply, files, checks). thread_read or thread_diff marks one reviewed. Default limit 5; reply has total and hasMore.", &[], json!({ "limit": { "type": "number" } })),
        tool("review_fix", "Send the worker what to fix; the review becomes 'fix sent' until it finishes again.", &["thread_id", "note"], json!({ "thread_id": text("Thread id"), "note": text("What is wrong and what to change") })),
        tool("review_with_worker", "A cheap worker reviews a finished thread's diff read-only; read its VERDICT with thread_wait.", &["thread_id"], json!({ "thread_id": text("Thread id"), "agent_id": text("Optional agent id") })),
        tool("scorecard", "Per provider and account: tasks, success %, average seconds per turn, fix rounds per task, limited turns. Use it to pick workers.", &[], json!({ "days": { "type": "number", "description": "Look back this many days, default 30" } })),
        tool("thread_delete", "Delete a thread for good (refused while any thread runs). Prefer thread_archive.", &["thread_id"], thread_id()),
        tool("thread_export", "Save the thread as markdown to <folder>/_Memory/threads/ (folder defaults to the thread's project). Returns the file.", &["thread_id"], json!({ "thread_id": text("Thread id"), "folder": text("Optional project folder") })),
        tool("templates_list", "Prompt templates in ~/.mirai/templates (*.md). Use one with task_start template=<name>.", &[], none()),
        // projects and workspaces
        tool("projects_list", "All projects with name, workspace, archived, selected, thread count, worker rules on/off.", &[], none()),
        tool(
            "project_pinned",
            "Read (no files given) or set a project's pinned files: paths inside the project attached to the first message of every new session.",
            &["folder"],
            json!({ "folder": text("Project folder"), "files": { "type": "array", "items": { "type": "string" }, "description": "Paths relative to the project; [] clears" } }),
        ),
        tool("project_create", "Add a project folder; creates the folder if missing (parent must exist). Joins the shown workspace.", &["folder"], json!({ "folder": text("Absolute folder path") })),
        tool("project_select", "Make this folder the one new threads open in.", &["folder"], json!({ "folder": text("Absolute folder path") })),
        tool("project_rename", "Set the project's display name. Empty name resets it.", &["folder", "name"], json!({ "folder": text("Project folder"), "name": text("New name") })),
        tool("project_archive", "Hide (archived=true) or show again (false) a project and its threads.", &["folder"], json!({ "folder": text("Project folder"), "archived": flag("Default true") })),
        tool("project_remove", "Take a project off the list. Never deletes files; threads are kept.", &["folder"], json!({ "folder": text("Project folder") })),
        tool(
            "project_check_command",
            "Read the project's checks (no command given), or set the one catch-all check named 'project check' (empty command removes it). Checks run on this computer after a turn that changed files; the full list is edited in Settings > Projects > Checks.",
            &["folder"],
            json!({ "folder": text("Project folder"), "command": text("Shell command to run after every turn that changed files; empty removes it") }),
        ),
        tool("workspace", "Workspaces group projects (e.g. Office, Personal). action: create(name) | rename(name,new_name) | remove(name) | show(name or 'all') | assign(folder,name; empty name = none).", &["action"], json!({
            "action": text("create, rename, remove, show, assign"), "name": text("Workspace name"),
            "new_name": text("For rename"), "folder": text("Project folder, for assign") })),
        // settings
        tool("settings_get", "Mirai settings: theme, default agent, global worker rules, MCP servers, Kaggle status.", &[], none()),
        tool("settings_set", "Change Mirai settings. Any of: dark (bool), default_agent (agent id), global_rules (text for every worker).", &[], json!({
            "dark": flag("Dark theme"), "default_agent": text("Agent id new threads start on"), "global_rules": text("Rules for every worker, every session") })),
        tool("mcp_servers_list", "MCP servers workers get (from ~/.mirai/mcp.json): name, kind, on/off, and the url workers use.", &[], none()),
        tool("mcp_server_toggle", "Turn a worker MCP server on or off (off by default: every tool list costs worker context).", &["name", "on"], json!({ "name": text("Server name"), "on": flag("true = on") })),
        // memory
        tool(
            "rules_get",
            "Read the rules every session gets. scope: project (default) or global (every project).",
            &["folder"],
            json!({ "folder": text("Project folder"), "scope": text("project or global") }),
        ),
        tool(
            "rules_set",
            "Set rules sent to every session. scope: project (this project's rules) or global (~/.mirai/rules.md, every project). Empty text clears project rules. Only threads the user started may call it.",
            &["folder", "scope", "text"],
            json!({ "folder": text("Project folder"), "scope": text("project or global"), "text": text("The whole rules text") }),
        ),
        tool(
            "todo_list",
            "List the project's todos (Todo page), most urgent first. Filters: status (backlog, todo, in_progress, done, cancelled), priority (none, low, medium, high, urgent), label, query. open_only hides done and cancelled.",
            &["folder"],
            json!({ "folder": text("Project folder"), "status": text("One status"), "priority": text("One priority"), "label": text("One label"), "query": text("Text in title, id or description"), "open_only": flag("Hide done and cancelled"), "with_description": flag("Include each description") }),
        ),
        tool(
            "todo_add",
            "Add a todo to the project's Todo page. Returns its id, like MIR-12.",
            &["folder", "title"],
            json!({ "folder": text("Project folder"), "title": text("Short title"), "description": text("Markdown details"), "status": text("backlog, todo (default), in_progress, done, cancelled"), "priority": text("none, low, medium, high, urgent"), "labels": { "type": "array", "items": { "type": "string" } }, "due": text("YYYY-MM-DD") }),
        ),
        tool(
            "todo_update",
            "Change a todo by id (like MIR-12): tick it with done=true, or set status, priority, labels (replaces), due (empty clears), title, description.",
            &["folder", "id"],
            json!({ "folder": text("Project folder"), "id": text("Todo id, like MIR-12"), "done": flag("true = Done, false = Todo"), "status": text("backlog, todo, in_progress, done, cancelled"), "priority": text("none, low, medium, high, urgent"), "labels": { "type": "array", "items": { "type": "string" } }, "due": text("YYYY-MM-DD, empty clears"), "title": text("New title"), "description": text("New markdown description") }),
        ),
        tool("project_mcp_get", "Read the MCP server assignment for a project: which library servers it uses.", &["folder"], json!({ "folder": text("Project folder") })),
        tool(
            "project_mcp_set",
            "Set the MCP servers for a project. Use library server names from mcp_servers_list. Agents in this project get exactly these servers.",
            &["folder", "names"],
            json!({ "folder": text("Project folder"), "names": { "type": "array", "items": { "type": "string" }, "description": "Library server names; [] = none" } }),
        ),
        tool("kaggle_status", "Kaggle model (kaggle/qwen3.8:27b): base url, key set or not (never shown), endpoint test (200 with key, 401 without).", &[], none()),
        tool("kaggle_switch", "New Kaggle session: replaces only baseURL and apiKey of the kaggle provider in ~/.config/opencode/opencode.json (backup first), tests the endpoint, restarts OpenCode agents. Never echo the key back.", &[], json!({
            "base_url": text("https://…/v1"), "api_key": text("API key"), "pasted": text("Or the READY output with BASE_URL=… API_KEY=… lines") })),
        tool("api_keys_list", "Model API keys (NVIDIA, DigitalOcean, …) saved as OpenCode providers: provider id, base url, key hint (never the key), model count.", &[], none()),
        tool("api_keys_add", "Save model API keys as OpenCode providers (one provider per key: nvidia, nvidia-2…). Keeps only coding models, restarts OpenCode agents. Never echo keys back.", &["service", "keys"], json!({
            "service": text("nvidia, or-free (OpenRouter free models only), do, cloudflare, or a new name"), "base_url": text("Needed for a new service; known ones know theirs"),
            "account_id": text("Cloudflare only: the account id"), "account": text("Which login the keys belong to, e.g. an email (optional label)"), "keys": text("One key per line") })),
        tool("api_keys_remove", "Remove one API key provider from the OpenCode config, restarts OpenCode agents.", &["provider_id"], json!({ "provider_id": text("e.g. nvidia-2") })),
        tool("api_keys_test", "One-token chat with an API key provider's first model: ok + seconds, or the error.", &["provider_id"], json!({ "provider_id": text("e.g. nvidia") })),
        tool("api_keys_usage", "Cloudflare and OpenRouter Free keys: free neurons or requests used today of the daily limit, and minutes until the 00:00 UTC reset.", &["provider_id"], json!({ "provider_id": text("e.g. cloudflare-2") })),
    ])
}
