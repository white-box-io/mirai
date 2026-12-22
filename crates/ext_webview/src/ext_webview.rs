//! Extension webviews: VS Code's own webview host page (`src/vs/workbench/contrib/webview/browser/pre/index.html`
//! from the extension host bundle) in a WebView2 placed over Mirai's window. The page runs the extension's HTML in
//! its iframe; messages cross as `{ channel, data }` JSON. Ported from rscode's app/src/webview.rs (Apache-2.0).
//!
//! The owner places the webview every frame it shows (`place`) and hides it when its pane goes away (`hide`).

mod bridge;
#[cfg_attr(not(windows), allow(dead_code))]
mod loopback;
mod resources;
pub mod theme;
pub mod uri;
#[cfg(windows)]
mod windows;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use futures::channel::mpsc::UnboundedSender;
use gpui_kit::{Bounds, Pixels, Window};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub use uri::Resource;

/// webview.ts `webviewRootResourceAuthority`.
pub const RESOURCE_AUTHORITY: &str = "vscode-resource.vscode-cdn.net";
/// The host page's site; index.html only checks that the host name starts with the parent origin hash.
pub const HOST_SITE: &str = "vscode-webview.vscode-cdn.net";
/// `window.origin` of the Electron workbench, which index.html hashes into the host name.
const PARENT_ORIGIN: &str = "vscode-file://vscode-app";
pub(crate) const MESSAGE_HANDLER: &str = "vscodeWebviewHost";
/// The `cspSource` extensions put in their pages' Content-Security-Policy.
pub const CSP_SOURCE: &str = "'self' https://*.vscode-cdn.net";

/// What the host page sends: the `FromWebviewMessage` channels of webviewMessages.d.ts (`onmessage`,
/// `did-click-link`, `did-focus`, ...) and `webview-ready` once the page handed over its port.
#[derive(Debug)]
pub struct WebviewEvent {
    pub id: String,
    pub channel: String,
    pub data: Value,
}

/// Whether webviews can show on this machine (the WebView2 runtime is installed).
pub fn supported() -> bool {
    #[cfg(windows)]
    return windows::supported();
    #[cfg(not(windows))]
    false
}

pub struct Webview {
    #[cfg(windows)]
    native: windows::Native,
    resources: Rc<resources::Resources>,
    /// Messages for the host page before it posted `webview-ready`, sent in order once it has.
    pending: Option<Vec<String>>,
}

impl Webview {
    /// A hidden webview over `window` loading the host page. `id` names it in events; `origin` salts its host name
    /// (one per view type); `pre_dir` is the host page's folder; `roots` the folders its resources may load from.
    pub fn new(window: &Window, id: &str, origin: &str, extension_id: &str, pre_dir: PathBuf, roots: Vec<Resource>, events: UnboundedSender<WebviewEvent>) -> Self {
        let resources = Rc::new(resources::Resources { id: id.to_string(), pre_dir, roots: RefCell::new(roots), events });
        #[cfg(windows)]
        let native = windows::Native::new(window, resources.clone(), host_page_url(id, origin, extension_id));
        #[cfg(not(windows))]
        let _ = (window, origin, extension_id);
        Webview {
            #[cfg(windows)]
            native,
            resources,
            pending: Some(Vec::new()),
        }
    }

    /// `webviewElement.ts` `_send`: posts `{ channel, args }` on the host page's port.
    pub fn send(&mut self, channel: &str, data: Value) {
        let script = format!("globalThis.__vscodeWebviewHost.post({}, {})", json!(channel), data);
        match &mut self.pending {
            Some(pending) => pending.push(script),
            None => self.evaluate(&script),
        }
    }

    /// The host page posted `webview-ready`: messages queued before go out now.
    pub fn did_become_ready(&mut self) {
        for script in self.pending.take().unwrap_or_default() {
            self.evaluate(&script);
        }
    }

    /// `webviewElement.ts` `doUpdateContent`: the extension's HTML and its options.
    pub fn set_content(&mut self, html: &str, title: &str, options: &Value, state: &Value) {
        let allow_scripts = options["enableScripts"] == true;
        let allow_forms = options["enableForms"].as_bool().unwrap_or(allow_scripts);
        self.send(
            "content",
            json!({
                "contents": html,
                "title": title,
                "options": { "allowMultipleAPIAcquire": false, "allowScripts": allow_scripts, "allowForms": allow_forms },
                "state": state,
                "cspSource": CSP_SOURCE,
                "confirmBeforeClose": "keyboardOnly",
            }),
        );
    }

