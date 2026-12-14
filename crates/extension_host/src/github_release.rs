//! GitHub releases for `latest-github-release` and `github-release-by-tag-name`.

use crate::http::get_github_json;
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub download_url: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub version: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

pub fn latest_release(repo: &str, require_assets: bool, include_pre_release: bool) -> Result<Release> {
    check_repo_name(repo)?;
    let body = get_github_json(&format!("https://api.github.com/repos/{repo}/releases?per_page=30"))?;
    let releases: Vec<Release> = serde_json::from_slice(&body).context("GitHub sent unexpected release data")?;
    pick_latest(releases, require_assets, include_pre_release).context("no matching release found")
}

pub fn release_by_tag(repo: &str, tag: &str) -> Result<Release> {
    check_repo_name(repo)?;
    check_repo_name(tag)?;
    let body = get_github_json(&format!("https://api.github.com/repos/{repo}/releases/tags/{tag}"))?;
    serde_json::from_slice(&body).context("GitHub sent unexpected release data")
}

pub fn pick_latest(releases: Vec<Release>, require_assets: bool, include_pre_release: bool) -> Option<Release> {
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter(|release| include_pre_release || !release.prerelease)
        .find(|release| !require_assets || !release.assets.is_empty())
}

fn check_repo_name(text: &str) -> Result<()> {
    let safe = text.chars().all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '.' | '/' | '+'));
    anyhow::ensure!(safe && !text.is_empty(), "unsafe repository or tag name");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str, prerelease: bool, asset_count: usize) -> Release {
        let assets = (0..asset_count).map(|index| ReleaseAsset { name: format!("a{index}"), download_url: String::new() }).collect();
        Release { version: version.to_string(), prerelease, draft: false, assets }
    }

    #[::core::prelude::v1::test]
    fn skips_pre_releases_and_empty_releases() {
        let releases = vec![release("1.0-rc", true, 2), release("0.9", false, 0), release("0.8", false, 3)];
        assert_eq!(pick_latest(releases.clone(), true, false).unwrap().version, "0.8");
        assert_eq!(pick_latest(releases.clone(), true, true).unwrap().version, "1.0-rc");
        assert_eq!(pick_latest(releases, false, false).unwrap().version, "0.9");
    }

    #[::core::prelude::v1::test]
    fn rejects_unsafe_repo_names() {
        assert!(check_repo_name("zigtools/zls").is_ok());
        assert!(check_repo_name("a/b?x=1").is_err());
    }
}
