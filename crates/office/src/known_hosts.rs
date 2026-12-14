//! `~/.mirai/known_hosts`: one line per server, `host:port fingerprint`. First sight is accepted and remembered;
//! a changed fingerprint is refused.

use anyhow::{Result, bail};
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum HostKeyVerdict {
    New,
    Matches,
    Changed,
}

fn known_hosts_file() -> PathBuf {
    paths::mirai_dir().join("known_hosts")
}

pub fn judge(file_text: &str, host_id: &str, fingerprint: &str) -> HostKeyVerdict {
    let saved = file_text.lines().filter_map(|line| line.split_once(' ')).find(|(saved_host, _)| *saved_host == host_id);
    match saved {
        None => HostKeyVerdict::New,
        Some((_, saved_fingerprint)) if saved_fingerprint.trim() == fingerprint => HostKeyVerdict::Matches,
        Some(_) => HostKeyVerdict::Changed,
    }
}

pub fn fingerprint_hex(hash: &[u8]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Accepts a new host (and saves it); refuses a host whose fingerprint changed.
pub fn verify_and_remember(host: &str, port: u16, fingerprint: &str) -> Result<()> {
    let host_id = format!("{host}:{port}");
    let file_text = std::fs::read_to_string(known_hosts_file()).unwrap_or_default();
    match judge(&file_text, &host_id, fingerprint) {
        HostKeyVerdict::Matches => Ok(()),
        HostKeyVerdict::Changed => bail!("the host key of {host_id} changed (possible attack, or the server was reinstalled). Remove its line from ~/.mirai/known_hosts if you trust the change."),
        HostKeyVerdict::New => {
            std::fs::create_dir_all(paths::mirai_dir())?;
            std::fs::write(known_hosts_file(), format!("{file_text}{host_id} {fingerprint}\n"))?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_match_and_changed() {
        let file_text = "a.example:22 aa11\nb.example:22 bb22\n";
        assert_eq!(judge(file_text, "c.example:22", "cc33"), HostKeyVerdict::New);
        assert_eq!(judge(file_text, "b.example:22", "bb22"), HostKeyVerdict::Matches);
        assert_eq!(judge(file_text, "b.example:22", "ff00"), HostKeyVerdict::Changed);
        assert_eq!(judge("", "a.example:22", "aa11"), HostKeyVerdict::New);
    }

    #[test]
    fn fingerprint_is_lower_hex() {
        assert_eq!(fingerprint_hex(&[0, 15, 255]), "000fff");
    }
}