    /// An extension's `postMessage`: its JSON text and buffers (base64).
    pub fn post_message(&mut self, message: Value, buffers: Vec<Value>) {
        self.send("message", json!({ "message": message, "buffers": buffers }));
    }

    pub fn set_local_resource_roots(&self, roots: Vec<Resource>) {
        *self.resources.roots.borrow_mut() = roots;
    }

    /// Shows the webview over `bounds`, in window coordinates. Call it each frame the webview's pane paints.
    pub fn place(&self, window: &Window, bounds: Bounds<Pixels>) {
        self.place_under(window, bounds, &[]);
    }

    /// As `place`, with Mirai's popups, menus and tooltips (`covers`, window coordinates) cut out of the webview,
    /// so they show above it.
    pub fn place_under(&self, window: &Window, bounds: Bounds<Pixels>, covers: &[Bounds<Pixels>]) {
        #[cfg(windows)]
        self.native.place(window, bounds, covers);
        #[cfg(not(windows))]
        let _ = (window, bounds, covers);
    }

    pub fn hide(&self) {
        #[cfg(windows)]
        self.native.hide();
    }

    /// Gives the page the keyboard and focuses its content frame.
    pub fn focus(&mut self) {
        #[cfg(windows)]
        self.native.take_keyboard();
        self.send("focus", Value::Null);
    }

    pub fn has_keyboard(&self) -> bool {
        #[cfg(windows)]
        return self.native.has_keyboard();
        #[cfg(not(windows))]
        false
    }

    pub fn release_keyboard(&self) {
        #[cfg(windows)]
        self.native.release_keyboard();
    }

    /// The page's developer tools, for extension authors.
    pub fn open_inspector(&self) {
        #[cfg(windows)]
        self.native.open_inspector();
    }

    fn evaluate(&self, script: &str) {
        #[cfg(windows)]
        self.native.evaluate(script);
        #[cfg(not(windows))]
        let _ = script;
    }
}

/// A UUID-shaped origin that stays the same for a view type of an extension, so its storage stays too.
pub fn stable_origin(view_type: &str, extension_id: &str) -> String {
    let digest = Sha256::digest(format!("{extension_id}/{view_type}").as_bytes());
    let hex: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// base/browser/iframe.ts `parentOriginHash`: SHA-256 of `{"parentOrigin":…,"salt":…}` in base 32, 52 digits.
pub fn parent_origin_hash(parent_origin: &str, salt: &str) -> String {
    let data = json!({ "parentOrigin": parent_origin, "salt": salt }).to_string();
    let digest = Sha256::digest(data.as_bytes());
    let mut digits = Vec::with_capacity(52);
    for index in 0..52 {
        let bit = index * 5;
        let mut value = 0u8;
        for offset in 0..5 {
            let position = bit + offset;
            if position < 256 && digest[31 - position / 8] >> (position % 8) & 1 == 1 {
                value |= 1 << offset;
            }
        }
        digits.push(char::from_digit(value.into(), 32).unwrap());
    }
    digits.iter().rev().collect()
}

fn query_escape(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The host page's URL, with the query webviewElement.ts `_initElement` gives the iframe.
fn host_page_url(id: &str, origin: &str, extension_id: &str) -> String {
    let params = [
        ("id", id),
        ("parentId", "1"),
        ("origin", origin),
        ("swVersion", "1"),
        ("extensionId", extension_id),
        // Not "electron": there the host page blocks Ctrl+C/X/V and waits for the workbench to send `execCommand`
        // back, and a WebView2 page may not run `execCommand('paste')`. As a browser page, copy, cut and paste
        // are native. Undo and redo still come back as `execCommand` (see ext_host_ui render.rs `did-keydown`).
        ("platform", "browser"),
        ("vscode-resource-base-authority", RESOURCE_AUTHORITY),
        ("parentOrigin", PARENT_ORIGIN),
        ("mountId", id),
        ("disableServiceWorker", "true"),
    ];
    let query: Vec<String> = params.iter().map(|(key, value)| format!("{key}={}", query_escape(value))).collect();
    format!("https://{}.{HOST_SITE}/index.html?{}", parent_origin_hash(PARENT_ORIGIN, origin), query.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_page_urls_hash_the_origin() {
        let url = host_page_url("h1", "abc", "pub.ext");
        let host = url.strip_prefix("https://").unwrap().split('/').next().unwrap();
        assert!(host.ends_with(HOST_SITE));
        assert_eq!(host.split('.').next().unwrap().len(), 52);
        assert!(url.contains("extensionId=pub.ext"));
        assert_eq!(stable_origin("v", "e"), stable_origin("v", "e"));
        assert_ne!(stable_origin("v", "e"), stable_origin("w", "e"));
    }
}
