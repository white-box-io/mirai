//! Install Microsoft's standalone DAP server from the js-debug GitHub release.
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::path::{Path, PathBuf};
use crate::{debug_adapters::{AdapterInfo, JS_DEBUG_ID}, http::get_bytes_with_headers, tar_reader};

const ROOT: &str = "https://api.github.com/repos/microsoft/vscode-js-debug";

pub fn ensure_js_debug_dap() -> Result<AdapterInfo> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).context("could not find your home folder")?;
    ensure_at(&PathBuf::from(home).join(".mirai/debug-adapters/js-debug"), || {
        let headers = [("User-Agent", "Mirai"), ("Accept", "application/vnd.github+json")];
        let data = get_bytes_with_headers(&format!("{ROOT}/releases/latest"), &[], &headers)?;
        let release: Value = serde_json::from_slice(&data).context("GitHub sent invalid release JSON")?;
        let tag = release.get("tag_name").and_then(Value::as_str).context("release has no tag_name")?;
        let version = tag.strip_prefix('v').unwrap_or(tag);
        let assets = release.get("assets").and_then(Value::as_array).context("release has no assets")?;
        let asset = assets.iter().find(|a| a.get("name").and_then(Value::as_str).is_some_and(|n| n == format!("js-debug-dap-v{version}.tar.gz"))).context("release has no js-debug DAP tarball")?;
        let url = asset.get("browser_download_url").and_then(Value::as_str).context("release asset has no download URL")?;
        if !url.starts_with("https://") { bail!("GitHub asset URL is not HTTPS"); }
        let gz = get_bytes_with_headers(url, &[], &headers)?;
        Ok((version.to_string(), gz))
    })
}

fn ensure_at(root: &Path, download: impl FnOnce() -> Result<(String, Vec<u8>)>) -> Result<AdapterInfo> {
    std::fs::create_dir_all(root)?;
    if let Some((version, program)) = newest(root) { return Ok(info(version, program)); }
    let (version, gz) = download()?;
    if version.is_empty() || version.contains(['/', '\\']) || version == "." || version == ".." { bail!("invalid js-debug version"); }
    let partial = root.join(format!("{version}.partial")); let target = root.join(&version);
    std::fs::remove_dir_all(&partial).ok(); std::fs::create_dir_all(&partial)?;
    let result = (|| -> Result<PathBuf> {
        use std::io::Read;
        let mut decoder = flate2::read::GzDecoder::new(gz.as_slice()); let mut tar = Vec::new(); decoder.read_to_end(&mut tar).context("decompressing js-debug tarball")?;
        tar_reader::unpack(&tar, &partial)?;
        let program = partial.join("js-debug/src/dapDebugServer.js");
        if !program.is_file() { bail!("archive has no js-debug/src/dapDebugServer.js"); }
        Ok(program)
    })();
    let program = match result { Ok(p) => p, Err(e) => { std::fs::remove_dir_all(&partial).ok(); return Err(e); } };
    std::fs::remove_dir_all(&target).ok(); std::fs::rename(&partial, &target).with_context(|| format!("installing js-debug {version}"))?;
    Ok(info(version, target.join(program.strip_prefix(&partial)?)))
}

fn newest(root: &Path) -> Option<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(root).ok()?.flatten().filter_map(|e| {
        let path=e.path(); let version=e.file_name().to_string_lossy().to_string();
        if version.ends_with(".partial") { return None; }
        let program=path.join("js-debug/src/dapDebugServer.js"); (path.is_dir() && program.is_file()).then_some((version,program))
    }).collect();
    found.sort_by(|a,b| version_cmp(&a.0,&b.0)); found.pop()
}
fn version_cmp(a:&str,b:&str)->std::cmp::Ordering {
    let parts=|s:&str| s.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a).cmp(&parts(b)).then_with(|| a.cmp(b))
}
fn info(_version:String,program:PathBuf)->AdapterInfo { AdapterInfo{id:JS_DEBUG_ID.into(),debug_types:["pwa-node","node","pwa-chrome","chrome","pwa-msedge","msedge"].into_iter().map(str::to_string).collect(),program,runtime:"node".into()} }

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn newest_installed_version_needs_no_network() { let root=std::env::temp_dir().join(format!("mirai-jsdap-{}",std::process::id())); std::fs::remove_dir_all(&root).ok(); for v in ["1.9.0","1.10.0"] { let p=root.join(v).join("js-debug/src"); std::fs::create_dir_all(&p).unwrap(); std::fs::write(p.join("dapDebugServer.js"),b"x").unwrap(); } let got=ensure_at(&root,||panic!("unexpected network")).unwrap(); assert_eq!(got.program,root.join("1.10.0/js-debug/src/dapDebugServer.js")); std::fs::remove_dir_all(root).ok(); }
}
