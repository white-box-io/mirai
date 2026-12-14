//! What the person answered when a site asked for camera, microphone, location, notifications or the
//! clipboard, remembered per host in `~/.mirai/browser_permissions.json` and applied the next time.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SitePermission {
    Camera,
    Microphone,
    Location,
    Notifications,
    Clipboard,
}

impl SitePermission {
    pub(crate) const ALL: [SitePermission; 5] = [SitePermission::Camera, SitePermission::Microphone, SitePermission::Location, SitePermission::Notifications, SitePermission::Clipboard];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SitePermission::Camera => "Camera",
            SitePermission::Microphone => "Microphone",
            SitePermission::Location => "Location",
            SitePermission::Notifications => "Notifications",
            SitePermission::Clipboard => "Clipboard",
        }
    }

    /// The name saved in the file.
    fn key(self) -> &'static str {
        match self {
            SitePermission::Camera => "camera",
            SitePermission::Microphone => "microphone",
            SitePermission::Location => "location",
            SitePermission::Notifications => "notifications",
            SitePermission::Clipboard => "clipboard",
        }
    }

    /// What the site wants, for the question bar.
    pub(crate) fn wish(self) -> &'static str {
        match self {
            SitePermission::Camera => "use your camera",
            SitePermission::Microphone => "use your microphone",
            SitePermission::Location => "see your location",
            SitePermission::Notifications => "show notifications",
            SitePermission::Clipboard => "read your clipboard",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(crate) enum Decision {
    Allow,
    Block,
}

impl Decision {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Decision::Allow => "Allowed",
            Decision::Block => "Blocked",
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct SitePermissions {
    sites: BTreeMap<String, BTreeMap<String, Decision>>,
}

impl SitePermissions {
    pub(crate) fn decision(&self, host: &str, permission: SitePermission) -> Option<Decision> {
        self.sites.get(host)?.get(permission.key()).copied()
    }

    pub(crate) fn set(&mut self, host: &str, permission: SitePermission, decision: Decision) {
        self.sites.entry(host.to_string()).or_default().insert(permission.key().to_string(), decision);
    }

    pub(crate) fn reset(&mut self, host: &str, permission: SitePermission) {
        if let Some(site) = self.sites.get_mut(host) {
            site.remove(permission.key());
            if site.is_empty() {
                self.sites.remove(host);
            }
        }
    }

    pub(crate) fn reset_site(&mut self, host: &str) {
        self.sites.remove(host);
    }

    /// Every permission with its saved answer (None: the site asks again).
    pub(crate) fn states(&self, host: &str) -> Vec<(SitePermission, Option<Decision>)> {
        SitePermission::ALL.into_iter().map(|permission| (permission, self.decision(host, permission))).collect()
    }
}

static SAVED: LazyLock<Mutex<SitePermissions>> = LazyLock::new(|| Mutex::new(load()));

fn permissions_file() -> PathBuf {
    paths::mirai_dir().join("browser_permissions.json")
}

fn load() -> SitePermissions {
    paths::safe_file::read_or_quarantine(&permissions_file(), |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn save(permissions: &SitePermissions) {
    let Ok(text) = serde_json::to_string_pretty(permissions) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&permissions_file(), text.as_bytes()) {
        eprintln!("could not save site permissions: {error}");
    }
}

/// The site a permission belongs to: the lowercase host of the page address.
pub(crate) fn permission_host(url: &str) -> Option<String> {
    let host = crate::browser_engine::ad_block::host_of(url)?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn change(work: impl FnOnce(&mut SitePermissions)) {
    let Ok(mut saved) = SAVED.lock() else { return };
    work(&mut saved);
    save(&saved);
}

pub(crate) fn saved_decision(host: &str, permission: SitePermission) -> Option<Decision> {
    SAVED.lock().ok()?.decision(host, permission)
}

pub(crate) fn remember(host: &str, permission: SitePermission, decision: Decision) {
    change(|saved| saved.set(host, permission, decision));
}

pub(crate) fn reset(host: &str, permission: SitePermission) {
    change(|saved| saved.reset(host, permission));
}

pub(crate) fn reset_site(host: &str) {
    change(|saved| saved.reset_site(host));
}

pub(crate) fn site_states(host: &str) -> Vec<(SitePermission, Option<Decision>)> {
    SAVED.lock().map(|saved| saved.states(host)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn answers_are_kept_per_site_and_permission() {
        let mut saved = SitePermissions::default();
        saved.set("meet.example.com", SitePermission::Camera, Decision::Allow);
        saved.set("meet.example.com", SitePermission::Microphone, Decision::Block);
        assert_eq!(saved.decision("meet.example.com", SitePermission::Camera), Some(Decision::Allow));
        assert_eq!(saved.decision("meet.example.com", SitePermission::Microphone), Some(Decision::Block));
        assert_eq!(saved.decision("meet.example.com", SitePermission::Location), None);
        assert_eq!(saved.decision("other.com", SitePermission::Camera), None);
    }

    #[::core::prelude::v1::test]
    fn a_new_answer_replaces_the_old_one() {
        let mut saved = SitePermissions::default();
        saved.set("a.com", SitePermission::Location, Decision::Allow);
        saved.set("a.com", SitePermission::Location, Decision::Block);
        assert_eq!(saved.decision("a.com", SitePermission::Location), Some(Decision::Block));
    }

    #[::core::prelude::v1::test]
    fn reset_one_or_all() {
        let mut saved = SitePermissions::default();
        saved.set("a.com", SitePermission::Camera, Decision::Allow);
        saved.set("a.com", SitePermission::Clipboard, Decision::Allow);
        saved.reset("a.com", SitePermission::Camera);
        assert_eq!(saved.decision("a.com", SitePermission::Camera), None);
        assert_eq!(saved.decision("a.com", SitePermission::Clipboard), Some(Decision::Allow));
        saved.reset_site("a.com");
        assert!(saved.states("a.com").iter().all(|(_, decision)| decision.is_none()));
    }

    #[::core::prelude::v1::test]
    fn states_list_every_permission() {
        let mut saved = SitePermissions::default();
        saved.set("a.com", SitePermission::Notifications, Decision::Block);
        let states = saved.states("a.com");
        assert_eq!(states.len(), 5);
        assert!(states.contains(&(SitePermission::Notifications, Some(Decision::Block))));
    }

    #[::core::prelude::v1::test]
    fn answers_survive_json() {
        let mut saved = SitePermissions::default();
        saved.set("a.com", SitePermission::Location, Decision::Allow);
        let text = serde_json::to_string(&saved).unwrap();
        let back: SitePermissions = serde_json::from_str(&text).unwrap();
        assert_eq!(back.decision("a.com", SitePermission::Location), Some(Decision::Allow));
    }

    #[::core::prelude::v1::test]
    fn host_is_lowercase_without_port() {
        assert_eq!(permission_host("https://Meet.Example.com:8443/room").as_deref(), Some("meet.example.com"));
        assert_eq!(permission_host("about:blank"), None);
    }
}
