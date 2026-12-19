//! Mirai's own tools come as seven MCP servers on one port, so an agent loads only the lists it needs:
//! `mirai` (`/mcp`), `mirai-browser` (`/mcp/browser`), `mirai-mysql` (`/mcp/mysql`), `mirai-office`,
//! `mirai-memory`, `mirai-brain` (the project brain, every agent in every project), `mirai-admin` (only
//! threads you started yourself: those without a parent thread).
//! Every name starts with `mirai-`, so agents never mix them up with other servers (e.g. a real-browser MCP).

pub struct MiraiServer {
    pub name: &'static str,
    /// The url path after `/mcp`; empty for the main server.
    pub path: &'static str,
    pub detail: &'static str,
    pub admin_only: bool,
}

pub const SERVERS: &[MiraiServer] = &[
    MiraiServer { name: "mirai", path: "", detail: "workers, threads, review, projects, templates", admin_only: false },
    MiraiServer { name: "mirai-browser", path: "browser", detail: "built-in Browser pane: open, read, click, inspect, guide, record", admin_only: false },
    MiraiServer { name: "mirai-mysql", path: "mysql", detail: "MySQL live read-only and local copy", admin_only: false },
    MiraiServer { name: "mirai-office", path: "office", detail: "server pull, backup, diff, upload queue, connectors", admin_only: false },
    MiraiServer { name: "mirai-memory", path: "memory", detail: "global and project rules, todos, project outline", admin_only: false },
    MiraiServer { name: "mirai-brain", path: "brain", detail: "project brain: overview, find, file cards, one definition's code, related files, notes", admin_only: false },
    MiraiServer { name: "mirai-admin", path: "admin", detail: "settings, usage, Kaggle, project setup", admin_only: true },
];

/// Names saved before the `mirai-` rename (project templates, settings) → today's name.
pub fn current_name(saved: &str) -> &str {
    match saved {
        "hive" => "mirai",
        "hive_mysql" | "mirai_mysql" => "mirai-mysql",
        "hive_office" | "mirai_office" => "mirai-office",
        "hive_plans" | "mirai_plans" | "mirai-plans" => "mirai",
        "hive_memory" | "mirai_memory" => "mirai-memory",
        "hive_admin" | "mirai_admin" => "mirai-admin",
        other => other,
    }
}

const MAIN_TOOLS: &[&str] = &["projects_list", "project_select", "workspace", "scorecard"];

/// Which server a Mirai tool belongs to.
pub fn server_of(tool: &str) -> &'static str {
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| tool.starts_with(prefix));
    if starts(&["browser_", "window_record_"]) {
        "browser"
    } else if starts(&["mysql_", "full_output"]) {
        "mysql"
    } else if starts(&["office_", "connector"]) {
        "office"
    } else if starts(&["rules_", "todo_", "repo_map", "lesson"]) {
        "memory"
    } else if starts(&["brain_"]) {
        "brain"
    } else if starts(&["agent", "task_", "chain_", "thread", "review_", "templates_", "team_"]) || MAIN_TOOLS.contains(&tool) {
        ""
    } else {
        "admin"
    }
}

/// The server path in a request path: `/mcp/office?project=…` → `office`, `/mcp` → ``. None when not mirai-mcp.
pub fn path_of_request(request_path: &str) -> Option<&str> {
    let route = request_path.split('?').next().unwrap_or_default().trim_end_matches('/');
    let rest = route.strip_prefix("/mcp")?;
    match rest.strip_prefix('/') {
        Some(name) => SERVERS.iter().any(|server| server.path == name).then_some(name),
        None => rest.is_empty().then_some(""),
    }
}

/// The url of one server, scoped to a project folder when given.
pub fn url(server: &MiraiServer, folder: Option<&str>) -> String {
    url_for(server, folder, None)
}

/// The url of one server for a project folder and the calling thread.
pub fn url_for(server: &MiraiServer, folder: Option<&str>, thread_id: Option<&str>) -> String {
    let main = crate::scope::mcp_url_for(folder, thread_id);
    if server.path.is_empty() {
        return main;
    }
    match main.split_once('?') {
        Some((base, query)) => format!("{base}/{}?{query}", server.path),
        None => format!("{main}/{}", server.path),
    }
}

/// Marks a url as a terminal you started yourself: every tool, whatever the project's worker tool groups say.
pub const LEADER_FLAG: &str = "leader=1";

