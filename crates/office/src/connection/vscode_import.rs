use super::*;

/// Reads `<folder>/.vscode/remote-dir-diff.json` and `sftp.json`, reuses a connector with the same host and user
/// (or adds one), and saves the project link. Keeps an existing link's key, backup folder and database.
/// A password in sftp.json is stored encrypted in secrets.db (`mirai:connector:<id>:password`), never returned.
pub fn import_from_vscode(folder: &str) -> Result<Connection> {
    let vscode = Path::new(folder).join(".vscode");
    let diff_config = read_jsonc(&vscode.join("remote-dir-diff.json")).ok();
    let sftp_config = read_jsonc(&vscode.join("sftp.json")).ok();
    anyhow::ensure!(diff_config.is_some() || sftp_config.is_some(), "no .vscode/remote-dir-diff.json or sftp.json in {folder}");
    let text = |config: &Option<serde_json::Value>, key: &str| {
        config.as_ref().and_then(|config| config.get(key)).and_then(|value| value.as_str()).unwrap_or_default().to_string()
    };
    let remote_root = [text(&diff_config, "remotePath"), text(&sftp_config, "remotePath")].into_iter().find(|path| !path.is_empty()).unwrap_or_default();
    let host = text(&sftp_config, "host");
    let user = text(&sftp_config, "username");
    let protocol = match text(&sftp_config, "protocol").as_str() {
        "ftp" => "ftp",
        "sftp" => "sftp",
        _ => "",
    };
    let default_port = if protocol == "ftp" { 21 } else { 22 };
    let port = sftp_config.as_ref().and_then(|config| config.get("port")).and_then(|port| port.as_u64()).unwrap_or(default_port) as u16;
    let password = text(&sftp_config, "password");
    let key_path = text(&sftp_config, "privateKeyPath");
    let existing_link = link_for_project(folder);
    let found_connector = connectors().into_iter().find(|connector| !host.is_empty() && connector.host == host && connector.user == user);
    let connector_name = [text(&sftp_config, "name"), host.clone()].into_iter().find(|name| !name.is_empty()).unwrap_or_default();
    let uses_password = !password.is_empty() && key_path.is_empty() && found_connector.as_ref().is_none_or(|connector| connector.key_path.is_empty());
    let connector_id = match found_connector {
        Some(connector) => {
            if uses_password && connector.auth != "password" {
                save_connector(&Connector { auth: "password".into(), protocol: if connector.protocol.is_empty() { protocol.into() } else { connector.protocol.clone() }, ..connector.clone() })?;
            }
            connector.id
        }
        None if !host.is_empty() => {
            let auth = if uses_password { "password" } else { "" };
            save_connector(&Connector { name: connector_name.clone(), host, port, user, key_path, protocol: protocol.into(), auth: auth.into(), ..Default::default() })?
        }
        None => existing_link.as_ref().map(|link| link.connector_id.clone()).unwrap_or_default(),
    };
    if !password.is_empty() && !connector_id.is_empty() {
        crate::secrets::save(&crate::secrets::connector_password_name(&connector_id), &password)?;
    }
    let connector_label = connectors().into_iter().find(|connector| connector.id == connector_id).map(|connector| connector.name).unwrap_or(connector_name);
    let folder_name = Path::new(folder).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match existing_link.as_ref().map(|link| link.name.clone()).filter(|name| !name.is_empty()) {
        Some(name) => name,
        None if !connector_label.is_empty() && !remote_root.is_empty() => link_name_from(&connector_label, &remote_root),
        None => [text(&diff_config, "name"), text(&sftp_config, "name"), folder_name].into_iter().find(|name| !name.is_empty()).unwrap_or_default(),
    };
    let link = ProjectLink {
        local_root: folder.to_string(),
        name,
        connector_id,
        remote_root: remote_root.trim_end_matches('/').to_string(),
        backup_root: existing_link.as_ref().map(|link| link.backup_root.clone()).unwrap_or_default(),
        database: existing_link.as_ref().map(|link| link.database.clone()).unwrap_or_default(),
        mysql_connection: existing_link.as_ref().map(|link| link.mysql_connection.clone()).unwrap_or_default(),
        auto_backup: existing_link.as_ref().map(|link| link.auto_backup).unwrap_or(true),
        office_lock: existing_link.as_ref().is_some_and(|link| link.office_lock),
        ignore: match existing_link.as_ref().map(|link| link.ignore.clone()).filter(|ignore| !ignore.is_empty()) {
            Some(ignore) => ignore,
            None => sftp_ignore_list(&sftp_config),
        },
        upload_on_save: existing_link.as_ref().and_then(|link| link.upload_on_save),
        pull_on_open: existing_link.as_ref().and_then(|link| link.pull_on_open),
        default_model: existing_link.as_ref().and_then(|link| link.default_model.clone()),
        checks: existing_link.as_ref().map(|link| link.checks.clone()).unwrap_or_default(),
        checks_off: existing_link.as_ref().is_some_and(|link| link.checks_off),
        allowed_commands: existing_link.as_ref().map(|link| link.allowed_commands.clone()).unwrap_or_default(),
    };
    save_link(&link)?;
    let connector = connectors().into_iter().find(|connector| connector.id == link.connector_id);
    Ok(Connection::from_parts(&link, connector.as_ref()))
}

/// sftp.json `ignore` globs (`**/.git/**`, `.vscode`) as plain names Mirai's ignore list understands.
pub(super) fn sftp_ignore_list(sftp_config: &Option<serde_json::Value>) -> Vec<String> {
    let Some(entries) = sftp_config.as_ref().and_then(|config| config.get("ignore")).and_then(|ignore| ignore.as_array()) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .iter()
        .filter_map(|entry| entry.as_str())
        .map(|entry| entry.replace("**/", "").replace("/**", "").trim_end_matches('/').to_string())
        .filter(|entry| !entry.is_empty() && !entry.contains('*'))
        .collect();
    names.dedup();
    names
}

pub(super) fn read_jsonc(path: &Path) -> Result<serde_json::Value> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_str(&strip_json_comments(&text)).with_context(|| format!("parse {}", path.display()))
}

/// JSONC → JSON: drops // and /* */ comments outside strings, and trailing commas.
pub fn strip_json_comments(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let (mut in_string, mut in_line_comment, mut in_block_comment) = (false, false, false);
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        let next = characters.get(index + 1).copied();
        if in_line_comment {
            if character == '\n' {
                in_line_comment = false;
                output.push(character);
            }
        } else if in_block_comment {
            if character == '*' && next == Some('/') {
                in_block_comment = false;
                index += 1;
            }
        } else if in_string {
            output.push(character);
            if character == '\\' {
                if let Some(escaped) = next {
                    output.push(escaped);
                    index += 1;
                }
            } else if character == '"' {
                in_string = false;
            }
        } else if character == '"' {
            in_string = true;
            output.push(character);
        } else if character == '/' && next == Some('/') {
            in_line_comment = true;
            index += 1;
        } else if character == '/' && next == Some('*') {
            in_block_comment = true;
            index += 1;
        } else {
            output.push(character);
        }
        index += 1;
    }
    remove_trailing_commas(&output)
}

pub(super) fn remove_trailing_commas(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut in_string = false;
    for (index, &character) in characters.iter().enumerate() {
        if character == '"' && (index == 0 || characters[index - 1] != '\\') {
            in_string = !in_string;
        }
        if character == ',' && !in_string {
            let next_visible = characters[index + 1..].iter().find(|next| !next.is_whitespace());
            if matches!(next_visible, Some('}') | Some(']')) {
                continue;
            }
        }
        output.push(character);
    }
    output
}
