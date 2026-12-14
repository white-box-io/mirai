//! `browser_responsive_shots`: a full-page screenshot of the open page at each width. Also the width and
//! full-page helpers `browser_compare` uses.

use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};

use super::page_script::{devtools_call, eval_expression};
use crate::browser::text_of;

const DEFAULT_WIDTHS: [u32; 3] = [390, 820, 1280];
const MAX_WIDTHS: usize = 8;
const MIN_WIDTH: u32 = 200;
const MAX_WIDTH: u32 = 4000;
const VIEWPORT_HEIGHT: u32 = 900;
const MAX_PAGE_HEIGHT: u64 = 16000;
const SETTLE_TIME: Duration = Duration::from_millis(700);

pub(super) async fn set_width(width: u32) -> Result<(), String> {
    let params = json!({ "width": width, "height": VIEWPORT_HEIGHT, "deviceScaleFactor": 1, "mobile": false });
    devtools_call("Emulation.setDeviceMetricsOverride", params).await?;
    tokio::time::sleep(SETTLE_TIME).await;
    Ok(())
}

/// Removes the width override, so the pane shows the page at its own size again.
pub(super) async fn restore_width() {
    let _ = devtools_call("Emulation.clearDeviceMetricsOverride", json!({})).await;
}

pub(super) async fn capture_full_page() -> Result<Vec<u8>, String> {
    let size = eval_expression("({ width: Math.max(document.documentElement.scrollWidth, innerWidth), height: document.documentElement.scrollHeight })").await?;
    let width = size["width"].as_u64().unwrap_or(1).max(1);
    let height = size["height"].as_u64().unwrap_or(1).clamp(1, MAX_PAGE_HEIGHT);
    let params = json!({ "format": "png", "fromSurface": true, "captureBeyondViewport": true, "clip": { "x": 0, "y": 0, "width": width, "height": height, "scale": 1 } });
    let reply = devtools_call("Page.captureScreenshot", params).await?;
    let encoded = reply.get("data").and_then(Value::as_str).ok_or("the page returned no image")?;
    base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|error| error.to_string())
}

fn widths_of(arguments: &Value) -> Vec<u32> {
    let given: Vec<u32> = arguments.get("widths").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_u64).map(|width| width as u32).collect()).unwrap_or_default();
    let widths = if given.is_empty() { DEFAULT_WIDTHS.to_vec() } else { given };
    widths.into_iter().map(|width| width.clamp(MIN_WIDTH, MAX_WIDTH)).take(MAX_WIDTHS).collect()
}

async fn shoot_at(width: u32, folder: &Path) -> Result<Value, String> {
    set_width(width).await?;
    let png = capture_full_page().await?;
    let path = folder.join(format!("{width}.png"));
    std::fs::write(&path, &png).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(json!({ "width": width, "path": path.display().to_string(), "bytes": png.len() }))
}

pub(super) async fn run(arguments: &Value) -> Value {
    let Some(dir) = text_of(arguments, "dir").filter(|dir| !dir.trim().is_empty()) else {
        return json!({ "error": "dir is required" });
    };
    let folder = Path::new(dir.trim());
    if let Err(error) = std::fs::create_dir_all(folder) {
        return json!({ "error": format!("cannot create {}: {error}", folder.display()) });
    }
    let mut shots = Vec::new();
    let mut failures = Vec::new();
    for width in widths_of(arguments) {
        match shoot_at(width, folder).await {
            Ok(shot) => shots.push(shot),
            Err(error) => failures.push(json!({ "width": width, "error": error })),
        }
    }
    restore_width().await;
    json!({ "dir": folder.display().to_string(), "shots": shots, "failed": failures, "note": "the pane is back at its own width" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn uses_default_widths_when_none_given() {
        assert_eq!(widths_of(&json!({})), vec![390, 820, 1280]);
    }

    #[::core::prelude::v1::test]
    fn clamps_and_limits_given_widths() {
        assert_eq!(widths_of(&json!({ "widths": [10, 99999, 600] })), vec![200, 4000, 600]);
        assert_eq!(widths_of(&json!({ "widths": [300, 300, 300, 300, 300, 300, 300, 300, 300, 300] })).len(), 8);
    }
}
