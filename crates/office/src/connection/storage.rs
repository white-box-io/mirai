use super::*;

pub(super) fn connectors_file() -> PathBuf {
    paths::mirai_dir().join("connectors.json")
}

pub(super) fn links_file() -> PathBuf {
    paths::mirai_dir().join("project_links.json")
}

/// The single-file format before connectors existed.
pub(super) fn old_connections_file() -> PathBuf {
    paths::mirai_dir().join("connections.json")
}

pub(super) fn read_list<T: serde::de::DeserializeOwned>(path: &Path) -> Vec<T> {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub(super) fn write_list<T: Serialize>(path: &Path, list: &[T]) -> Result<()> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(list)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

/// Splits an old `connections.json` into connectors + project links once (the old file is kept as .bak).
pub(super) fn migrate_old_file() {
    let old = old_connections_file();
    if !old.exists() || connectors_file().exists() {
        return;
    }
    let mut connectors: Vec<Connector> = Vec::new();
    let mut links: Vec<ProjectLink> = Vec::new();
    for connection in read_list::<Connection>(&old) {
        let connector_id = match connectors.iter().find(|connector| connector.host == connection.host && connector.user == connection.user) {
            Some(connector) => connector.id.clone(),
            None => {
                let id = unique_id(&connection.host, &connectors);
                connectors.push(Connector {
                    id: id.clone(),
                    name: connection.host.clone(),
                    host: connection.host.clone(),
                    port: connection.port,
                    user: connection.user.clone(),
                    key_path: connection.key_path.clone(),
                    protocol: String::new(),
                    auth: String::new(),
                    notes: String::new(),
                });
                id
            }
        };
        links.push(ProjectLink {
            local_root: connection.local_root,
            name: connection.name,
            connector_id,
            remote_root: connection.remote_root,
            backup_root: connection.backup_root,
            database: connection.database,
            auto_backup: connection.auto_backup,
            ..Default::default()
        });
    }
    if write_list(&connectors_file(), &connectors).is_ok() && write_list(&links_file(), &links).is_ok() {
        let _ = std::fs::rename(&old, old.with_extension("json.bak"));
    }
}

/// "acme main.co" → "acme-main-co", made unique among existing connectors.
pub(super) fn unique_id(name: &str, existing: &[Connector]) -> String {
    let base: String = name.to_lowercase().chars().map(|character| if character.is_ascii_alphanumeric() { character } else { '-' }).collect();
    let base = base.trim_matches('-').to_string();
    let base = if base.is_empty() { "server".to_string() } else { base };
    let mut candidate = base.clone();
    let mut number = 2;
    while existing.iter().any(|connector| connector.id == candidate) {
        candidate = format!("{base}-{number}");
        number += 1;
    }
    candidate
}

pub fn connectors() -> Vec<Connector> {
    migrate_old_file();
    read_list(&connectors_file())
}
