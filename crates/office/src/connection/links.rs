use super::*;

pub const SSH_PROGRAM: &str = "ssh.exe";

pub fn server_name(connector_id: &str, host: &str) -> String {
    connectors().into_iter().find(|connector| connector.id == connector_id).map(|connector| connector.name).filter(|name| !name.is_empty()).unwrap_or_else(|| host.to_string())
}

pub(super) fn quote_for_remote_shell(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

pub fn ssh_arguments(user: &str, host: &str, port: u16, key_path: Option<&str>, remote_root: Option<&str>) -> Vec<String> {
    let mut arguments = vec!["-p".to_string(), port.to_string()];
    if let Some(key_path) = key_path.filter(|key| !key.is_empty()) {
        arguments.push("-i".to_string());
        arguments.push(key_path.to_string());
    }
    arguments.push("-t".to_string());
    arguments.push(format!("{user}@{host}"));
    if let Some(remote_root) = remote_root.filter(|root| !root.is_empty()) {
        arguments.push(format!("cd {} && exec $SHELL -l", quote_for_remote_shell(remote_root)));
    }
    arguments
}

/// ssh arguments for a project's linked server: key unless it uses a password, in the project's remote folder.
pub fn connection_ssh_arguments(connection: &Connection) -> Vec<String> {
    let key_path = (!connection.uses_password()).then_some(connection.key_path.as_str());
    ssh_arguments(&connection.user, &connection.host, connection.port, key_path, Some(&connection.remote_root))
}

pub fn links() -> Vec<ProjectLink> {
    migrate_old_file();
    read_list(&links_file())
}

/// Adds a connector (empty id = new, gets one) or replaces the one with the same id. Returns its id.
pub fn save_connector(connector: &Connector) -> Result<String> {
    anyhow::ensure!(!connector.host.trim().is_empty(), "host is empty");
    let mut all = connectors();
    let mut connector = connector.clone();
    if connector.id.is_empty() {
        connector.id = unique_id(if connector.name.is_empty() { &connector.host } else { &connector.name }, &all);
    }
    if connector.name.trim().is_empty() {
        connector.name = connector.host.clone();
    }
    all.retain(|existing| existing.id != connector.id);
    all.push(connector.clone());
    write_list(&connectors_file(), &all)?;
    Ok(connector.id)
}

/// Refused while a project still uses it.
pub fn remove_connector(id: &str) -> Result<()> {
    let users: Vec<String> = links().into_iter().filter(|link| link.connector_id == id).map(|link| link.name).collect();
    if !users.is_empty() {
        bail!("still used by: {}. Link those projects to another connector first.", users.join(", "));
    }
    let mut all = connectors();
    all.retain(|connector| connector.id != id);
    write_list(&connectors_file(), &all)
}

/// Adds or replaces the link for its `local_root`.
pub fn save_link(link: &ProjectLink) -> Result<()> {
    let mut all = links();
    all.retain(|existing| !same_folder(&existing.local_root, &link.local_root));
    all.push(link.clone());
    write_list(&links_file(), &all)
}

pub fn remove_link(local_root: &str) -> Result<()> {
    let mut all = links();
    all.retain(|existing| !same_folder(&existing.local_root, local_root));
    write_list(&links_file(), &all)
}

/// The link for exactly this project folder.
pub fn link_for_project(folder: &str) -> Option<ProjectLink> {
    links().into_iter().find(|link| same_folder(&link.local_root, folder))
}

/// The link whose project root holds `path` (longest match wins).
pub fn link_holding(path: &str) -> Option<ProjectLink> {
    let wanted = normalize(path);
    links()
        .into_iter()
        .filter(|link| !link.local_root.is_empty())
        .filter(|link| {
            let root = normalize(&link.local_root);
            wanted == root || wanted.starts_with(&format!("{root}\\"))
        })
        .max_by_key(|link| link.local_root.len())
}

/// The resolved connection whose project root holds `path` (longest match wins).
pub fn connection_for(path: &str) -> Option<Connection> {
    let link = link_holding(path)?;
    let connector = connectors().into_iter().find(|connector| connector.id == link.connector_id);
    Some(Connection::from_parts(&link, connector.as_ref()))
}

pub(super) fn normalize(path: &str) -> String {
    path.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

pub(super) fn same_folder(first: &str, second: &str) -> bool {
    normalize(first) == normalize(second)
}
