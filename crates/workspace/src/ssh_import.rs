//! Reads `~/.ssh/config` into SSH servers (Host / HostName / User / Port / IdentityFile).

use office::Connector;

/// "~/x" becomes "<home>/x"; anything else is unchanged.
pub(crate) fn expand_home(path: &str) -> String {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => paths::home_dir().join(rest).to_string_lossy().into_owned(),
        None => path.to_string(),
    }
}

pub(crate) fn ssh_config_servers(text: &str) -> Vec<Connector> {
    let mut servers: Vec<Connector> = Vec::new();
    let mut current: Option<Connector> = None;
    let finish = |current: &mut Option<Connector>, servers: &mut Vec<Connector>| {
        if let Some(mut server) = current.take() {
            if server.host.is_empty() {
                server.host = server.name.clone();
            }
            servers.push(server);
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (keyword, value) = match line.split_once(|character: char| character.is_whitespace() || character == '=') {
            Some((keyword, value)) => (keyword.to_lowercase(), value.trim().trim_start_matches('=').trim().trim_matches('"').to_string()),
            None => continue,
        };
        if keyword == "host" {
            finish(&mut current, &mut servers);
            let alias = value.split_whitespace().next().unwrap_or_default();
            if !alias.is_empty() && !alias.contains(['*', '?', '!']) {
                current = Some(Connector { name: alias.to_string(), port: 22, protocol: "ssh".into(), ..Default::default() });
            }
            continue;
        }
        let Some(server) = current.as_mut() else { continue };
        match keyword.as_str() {
            "hostname" => server.host = value,
            "user" => server.user = value,
            "port" => server.port = value.parse().unwrap_or(22),
            "identityfile" if server.key_path.is_empty() => server.key_path = expand_home(&value),
            _ => {}
        }
    }
    finish(&mut current, &mut servers);
    servers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hosts_and_skips_wildcards() {
        let text = "Host prod-web\n  HostName 203.0.113.10\n  User deploy\n  Port 2222\nHost *\n  User nobody\n";
        let servers = ssh_config_servers(text);
        assert_eq!(servers.len(), 1);
        assert_eq!((servers[0].host.as_str(), servers[0].user.as_str(), servers[0].port), ("203.0.113.10", "deploy", 2222));
    }
}
