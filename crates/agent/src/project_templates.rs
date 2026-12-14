//! Project templates: a saved project setup (MCP servers, rules, server, database, editor settings, agent)
//! that one click applies to a project. Saved in `~/.mirai/project-templates.json`; the built-in ones are code.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use office::{Connector, ProjectLink};
use serde::{Deserialize, Serialize};

pub const OFFICE_TEMPLATE_ID: &str = "office-php-live-server";

/// Mirai's own tool servers in a template, and the tool group each one switches on for the project.
pub const MIRAI_SERVERS: [(&str, &str); 3] = [("mirai-office", "office"), ("mirai-mysql", "database"), ("mirai-memory", "memory")];

/// Templates saved before the `mirai-` rename still name `hive_office` and friends.
fn mirai_group_of(server: &str) -> Option<&'static str> {
    let server = paths::mirai_servers::current_name(server);
    MIRAI_SERVERS.iter().find(|(name, _)| *name == server).map(|(_, group)| *group)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectTemplate {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub builtin: bool,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    #[serde(default)]
    pub rules: String,
    /// Empty = pick a server when the template is applied.
    #[serde(default)]
    pub connector_id: String,
    #[serde(default)]
    pub mysql_connection: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub upload_on_save: bool,
    #[serde(default)]
    pub pull_on_open: bool,
    /// Agent id new threads start on; empty = leave it as it is.
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub model: String,
}

pub fn templates_file() -> PathBuf {
    paths::mirai_dir().join("project-templates.json")
}

const OFFICE_RULES: &str = "\
Back up every file before editing it.
Pull the live copy before editing a file.
Never use MAX(id)+1 for IDs. Use AUTO_INCREMENT only.
Money, passes, tickets, QR: security first. Check every page, lookup and API in that flow for leaks.
Public lookups match exact private keys only (full mobile, email, order ID). Never name or partial search.
Never show or link another person's pass, QR, payment or personal data.
Paid status comes from the server and payment gateway, never from the request.";

pub fn builtin_templates() -> Vec<ProjectTemplate> {
    vec![ProjectTemplate {
        id: OFFICE_TEMPLATE_ID.into(),
        name: "Office (PHP + live server)".into(),
        builtin: true,
        mcp_servers: vec!["mirai-office".into(), "mirai-mysql".into(), "mirai-memory".into()],
        rules: OFFICE_RULES.into(),
        upload_on_save: false,
        pull_on_open: true,
        ..Default::default()
    }]
}

/// Built-in templates first, then the saved ones.
pub fn all() -> Vec<ProjectTemplate> {
    all_from(&templates_file())
}

pub fn all_from(path: &Path) -> Vec<ProjectTemplate> {
    let mut templates = builtin_templates();
    templates.extend(load_user_from(path));
    templates
}

pub fn load_user_from(path: &Path) -> Vec<ProjectTemplate> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_user_to(path: &Path, templates: &[ProjectTemplate]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(templates)?;
    std::fs::write(path, text).with_context(|| format!("write {}", path.display()))
}

pub fn save_user(template: &ProjectTemplate) -> Result<ProjectTemplate> {
    save_user_in(&templates_file(), template)
}

pub fn delete_user(id: &str) -> Result<()> {
    delete_user_in(&templates_file(), id)
}

/// Adds the template, or replaces the saved one with the same id. A built-in id is never replaced: it gets a new id.
pub fn save_user_in(path: &Path, template: &ProjectTemplate) -> Result<ProjectTemplate> {
    let mut saved = load_user_from(path);
    let mut template = ProjectTemplate { builtin: false, ..template.clone() };
    let is_existing_user = saved.iter().any(|existing| existing.id == template.id);
    if !is_existing_user {
        template.id = unique_id(&template.name, &all_from(path));
    }
    match saved.iter_mut().find(|existing| existing.id == template.id) {
        Some(existing) => *existing = template.clone(),
        None => saved.push(template.clone()),
    }
    save_user_to(path, &saved)?;
    Ok(template)
}

