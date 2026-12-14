//! Sites where the ad blocker is off ("Allow ads on this site"). Saved in `~/.mirai/adblock_allowlist.json`.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

static ALLOWED_HOSTS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(load()));

fn allowlist_file() -> PathBuf {
    paths::mirai_dir().join("adblock_allowlist.json")
}

fn load() -> Vec<String> {
    paths::safe_file::read_or_quarantine(&allowlist_file(), |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn save(hosts: &[String]) {
    let Ok(text) = serde_json::to_string_pretty(hosts) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&allowlist_file(), text.as_bytes()) {
        eprintln!("could not save ad block allowlist: {error}");
    }
}

/// True when `host` is an allowed host or a subdomain of one ("m.example.com" for "example.com").
pub(crate) fn host_is_allowed(allowed: &[String], host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    allowed.iter().any(|allowed_host| host == *allowed_host || host.strip_suffix(allowed_host.as_str()).is_some_and(|front| front.ends_with('.')))
}

pub(crate) fn page_allows_ads(page_url: &str) -> bool {
    let Some(host) = super::ad_block::host_of(page_url) else { return false };
    ALLOWED_HOSTS.lock().is_ok_and(|allowed| host_is_allowed(&allowed, host))
}

pub(crate) fn site_allows_ads(host: &str) -> bool {
    ALLOWED_HOSTS.lock().is_ok_and(|allowed| allowed.iter().any(|allowed_host| allowed_host == &host.to_ascii_lowercase()))
}

/// Adds or removes `host` and saves. Returns true when ads are now allowed there.
pub(crate) fn toggle_site(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let Ok(mut allowed) = ALLOWED_HOSTS.lock() else { return false };
    let now_allowed = !allowed.contains(&host);
    if now_allowed {
        allowed.push(host);
    } else {
        allowed.retain(|allowed_host| *allowed_host != host);
    }
    save(&allowed);
    now_allowed
}

#[cfg(test)]
mod tests {
    use super::host_is_allowed;

    #[::core::prelude::v1::test]
    fn allowlist_matches_host_and_subdomains_only() {
        let allowed = vec!["example.com".to_string()];
        assert!(host_is_allowed(&allowed, "example.com"));
        assert!(host_is_allowed(&allowed, "News.Example.com"));
        assert!(!host_is_allowed(&allowed, "notexample.com"));
        assert!(!host_is_allowed(&allowed, "example.org"));
        assert!(!host_is_allowed(&[], "example.com"));
    }
}
