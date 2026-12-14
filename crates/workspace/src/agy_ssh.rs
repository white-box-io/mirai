//! Settings → Accounts → "SSH for Antigravity": Antigravity accounts are their own Windows users, so a leader
//! running as one has no SSH keys. This copies only the keys Mirai's connectors use, plus the `~/.ssh/config`
//! blocks for those keys and `known_hosts`, into each account user's `.ssh`, readable by that user only.
//! Writing into another user's profile needs one admin prompt (`agy-ssh.ps1`).

use anyhow::{Context as _, Result, bail};
use std::path::{Path, PathBuf};

const SCRIPT: &str = include_str!("agy-ssh.ps1");

fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

fn clean(path: &str) -> String {
    path.trim().trim_matches('"').replace('\\', "/").to_lowercase()
}

/// `~/...` and relative paths as full paths under the home folder.
fn expand(path: &str) -> PathBuf {
    let path = path.trim().trim_matches('"');
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => home().join(rest),
        None => PathBuf::from(path),
    }
}

/// Where a key goes inside the account's `.ssh`: same place when it already lives in `~/.ssh`, else `mirai-keys/`.
fn target_relative(key: &Path) -> PathBuf {
    let ssh_folder = home().join(".ssh");
    match key.strip_prefix(&ssh_folder) {
        Ok(inside) => inside.to_path_buf(),
        Err(_) => PathBuf::from("mirai-keys").join(key.file_name().unwrap_or_default()),
    }
}

/// `Host` blocks of an ssh config whose IdentityFile is one of `keys`, with IdentityFile pointing inside `~/.ssh`.
fn matching_blocks(config: &str, keys: &[PathBuf]) -> String {
    let wanted: Vec<String> = keys.iter().map(|key| clean(&key.to_string_lossy())).collect();
    let mut blocks: Vec<Vec<String>> = Vec::new();
    for line in config.lines() {
        if line.trim_start().to_lowercase().starts_with("host ") || blocks.is_empty() {
            blocks.push(Vec::new());
        }
        blocks.last_mut().expect("a block").push(line.to_string());
    }
    let mut kept = String::new();
    for block in blocks {
        let identity = block.iter().find_map(|line| {
            let trimmed = line.trim();
            trimmed.to_lowercase().strip_prefix("identityfile").map(|_| trimmed["identityfile".len()..].trim().to_string())
        });
        let Some(identity) = identity else { continue };
        let key = expand(&identity);
        if !wanted.contains(&clean(&key.to_string_lossy())) {
            continue;
        }
        let relative = target_relative(&key).to_string_lossy().replace('\\', "/");
        for line in block {
            if line.trim().to_lowercase().starts_with("identityfile") {
                kept.push_str(&format!("  IdentityFile ~/.ssh/{relative}\n"));
            } else {
                kept.push_str(&line);
                kept.push('\n');
            }
        }
    }
    kept
}

/// One `Host <connector id>` block per key connector, so `ssh <id>` works even without a matching config entry.
fn connector_blocks(connectors: &[office::Connector]) -> String {
    connectors
        .iter()
        .filter(|connector| !connector.key_path.is_empty() && !connector.host.is_empty())
        .map(|connector| {
            let relative = target_relative(&expand(&connector.key_path)).to_string_lossy().replace('\\', "/");
            format!("Host {}\n  HostName {}\n  User {}\n  Port {}\n  IdentityFile ~/.ssh/{relative}\n\n", connector.id, connector.host, connector.user, connector.port)
        })
        .collect()
}

fn account_users() -> Vec<String> {
    agent::settings::load_agents().unwrap_or_default().into_iter().filter_map(|spec| spec.windows_user).collect()
}

/// Stages the files, then runs the admin script for every Antigravity account user. Blocks until it ends.
pub fn share_with_antigravity_accounts() -> Result<String> {
    let users = account_users();
    if users.is_empty() {
        bail!("no Antigravity accounts found");
    }
    let connectors = office::connection::connectors();
    let mut keys: Vec<PathBuf> = connectors.iter().filter(|connector| !connector.key_path.is_empty()).map(|connector| expand(&connector.key_path)).collect();
    keys.sort();
    keys.dedup();
    keys.retain(|key| key.exists());
    if keys.is_empty() {
        bail!("no connector uses an SSH key that exists on disk");
    }

    let staging = std::env::temp_dir().join(format!("mirai-agy-ssh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let ssh_staging = staging.join("ssh");
    std::fs::create_dir_all(&ssh_staging)?;
    for key in &keys {
        let target = ssh_staging.join(target_relative(key));
        std::fs::create_dir_all(target.parent().context("key folder")?)?;
        std::fs::copy(key, &target).with_context(|| format!("copy {}", key.display()))?;
    }
    let user_config = std::fs::read_to_string(home().join(".ssh/config")).unwrap_or_default();
    let config = format!("# Written by Mirai: only the hosts of Mirai connectors.\n\n{}{}", matching_blocks(&user_config, &keys), connector_blocks(&connectors));
    std::fs::write(ssh_staging.join("config"), config)?;
    if let Ok(known_hosts) = std::fs::read(home().join(".ssh/known_hosts")) {
        std::fs::write(ssh_staging.join("known_hosts"), known_hosts)?;
    }
    let script = staging.join("agy-ssh.ps1");
    std::fs::write(&script, SCRIPT)?;
    let log = staging.join("result.txt");

    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"])
        .arg(format!(
            "Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','\"{}\"','-Source','\"{}\"','-Users','{}','-Log','\"{}\"'",
            script.display(),
            ssh_staging.display(),
            users.join(","),
            log.display()
        ))
        .status()
        .context("start the admin prompt")?;
    let result = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&staging);
    if !status.success() || result.trim().is_empty() {
        bail!("the admin step did not run (prompt declined?)");
    }
    Ok(format!("{} key(s) shared · {}", keys.len(), result.trim().replace('\n', " · ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn keeps_only_blocks_for_wanted_keys() {
        let key = home().join(".ssh/examplerootserver/id_rsa");
        let config = "Host *\n  ServerAliveInterval 60\n\nHost example_root\n  HostName 1.2.3.4\n  User root\n  IdentityFile ~/.ssh/examplerootserver/id_rsa\n\nHost github\n  IdentityFile ~/.ssh/github/id_ed25519\n";
        let kept = matching_blocks(config, &[key]);
        assert!(kept.contains("Host example_root"));
        assert!(kept.contains("IdentityFile ~/.ssh/examplerootserver/id_rsa"));
        assert!(!kept.contains("github"));
        assert!(!kept.contains("Host *"));
    }

    #[::core::prelude::v1::test]
    fn keys_outside_ssh_folder_go_to_mirai_keys() {
        assert_eq!(target_relative(Path::new("D:/keys/server.pem")), PathBuf::from("mirai-keys/server.pem"));
    }
}