pub fn delete_user_in(path: &Path, id: &str) -> Result<()> {
    let mut saved = load_user_from(path);
    saved.retain(|template| template.id != id);
    save_user_to(path, &saved)
}

fn slug(name: &str) -> String {
    let words: Vec<String> = name.to_lowercase().split(|character: char| !character.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect();
    if words.is_empty() { "template".into() } else { words.join("-") }
}

fn unique_id(name: &str, existing: &[ProjectTemplate]) -> String {
    let base = slug(name);
    let mut candidate = base.clone();
    let mut number = 2;
    while existing.iter().any(|template| template.id == candidate) {
        candidate = format!("{base}-{number}");
        number += 1;
    }
    candidate
}

/// A template made from a project's current setup.
pub fn from_project(name: &str, link: Option<&ProjectLink>, mcp_servers: Vec<String>, rules: &str, agent_id: &str) -> ProjectTemplate {
    let link = link.cloned().unwrap_or_default();
    ProjectTemplate {
        id: String::new(),
        name: name.trim().to_string(),
        builtin: false,
        mcp_servers,
        rules: rules.trim().to_string(),
        connector_id: link.connector_id,
        mysql_connection: link.mysql_connection,
        database: link.database,
        upload_on_save: link.upload_on_save.unwrap_or(false),
        pull_on_open: link.pull_on_open.unwrap_or(false),
        agent_id: agent_id.to_string(),
        model: link.default_model.unwrap_or_default(),
    }
}

/// Everything one template sets on one project, and what to tell the user about it.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyPlan {
    pub link: ProjectLink,
    /// The servers to switch on; None = leave the project's MCP setup alone.
    pub mcp_servers: Option<Vec<String>>,
    /// Mirai tool groups to switch on for the project.
    pub mirai_groups: Vec<&'static str>,
    pub rules: Option<String>,
    pub agent_id: Option<String>,
    pub summary: Vec<String>,
}

