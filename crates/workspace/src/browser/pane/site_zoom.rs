//! Zoom remembered per site (host), saved in `~/.mirai/browser_zoom.json` and applied when a page starts loading.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use super::*;

static SITE_ZOOMS: LazyLock<Mutex<BTreeMap<String, f64>>> = LazyLock::new(|| Mutex::new(load()));

fn zoom_file() -> PathBuf {
    paths::mirai_dir().join("browser_zoom.json")
}

fn load() -> BTreeMap<String, f64> {
    paths::safe_file::read_or_quarantine(&zoom_file(), |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn save(zooms: &BTreeMap<String, f64>) {
    let Ok(text) = serde_json::to_string_pretty(zooms) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&zoom_file(), text.as_bytes()) {
        eprintln!("could not save browser zoom: {error}");
    }
}

/// The site a zoom level belongs to; none for blank, local-file and other host-less pages.
pub(crate) fn zoom_host(url: &str) -> Option<String> {
    let host = crate::browser_engine::ad_block::host_of(url)?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn is_default_zoom(factor: f64) -> bool {
    (factor - 1.0).abs() < 0.01
}

pub(crate) fn saved_zoom(url: &str) -> f64 {
    let Some(host) = zoom_host(url) else { return 1.0 };
    SITE_ZOOMS.lock().ok().and_then(|zooms| zooms.get(&host).copied()).unwrap_or(1.0)
}

fn remember_zoom(url: &str, factor: f64) {
    let Some(host) = zoom_host(url) else { return };
    let Ok(mut zooms) = SITE_ZOOMS.lock() else { return };
    if is_default_zoom(factor) {
        zooms.remove(&host);
    } else {
        zooms.insert(host, factor);
    }
    save(&zooms);
}

/// "125%" for the toolbar, nothing at 100%.
pub(crate) fn zoom_label(factor: f64) -> Option<String> {
    (!is_default_zoom(factor)).then(|| format!("{}%", (factor * 100.).round() as i32))
}

impl MiraiWindow {
    /// Zoom step or reset (`None`) for the tab; the level is saved for the tab's site.
    pub(crate) fn browser_zoom(&mut self, id: u32, change: Option<f64>, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get(&id) else { return };
        let Some(engine) = browser.engine.clone() else { return };
        let factor = change.map_or(1.0, |step| ((engine.zoom() + step) * 10.0).round() / 10.0).clamp(0.25, 5.0);
        engine.set_zoom(factor);
        remember_zoom(&browser.url, factor);
        cx.notify();
    }

    /// Called when a page starts loading: the tab takes the zoom saved for the site it navigates to.
    pub(super) fn apply_site_zoom(&mut self, id: u32, url: &str) {
        let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.clone()) else { return };
        let wanted = saved_zoom(url);
        if (engine.zoom() - wanted).abs() > 0.001 {
            engine.set_zoom(wanted);
        }
    }

    pub(crate) fn browser_zoom_label(&self, id: u32) -> Option<String> {
        let engine = self.browsers.get(&id)?.engine.as_ref()?;
        zoom_label(engine.zoom())
    }
}

#[cfg(test)]
mod tests {
    use super::{zoom_host, zoom_label};

    #[::core::prelude::v1::test]
    fn host_is_lowercase_without_port_or_path() {
        assert_eq!(zoom_host("https://User@News.Example.com:8080/a?b#c").as_deref(), Some("news.example.com"));
        assert_eq!(zoom_host("about:blank"), None);
        assert_eq!(zoom_host(""), None);
    }

    #[::core::prelude::v1::test]
    fn label_only_when_not_default() {
        assert_eq!(zoom_label(1.0), None);
        assert_eq!(zoom_label(1.25).as_deref(), Some("125%"));
        assert_eq!(zoom_label(0.5).as_deref(), Some("50%"));
    }
}
