//! Fetches for the Extensions page, all off the UI thread: the selected extension's marketplace facts, README and
//! changelog (an installed extension's from its folder), its folder size, icons, and newer versions of what is
//! installed.

use gpui_kit::*;
use std::path::PathBuf;

use super::ExtensionsView;

impl ExtensionsView {
    pub(super) fn load_detail(&mut self, id: String, cx: &mut Context<Self>) {
        let folder = self.installed(&id).map(|extension| extension.folder.clone());
        let task_id = id.clone();
        cx.spawn(async move |this, cx| {
            let (market, readme, features, size) = cx
                .background_executor()
                .spawn(async move {
                    let market = vscode_ext::details(&task_id).map_err(|error| format!("{error:#}"));
                    let market_ok = market.as_ref().ok();
                    let readme = folder.as_deref().and_then(vscode_ext::local_readme).or_else(|| market_ok.and_then(|details| details.readme_url.clone()).and_then(|url| vscode_ext::fetch_text(&url).ok()));
                    let features = match folder.as_deref() {
                        Some(folder) => vscode_ext::local_features(folder),
                        None => market_ok.and_then(|details| details.manifest_url.clone()).and_then(|url| vscode_ext::remote_features(&url).ok()).unwrap_or_default(),
                    };
                    let size = folder.as_deref().map(vscode_ext::folder_size);
                    (market, readme, features, size)
                })
                .await;
            this.update(cx, |this, cx| {
                let icon = market.as_ref().ok().and_then(|details| details.icon_url.clone().map(|url| (details.id.clone(), url)));
                let Some(detail) = this.selected.as_mut().filter(|detail| detail.id.eq_ignore_ascii_case(&id)) else { return };
                detail.market = Some(market);
                detail.readme = Some(readme.unwrap_or_default());
                detail.features = Some(features);
                detail.size = size;
                if let Some((icon_id, icon_url)) = icon {
                    this.ensure_icon(&icon_id, Some(&icon_url), cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn load_changelog(&mut self, id: String, cx: &mut Context<Self>) {
        let folder = self.installed(&id).map(|extension| extension.folder.clone());
        let url = self.selected.as_ref().and_then(|detail| detail.market.as_ref()).and_then(|market| market.as_ref().ok()).and_then(|details| details.changelog_url.clone());
        cx.spawn(async move |this, cx| {
            let text = cx.background_executor().spawn(async move { folder.as_deref().and_then(vscode_ext::local_changelog).or_else(|| url.and_then(|url| vscode_ext::fetch_text(&url).ok())) }).await;
            this.update(cx, |this, cx| {
                if let Some(detail) = this.selected.as_mut().filter(|detail| detail.id.eq_ignore_ascii_case(&id)) {
                    detail.changelog = Some(text.unwrap_or_else(|| "This extension has no changelog.".to_string()));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The icon of `id`: an installed extension's own file, else Open VSX's, downloaded once to a cache.
    pub(super) fn icon_for(&mut self, id: &str, url: Option<&str>, cx: &mut Context<Self>) -> Option<PathBuf> {
        if let Some(icon) = self.installed(id).and_then(|extension| extension.icon.clone()) {
            return Some(icon);
        }
        self.ensure_icon(id, url, cx);
        self.icons.get(&id.to_lowercase()).cloned().flatten()
    }

    pub(super) fn ensure_icon(&mut self, id: &str, url: Option<&str>, cx: &mut Context<Self>) {
        let key = id.to_lowercase();
        let Some(url) = url.map(str::to_owned) else { return };
        if self.icons.contains_key(&key) {
            return;
        }
        self.icons.insert(key.clone(), None);
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let file = cx.background_executor().spawn(async move { vscode_ext::cached_icon(&id, &url) }).await;
            this.update(cx, |this, cx| {
                this.icons.insert(key, file);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Asks Open VSX for each installed extension's newest version; newer ones show an Update button.
    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        let installed: Vec<(String, String)> = self.vscode.installed.iter().map(|extension| (extension.id.clone(), extension.version.clone())).collect();
        cx.spawn(async move |this, cx| {
            let newer = cx
                .background_executor()
                .spawn(async move {
                    installed
                        .into_iter()
                        .filter_map(|(id, version)| {
                            let (listing, _) = vscode_ext::latest(&id).ok()?;
                            is_newer(&listing.version, &version).then(|| (id.to_lowercase(), listing.version))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            this.update(cx, |this, cx| {
                this.updates = newer.into_iter().collect();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Whether version `candidate` is newer than `current` (dotted numbers; text after a `-` ignored).
pub(super) fn is_newer(candidate: &str, current: &str) -> bool {
    let parts = |version: &str| version.split('-').next().unwrap_or_default().split('.').map(|part| part.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(candidate) > parts(current)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[::core::prelude::v1::test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("2.1.353", "2.1.336"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0-beta", "1.0.0"));
    }
}