/// Every server for a terminal you started in `folder`, each url carrying [`LEADER_FLAG`].
pub fn leader_urls_for(folder: Option<&str>) -> Vec<(&'static str, String)> {
    urls_for(folder, None, None, true)
        .into_iter()
        .map(|(name, url)| {
            let joiner = if url.contains('?') { '&' } else { '?' };
            (name, format!("{url}{joiner}{LEADER_FLAG}"))
        })
        .collect()
}

/// True for a request from a terminal you started (its url carries [`LEADER_FLAG`]).
pub fn is_leader_request(request_path: &str) -> bool {
    request_path.split_once('?').is_some_and(|(_, query)| query.split('&').any(|pair| pair == LEADER_FLAG))
}

/// (name, url) of the servers one session gets, the same for every thread. `allowed_tools` None = every
/// server; Some = only servers holding a tool on the list. The admin server only when `with_admin`.
pub fn urls_for(folder: Option<&str>, thread_id: Option<&str>, allowed_tools: Option<&[&str]>, with_admin: bool) -> Vec<(&'static str, String)> {
    SERVERS
        .iter()
        .filter(|server| if server.admin_only { with_admin } else { allowed_tools.is_none_or(|tools| tools.iter().any(|tool| server_of(tool) == server.path)) })
        .map(|server| (server.name, url_for(server, folder, thread_id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leader_urls_carry_the_flag() {
        let urls = leader_urls_for(Some("F:\\app"));
        assert!(urls.iter().all(|(_, url)| is_leader_request(url.trim_start_matches("http://127.0.0.1:10130"))));
        assert!(!is_leader_request("/mcp?project=F%3A"));
        assert!(urls.iter().any(|(name, _)| *name == "mirai-admin"));
    }

    #[test]
    fn tools_land_on_their_server() {
        assert_eq!(server_of("mysql_query"), "mysql");
        assert_eq!(server_of("office_pull"), "office");
        assert_eq!(server_of("templates_list"), "");
        assert_eq!(server_of("rules_get"), "memory");
        assert_eq!(server_of("rules_set"), "memory");
        assert_eq!(server_of("todo_update"), "memory");
        assert_eq!(server_of("repo_map"), "memory");
        assert_eq!(server_of("brain_find"), "brain");
        assert_eq!(server_of("brain_note"), "brain");
        assert_eq!(server_of("thread_wait"), "");
        assert_eq!(server_of("agents_list"), "");
        assert_eq!(server_of("settings_set"), "admin");
        assert_eq!(server_of("usage"), "admin");
    }

    #[test]
    fn request_paths_name_the_server() {
        assert_eq!(path_of_request("/mcp"), Some(""));
        assert_eq!(path_of_request("/mcp?project=F%3A"), Some(""));
        assert_eq!(path_of_request("/mcp/office?project=F%3A&thread=t1"), Some("office"));
        assert_eq!(path_of_request("/mcp/nope"), None);
        assert_eq!(path_of_request("/mcpx"), None);
    }

    #[test]
    fn urls_keep_the_project() {
        let office = SERVERS.iter().find(|server| server.path == "office").unwrap();
        assert_eq!(url(office, None), "http://127.0.0.1:10130/mcp/office");
        assert!(url(office, Some("F:\\app")).starts_with("http://127.0.0.1:10130/mcp/office?project="));
        assert!(url_for(office, Some("F:\\app"), Some("t7")).ends_with("/mcp/office?project=F%3A%5Capp&thread=t7"));
    }

    #[test]
    fn urls_follow_the_allowed_tools() {
        fn names(urls: Vec<(&'static str, String)>) -> Vec<&'static str> {
            urls.into_iter().map(|(name, _)| name).collect()
        }
        assert_eq!(names(urls_for(Some("F:\\app"), Some("t7"), Some(&["office_pull", "settings_set"]), false)), vec!["mirai-office"]);
        assert_eq!(names(urls_for(None, None, Some(&["browser_open"]), false)), vec!["mirai-browser"]);
        assert_eq!(server_of("browser_click"), "browser");
        assert_eq!(current_name("hive_office"), "mirai-office");
        assert_eq!(current_name("hive_plans"), "mirai");
        assert_eq!(current_name("mirai-plans"), "mirai");
        assert_eq!(names(urls_for(None, None, None, false)).len(), SERVERS.len() - 1);
        assert_eq!(names(urls_for(None, None, None, true)).len(), SERVERS.len());
        let everything = urls_for(Some("F:\\app"), Some("t7"), None, true);
        assert!(everything.iter().all(|(_, url)| url.contains("thread=t7")));
    }
}
