//! Full-page screenshot: the whole page, not only what shows, saved in Downloads/Mirai.
//! A small dialog then offers Open and Show in folder.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use futures::channel::oneshot;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Value, json};

use super::screenshot_files::{capped_size, screenshot_file_name, screenshot_folder};
use crate::MiraiWindow;
use crate::browser::tools::dev::close_footer;
use crate::window_notices::NoticeExt as _;

const PAGE_SIZE_SCRIPT: &str = "(() => { const root = document.documentElement; const body = document.body || root; return { width: Math.max(root.scrollWidth, body.scrollWidth, root.clientWidth), height: Math.max(root.scrollHeight, body.scrollHeight, root.clientHeight) }; })()";

fn page_size(reply: &Value) -> Option<(u32, u32)> {
    let width = reply.get("width")?.as_f64()? as u32;
    let height = reply.get("height")?.as_f64()? as u32;
    Some(capped_size(width, height))
}

fn capture_params(width: u32, height: u32) -> Value {
    json!({ "format": "png", "fromSurface": true, "captureBeyondViewport": true, "clip": { "x": 0, "y": 0, "width": width, "height": height, "scale": 1 } })
}

fn save_png(reply: &Value, url: &str) -> Result<PathBuf, String> {
    let encoded = reply.get("data").and_then(Value::as_str).ok_or("the page returned no image")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|error| error.to_string())?;
    let folder = screenshot_folder().ok_or("no Downloads folder found")?;
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let path = folder.join(screenshot_file_name(url, chrono::Local::now().naive_local()));
    std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
    Ok(path)
}

fn open_file(path: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

fn show_in_folder(path: &Path) {
    use std::os::windows::process::CommandExt as _;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"))).spawn();
}

/// "Saved" with Open and Show in folder. Also used by the QR code's Download PNG.
pub(in crate::browser::tools) fn saved_dialog(title: &'static str, path: PathBuf, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let muted = cx.theme().muted_foreground;
        let (open_path, folder_path) = (path.clone(), path.clone());
        let buttons = h_flex()
            .gap_2()
            .child(Button::new("shot-open").label("Open").primary().on_click(move |_, _, _| open_file(&open_path)))
            .child(Button::new("shot-folder").label("Show in folder").outline().on_click(move |_, _, _| show_in_folder(&folder_path)));
        let body = v_flex().gap_3().child(div().text_sm().text_color(muted).child(path.display().to_string())).child(buttons);
        dialog.title(title).w(px(520.)).child(body).footer(close_footer())
    });
}

impl MiraiWindow {
    pub(crate) fn browser_tool_screenshot(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(engine), Some(url)) = (self.tool_engine(id), self.browsers.get(&id).map(|browser| browser.url.clone())) else { return };
        self.hub.read_notice("Taking the full-page screenshot...".to_string());
        let (size_sender, size_receiver) = oneshot::channel();
        engine.evaluate(PAGE_SIZE_SCRIPT, move |reply| {
            let _ = size_sender.send(reply);
        });
        cx.spawn_in(window, async move |this, cx| {
            let size = size_receiver.await.ok().and_then(Result::ok).and_then(|reply| page_size(&reply));
            let Some((width, height)) = size else {
                let _ = this.update(cx, |this, _| this.hub.read_notice("Screenshot failed: could not measure the page".to_string()));
                return;
            };
            let (shot_sender, shot_receiver) = oneshot::channel();
            let _ = this.update(cx, |_, _| {
                engine.devtools_call("Page.captureScreenshot", capture_params(width, height), move |reply| {
                    let _ = shot_sender.send(reply);
                });
            });
            let reply = shot_receiver.await.unwrap_or_else(|_| Err("the browser closed".to_string()));
            let _ = this.update_in(cx, |this, window, cx| match reply.and_then(|reply| save_png(&reply, &url)) {
                Ok(path) => {
                    this.hub.read_notice("Screenshot saved".to_string());
                    saved_dialog("Screenshot saved", path, window, cx);
                    cx.notify();
                }
                Err(error) => this.hub.read_notice(format!("Screenshot failed: {error}")),
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_page_size_is_read_and_capped() {
        assert_eq!(page_size(&json!({ "width": 1280.0, "height": 5000.0 })), Some((1280, 5000)));
        assert_eq!(page_size(&json!({ "width": 1280.0, "height": 90000.0 })).map(|size| size.1), Some(16000));
        assert_eq!(page_size(&json!({})), None);
    }

    #[::core::prelude::v1::test]
    fn the_capture_goes_beyond_the_viewport() {
        let params = capture_params(1000, 3000);
        assert_eq!(params["captureBeyondViewport"], true);
        assert_eq!(params["clip"]["height"], 3000);
    }
}
