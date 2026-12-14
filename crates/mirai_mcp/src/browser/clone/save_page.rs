//! `browser_save_page`: the page's final HTML plus every stylesheet, script, image and font it uses, saved for
//! offline use with all addresses rewritten to relative paths. Files are fetched by the page itself.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

use base64::Engine as _;
use serde_json::{Value, json};

use super::asset_names::{is_css, local_name};
use super::page_script::run_script;
use super::rewrite::{css_references, resolve_url, rewrite_css, rewrite_html};
use crate::browser::text_of;

const COLLECT_ASSETS_JS: &str = include_str!("scripts/collect_assets.js");
const FETCH_ASSETS_JS: &str = include_str!("scripts/fetch_assets.js");
const FETCH_BATCH_SIZE: usize = 4;
const MAX_ASSETS: usize = 1500;
const MAX_SKIPPED_LISTED: usize = 100;

struct SavedAsset {
    source_url: String,
    name: String,
    bytes: Vec<u8>,
    is_css: bool,
}

#[derive(Default)]
struct Collector {
    queue: VecDeque<String>,
    seen: HashSet<String>,
    assets: Vec<SavedAsset>,
    skipped: Vec<Value>,
}

impl Collector {
    fn enqueue(&mut self, address: String) {
        if self.seen.insert(address.clone()) {
            self.queue.push_back(address);
        }
    }

    fn next_batch(&mut self) -> Vec<String> {
        let room = MAX_ASSETS.saturating_sub(self.assets.len() + self.skipped.len());
        let size = FETCH_BATCH_SIZE.min(self.queue.len()).min(room);
        self.queue.drain(..size).collect()
    }

    fn skip(&mut self, url: &str, reason: &str) {
        self.skipped.push(json!({ "url": url, "reason": reason }));
    }

    fn accept(&mut self, result: &Value) {
        let url = result.get("url").and_then(Value::as_str).unwrap_or_default().to_string();
        if result.get("ok").and_then(Value::as_bool) != Some(true) {
            let reason = result.get("error").and_then(Value::as_str).unwrap_or("download failed").to_string();
            return self.skip(&url, &reason);
        }
        let encoded = result.get("base64").and_then(Value::as_str).unwrap_or_default();
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
            return self.skip(&url, "the file could not be decoded");
        };
        let content_type = result.get("contentType").and_then(Value::as_str).unwrap_or_default();
        let css = is_css(&url, content_type);
        if css {
            self.enqueue_css_references(&url, &bytes);
        }
        self.assets.push(SavedAsset { name: local_name(&url, content_type), source_url: url, bytes, is_css: css });
    }

    fn enqueue_css_references(&mut self, css_url: &str, css_bytes: &[u8]) {
        let css = String::from_utf8_lossy(css_bytes);
        for reference in css_references(&css) {
            if let Some(address) = resolve_url(css_url, &reference.reference) {
                self.enqueue(address);
            }
        }
    }

    fn local_names(&self) -> HashMap<String, String> {
        self.assets.iter().map(|asset| (asset.source_url.clone(), asset.name.clone())).collect()
    }
}

async fn download_all(collector: &mut Collector) -> Result<(), String> {
    loop {
        let batch = collector.next_batch();
        if batch.is_empty() {
            break;
        }
        let results = run_script(FETCH_ASSETS_JS, &json!({ "urls": batch })).await?;
        for result in results.as_array().map(Vec::as_slice).unwrap_or_default() {
            collector.accept(result);
        }
    }
    let left_behind: Vec<String> = collector.queue.drain(..).collect();
    for url in left_behind {
        collector.skip(&url, "over the 1500 file limit");
    }
    Ok(())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn write_assets(assets_dir: &Path, collector: &Collector) -> Result<usize, String> {
    let names = collector.local_names();
    let mut total_bytes = 0;
    for asset in &collector.assets {
        let bytes = if asset.is_css { rewrite_css(&String::from_utf8_lossy(&asset.bytes), &asset.source_url, &names, "").into_bytes() } else { asset.bytes.clone() };
        total_bytes += bytes.len();
        write_file(&assets_dir.join(&asset.name), &bytes)?;
    }
    Ok(total_bytes)
}

/// Saves the open page into `dir` (index.html and assets/). Returns the summary the tool answers with.
pub(super) async fn save_current_page(dir: &Path) -> Result<Value, String> {
    let page = run_script(COLLECT_ASSETS_JS, &json!({})).await?;
    let html = page.get("html").and_then(Value::as_str).unwrap_or_default();
    let page_url = page.get("url").and_then(Value::as_str).unwrap_or_default();
    let mut collector = Collector::default();
    for address in page.get("assets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().iter().filter_map(Value::as_str) {
        collector.enqueue(address.to_string());
    }
    download_all(&mut collector).await?;

    let assets_dir = dir.join("assets");
    std::fs::create_dir_all(&assets_dir).map_err(|error| format!("cannot create {}: {error}", assets_dir.display()))?;
    let asset_bytes = write_assets(&assets_dir, &collector)?;
    let rewritten_html = rewrite_html(html, &collector.local_names(), "assets/");
    let index_path = dir.join("index.html");
    write_file(&index_path, rewritten_html.as_bytes())?;

    let skipped_count = collector.skipped.len();
    collector.skipped.truncate(MAX_SKIPPED_LISTED);
    Ok(json!({
        "url": page_url,
        "dir": dir.display().to_string(),
        "index": index_path.display().to_string(),
        "files": collector.assets.len() + 1,
        "bytes": asset_bytes + rewritten_html.len(),
        "skipped_count": skipped_count,
        "skipped": collector.skipped,
    }))
}

pub(super) async fn run(arguments: &Value) -> Value {
    let Some(dir) = text_of(arguments, "dir").filter(|dir| !dir.trim().is_empty()) else {
        return json!({ "error": "dir is required" });
    };
    match save_current_page(Path::new(dir.trim())).await {
        Ok(summary) => summary,
        Err(error) => json!({ "error": error }),
    }
}