/// `connector_choice` is the server picked at apply time (empty = the template's own, else none).
pub fn plan_apply(template: &ProjectTemplate, folder: &str, existing_link: Option<&ProjectLink>, connector_choice: &str, library: &[String], connectors: &[Connector]) -> ApplyPlan {
    let mut summary = Vec::new();
    let mut link = existing_link.cloned().unwrap_or_else(|| ProjectLink { local_root: folder.to_string(), name: crate::projects::short_folder_name(folder), auto_backup: true, ..Default::default() });

    let (mirai_names, library_names): (Vec<&String>, Vec<&String>) = template.mcp_servers.iter().partition(|name| mirai_group_of(name).is_some());
    let mirai_groups: Vec<&'static str> = mirai_names.iter().filter_map(|name| mirai_group_of(name)).collect();
    let (found, missing): (Vec<String>, Vec<String>) = library_names.into_iter().cloned().partition(|name| library.contains(name));
    let mcp_servers = (!found.is_empty()).then(|| found.clone());
    if !template.mcp_servers.is_empty() {
        let shown: Vec<String> = mirai_names.iter().map(|name| name.to_string()).chain(found).collect();
        let mut line = format!("MCP servers: {}", if shown.is_empty() { "none".to_string() } else { shown.join(", ") });
        if !missing.is_empty() {
            line.push_str(&format!(" (not in your library: {})", missing.join(", ")));
        }
        summary.push(line);
    }

    let rules = (!template.rules.trim().is_empty()).then(|| template.rules.trim().to_string());
    if let Some(rules) = &rules {
        summary.push(format!("Rules: {} lines", rules.lines().filter(|line| !line.trim().is_empty()).count()));
    }

    let connector_id = if connector_choice.is_empty() { template.connector_id.as_str() } else { connector_choice };
    match connectors.iter().find(|connector| connector.id == connector_id) {
        Some(connector) => {
            link.connector_id = connector.id.clone();
            summary.push(format!("Server: {}", connector.name));
        }
        None => summary.push("Server: not set".into()),
    }

    if !template.mysql_connection.is_empty() {
        link.mysql_connection = template.mysql_connection.clone();
        link.database = template.database.clone();
        summary.push(if template.database.is_empty() { "Database: connection set".into() } else { format!("Database: {}", template.database) });
    }

    link.upload_on_save = Some(template.upload_on_save);
    link.pull_on_open = Some(template.pull_on_open);
    if !template.model.is_empty() {
        link.default_model = Some(template.model.clone());
    }
    summary.push(format!("Upload on save: {}", on_off(template.upload_on_save)));
    summary.push(format!("Pull on open: {}", on_off(template.pull_on_open)));

    let agent_id = (!template.agent_id.is_empty()).then(|| template.agent_id.clone());
    if let Some(agent_id) = &agent_id {
        let model = if template.model.is_empty() { String::new() } else { format!(" / {}", template.model) };
        summary.push(format!("Default agent: {agent_id}{model}"));
    }

    ApplyPlan { link, mcp_servers, mirai_groups, rules, agent_id, summary }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Writes the link and the MCP assignment of a plan. Rules and the default agent are applied by the hub.
pub fn apply_files(folder: &str, plan: &ApplyPlan) -> Result<()> {
    office::connection::save_link(&plan.link)?;
    if let Some(servers) = &plan.mcp_servers {
        crate::project_mcp::set_assigned(folder, servers)?;
    }
    for group in &plan.mirai_groups {
        crate::worker_mirai_tools::set_group(folder, group, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-templates-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder.join("project-templates.json")
    }

    fn connector(id: &str, name: &str) -> Connector {
        Connector { id: id.into(), name: name.into(), host: "example.test".into(), user: "me".into(), ..Default::default() }
    }

    fn library() -> Vec<String> {
        vec!["hive_office".into(), "hive_mysql".into(), "other".into()]
    }

    #[test]
    fn office_template_is_built_in_with_the_expected_setup() {
        let office = &builtin_templates()[0];
        assert_eq!(office.mcp_servers, ["mirai-office", "mirai-mysql", "mirai-memory"]);
        assert!(!office.upload_on_save && office.pull_on_open);
        assert!(office.rules.contains("MAX(id)+1"));
    }

    #[test]
    fn apply_sets_everything_and_reports_missing_servers() {
        let office = builtin_templates().remove(0);
        let plan = plan_apply(&office, "F:/work/site", None, "live", &library(), &[connector("live", "Live server")]);
        assert_eq!(plan.mirai_groups, ["office", "database", "memory"]);
        assert!(plan.mcp_servers.is_none());
        assert_eq!(plan.link.connector_id, "live");
        assert_eq!(plan.link.upload_on_save, Some(false));
        assert_eq!(plan.link.pull_on_open, Some(true));
        assert!(plan.rules.as_deref().is_some_and(|rules| rules.contains("Back up")));
        assert!(plan.summary.contains(&"MCP servers: mirai-office, mirai-mysql, mirai-memory".to_string()));
        assert!(plan.summary.contains(&"Server: Live server".to_string()));
    }

    #[test]
    fn library_servers_are_assigned_and_missing_ones_reported() {
        let template = ProjectTemplate { name: "T".into(), mcp_servers: vec!["other".into(), "gone".into(), "hive_office".into()], ..Default::default() };
        let plan = plan_apply(&template, "F:/x", None, "", &library(), &[]);
        assert_eq!(plan.mcp_servers, Some(vec!["other".to_string()]));
        assert_eq!(plan.mirai_groups, ["office"]);
        assert!(plan.summary.contains(&"MCP servers: hive_office, other (not in your library: gone)".to_string()));
    }

    #[test]
    fn template_model_becomes_the_project_default_model() {
        let template = ProjectTemplate { name: "T".into(), model: "sonnet".into(), ..Default::default() };
        assert_eq!(plan_apply(&template, "F:/x", None, "", &[], &[]).link.default_model.as_deref(), Some("sonnet"));
        let no_model = ProjectTemplate { name: "T".into(), ..Default::default() };
        assert_eq!(plan_apply(&no_model, "F:/x", None, "", &[], &[]).link.default_model, None);
    }

    #[test]
    fn apply_without_a_server_leaves_the_link_server_empty() {
        let office = builtin_templates().remove(0);
        let plan = plan_apply(&office, "F:/work/site", None, "", &library(), &[connector("live", "Live server")]);
        assert!(plan.link.connector_id.is_empty());
        assert!(plan.summary.contains(&"Server: not set".to_string()));
    }

    #[test]
    fn apply_keeps_the_existing_link_fields() {
        let existing = ProjectLink { local_root: "F:/work/site".into(), remote_root: "/var/www".into(), backup_root: "D:/backups".into(), ..Default::default() };
        let template = ProjectTemplate { name: "T".into(), mysql_connection: "db1".into(), database: "shop".into(), ..Default::default() };
        let plan = plan_apply(&template, "F:/work/site", Some(&existing), "", &[], &[]);
        assert_eq!(plan.link.remote_root, "/var/www");
        assert_eq!(plan.link.backup_root, "D:/backups");
        assert_eq!(plan.link.database, "shop");
        assert!(plan.mcp_servers.is_none() && plan.mirai_groups.is_empty() && plan.rules.is_none() && plan.agent_id.is_none());
    }

    #[test]
    fn template_picks_its_own_server_unless_one_is_chosen() {
        let template = ProjectTemplate { name: "T".into(), connector_id: "a".into(), ..Default::default() };
        let connectors = [connector("a", "A"), connector("b", "B")];
        assert_eq!(plan_apply(&template, "F:/x", None, "", &[], &connectors).link.connector_id, "a");
        assert_eq!(plan_apply(&template, "F:/x", None, "b", &[], &connectors).link.connector_id, "b");
    }

    #[test]
    fn save_from_project_copies_the_setup() {
        let link = ProjectLink { connector_id: "live".into(), mysql_connection: "db1".into(), database: "shop".into(), upload_on_save: Some(true), pull_on_open: Some(true), ..Default::default() };
        let template = from_project("  My setup ", Some(&link), vec!["hive_office".into()], "Rule one\n", "codex");
        assert_eq!(template.name, "My setup");
        assert_eq!(template.connector_id, "live");
        assert_eq!(template.database, "shop");
        assert!(template.upload_on_save && template.pull_on_open);
        assert_eq!(template.rules, "Rule one");
        assert_eq!(template.agent_id, "codex");
    }

    #[test]
    fn saved_templates_round_trip_and_get_unique_ids() {
        let path = temp_file("roundtrip");
        let first = save_user_in(&path, &ProjectTemplate { name: "Shop".into(), ..Default::default() }).unwrap();
        let second = save_user_in(&path, &ProjectTemplate { name: "Shop".into(), ..Default::default() }).unwrap();
        assert_eq!(first.id, "shop");
        assert_eq!(second.id, "shop-2");
        assert_eq!(all_from(&path).len(), 3);
        let edited = save_user_in(&path, &ProjectTemplate { rules: "new".into(), ..first.clone() }).unwrap();
        assert_eq!(edited.id, "shop");
        assert_eq!(load_user_from(&path).iter().find(|template| template.id == "shop").unwrap().rules, "new");
        delete_user_in(&path, "shop").unwrap();
        assert_eq!(load_user_from(&path).len(), 1);
    }

    #[test]
    fn saving_over_a_built_in_makes_a_copy() {
        let path = temp_file("builtin");
        let copy = save_user_in(&path, &builtin_templates()[0]).unwrap();
        assert_ne!(copy.id, OFFICE_TEMPLATE_ID);
        assert!(!copy.builtin);
        assert_eq!(builtin_templates().len(), 1);
    }

    #[test]
    fn missing_or_broken_file_gives_only_built_ins() {
        let path = temp_file("broken");
        assert_eq!(all_from(&path).len(), 1);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(all_from(&path).len(), 1);
    }
}
