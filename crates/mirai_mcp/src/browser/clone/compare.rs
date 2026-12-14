//! `browser_compare`: opens the original and the clone at the same width, saves both screenshots and a diff
//! picture (changed pixels red), and lists the differing regions and design token differences.

use std::path::Path;

use serde_json::{Value, json};

use super::page_script::open_page;
use super::pixel_diff::{diff_pngs, encode_png, regions_json};
use super::shots::{capture_full_page, restore_width, set_width};
use super::tokens::read_tokens;
use super::tokens_diff::compare_tokens;
use crate::browser::text_of;

const DEFAULT_WIDTH: u64 = 1280;

struct PageLook {
    png: Vec<u8>,
    tokens: Value,
}

async fn look_at(url: &str, width: u32) -> Result<PageLook, String> {
    open_page(url).await?;
    set_width(width).await?;
    let png = capture_full_page().await?;
    let tokens = read_tokens().await?;
    Ok(PageLook { png, tokens })
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

async fn compare(arguments: &Value) -> Result<Value, String> {
    let need = |key: &str| text_of(arguments, key).filter(|value| !value.trim().is_empty()).ok_or_else(|| format!("{key} is required"));
    let original_url = need("original_url")?;
    let clone_url = need("clone_url")?;
    let folder = Path::new(need("dir")?.trim()).to_path_buf();
    let width = arguments.get("width").and_then(Value::as_u64).unwrap_or(DEFAULT_WIDTH).clamp(200, 4000) as u32;
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;

    let original = look_at(&original_url, width).await?;
    let clone = look_at(&clone_url, width).await?;
    let report = diff_pngs(&original.png, &clone.png)?;
    write_file(&folder.join("original.png"), &original.png)?;
    write_file(&folder.join("clone.png"), &clone.png)?;
    write_file(&folder.join("diff.png"), &encode_png(&report.diff_image)?)?;
    Ok(json!({
        "width": width,
        "canvas": { "width": report.width, "height": report.height },
        "differing_pixels": report.changed_pixels,
        "differing_percent": (report.percent * 100.0).round() / 100.0,
        "largest_regions": regions_json(&report),
        "token_differences": compare_tokens(&original.tokens, &clone.tokens),
        "files": {
            "original": folder.join("original.png").display().to_string(),
            "clone": folder.join("clone.png").display().to_string(),
            "diff": folder.join("diff.png").display().to_string(),
        },
    }))
}

pub(super) async fn run(arguments: &Value) -> Value {
    let answer = compare(arguments).await;
    restore_width().await;
    answer.unwrap_or_else(|error| json!({ "error": error }))
}
