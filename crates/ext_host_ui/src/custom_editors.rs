//! Custom editors (`contributes.customEditors`, `window.registerCustomEditorProvider`): an extension draws a file in a
//! webview, such as a visual flow designer. Opening one makes a webview panel tab, as `$createWebviewPanel` does, and
//! asks the extension to fill it (mainThreadCustomEditors.ts: `$createCustomDocument`, then `$resolveCustomEditor`).
//! `vscode.openWith(uri, viewType)` opens them; files still open in Mirai's own editor by default.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::app_host::Linked;
use vscode_exthost::docs::uri::DocUri;
use vscode_exthost::rpc::Reply;
use vscode_exthost::session::CallResult;

use crate::webviews::{Slot, SlotKind};
use crate::{ExtHost, ExtHostEvent};

static NEXT_EDITOR: AtomicU64 = AtomicU64::new(1);
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(30);
/// The extension may open its document slowly (parsing a big file).
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(120);

/// A custom editor an extension contributes.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomEditorChoice {
    pub view_type: String,
    pub display_name: String,
    /// `priority: "default"` (or none): VS Code opens matching files in it unless the user picks otherwise.
    pub is_default: bool,
}

/// `filenamePattern` of a custom editor selector against a file name or path (`*`, `**`, `?` and `{a,b}`).
pub fn pattern_matches(pattern: &str, path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let target = if pattern.contains('/') { text } else { name };
    expand_braces(pattern).iter().any(|pattern| glob(pattern.as_bytes(), target.to_lowercase().as_bytes()))
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let lower = pattern.to_lowercase();
    let (Some(open), Some(close)) = (lower.find('{'), lower.find('}')) else { return vec![lower] };
    if close < open {
        return vec![lower];
    }
    lower[open + 1..close].split(',').flat_map(|choice| expand_braces(&format!("{}{choice}{}", &lower[..open], &lower[close + 1..]))).collect()
}

fn glob(pattern: &[u8], text: &[u8]) -> bool {
    match (pattern.first(), text.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            let rest = if pattern.get(1) == Some(&b'*') { &pattern[2..] } else { &pattern[1..] };
            let deep = pattern.get(1) == Some(&b'*');
            (0..=text.len()).any(|skip| (deep || !text[..skip].contains(&b'/')) && glob(rest.strip_prefix(b"/").filter(|_| deep && skip == 0).unwrap_or(rest), &text[skip..]))
        }
        (Some(b'?'), Some(c)) if *c != b'/' => glob(&pattern[1..], &text[1..]),
        (Some(p), Some(c)) if p == c => glob(&pattern[1..], &text[1..]),
        _ => false,
    }
}

impl ExtHost {
    /// The custom editors installed extensions contribute for `path`.
    pub fn custom_editors_for(&self, path: &Path) -> Vec<CustomEditorChoice> {
        let mut choices = Vec::new();
        for extension in &self.extensions {
            for editor in extension.description["contributes"]["customEditors"].as_array().into_iter().flatten() {
                let matches = editor["selector"].as_array().into_iter().flatten().filter_map(|selector| selector["filenamePattern"].as_str()).any(|pattern| pattern_matches(pattern, path));
                let Some(view_type) = editor["viewType"].as_str().filter(|_| matches) else { continue };
                let display_name = editor["displayName"].as_str().unwrap_or(view_type).to_owned();
                choices.push(CustomEditorChoice { view_type: view_type.to_owned(), display_name, is_default: editor["priority"].as_str().is_none_or(|priority| priority == "default") });
            }
        }
        choices
    }

    /// Whether an extension contributes or registered the custom editor `view_type`.
    pub fn knows_custom_editor(&self, view_type: &str) -> bool {
        let contributed = self.extensions.iter().any(|extension| extension.description["contributes"]["customEditors"].as_array().is_some_and(|editors| editors.iter().any(|editor| editor["viewType"] == view_type)));
        contributed || self.link().is_some_and(|linked| linked.shared.lock().unwrap().services.custom_editors.contains_key(view_type))
    }

    /// `vscode.openWith(uri, viewType)` for a file and a custom editor; false when it is not one.
    pub(crate) fn open_with_custom_editor(&mut self, uri: &Value, view_type: &Value, cx: &mut Context<Self>) -> bool {
        let (Some(path), Some(view_type)) = (crate::commands::file_path(uri), view_type.as_str()) else { return false };
        self.open_custom_editor(&path, view_type, cx)
    }

    /// Opens `path` in the custom editor `view_type` as a panel tab; false when no extension brings that editor.
    pub fn open_custom_editor(&mut self, path: &Path, view_type: &str, cx: &mut Context<Self>) -> bool {
        let Some(linked) = self.link() else { return false };
        if !self.knows_custom_editor(view_type) {
            return false;
        }
        let extension_id = self
            .extensions
            .iter()
            .find(|extension| extension.description["contributes"]["customEditors"].as_array().is_some_and(|editors| editors.iter().any(|editor| editor["viewType"] == view_type)))
            .map(|extension| extension.id.clone())
            .unwrap_or_default();
        let handle = format!("custom-editor-{}", NEXT_EDITOR.fetch_add(1, Ordering::Relaxed));
        let title = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let slot = Slot {
            handle: handle.clone(),
            kind: SlotKind::Panel { view_type: view_type.to_owned() },
            title: title.clone(),
            description: None,
            extension_id,
            html: String::new(),
            options: json!({}),
            state: Value::Null,
            webview: None,
            queued: Vec::new(),
            visible: true,
            styled_dark: None,
        };
        self.webviews.slots.push(slot);
        cx.emit(ExtHostEvent::OpenPanel(handle.clone()));
        let (uri, view_type) = (vscode_exthost::scan::file_uri(path), view_type.to_owned());
        let file = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let failed = cx.background_executor().spawn(async move { resolve(&linked, &file, &uri, &handle, &view_type, &title).err().map(|error| (handle, error)) }).await;
            if let Some((handle, error)) = failed {
                let _ = this.update(cx, |this, cx| {
                    if let Some(slot) = this.webviews.slot_mut(&handle) {
                        slot.html = failure_page(&error);
                        slot.options = json!({ "enableScripts": false });
                        slot.update_content();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
        true
    }
}

/// Activates the editor's extension, opens its document and has it fill the panel `handle`. Blocks.
fn resolve(linked: &Linked, file: &Path, uri: &Value, handle: &str, view_type: &str, title: &str) -> Result<(), String> {
    call(linked, "ExtHostExtensionService", "$activateByEvent", json!([format!("onCustomEditor:{view_type}"), 0]), ACTIVATION_TIMEOUT)?;
    // The provider registers while its extension activates.
    let deadline = Instant::now() + ACTIVATION_TIMEOUT;
    let provider = loop {
        if let Some(provider) = linked.shared.lock().unwrap().services.custom_editors.get(view_type).cloned() {
            break provider;
        }
        if Instant::now() > deadline {
            return Err(format!("The extension did not register the editor {view_type}."));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // `undefined`, as the wire writes it.
    let undefined = json!({ "$$ref$$": -1 });
    if provider.text {
        open_text_document(linked, file, uri)?;
    } else {
        call(linked, "ExtHostCustomEditors", "$createCustomDocument", json!([uri, view_type, undefined, undefined]), RESOLVE_TIMEOUT)?;
    }
    let init = json!({ "title": title, "contentOptions": {}, "options": provider.options, "active": true });
    call(linked, "ExtHostCustomEditors", "$resolveCustomEditor", json!([uri, handle, view_type, init, 1]), RESOLVE_TIMEOUT)?;
    Ok(())
}

/// A text custom editor works on the host's copy of the file's text: put it there unless the editor already did.
fn open_text_document(linked: &Linked, file: &Path, uri: &Value) -> Result<(), String> {
    let doc = DocUri { scheme: "file".into(), authority: uri["authority"].as_str().unwrap_or_default().to_owned(), path: uri["path"].as_str().unwrap_or_default().to_owned() };
    if linked.docs.version_id(&doc.key()).is_some() {
        return Ok(());
    }
    let text = std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let language = match file.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
        "xml" => "xml",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "md" => "markdown",
        "html" | "htm" => "html",
        "svg" => "xml",
        _ => "plaintext",
    }
    .to_owned();
    linked.docs.open(doc, &language, &text, 1, false);
    Ok(())
}

/// A cancellable call (the host adds the token); the failure's message.
fn call(linked: &Linked, proxy: &'static str, method: &'static str, args: Value, timeout: Duration) -> Result<Value, String> {
    let bytes = serde_json::to_vec(&args).map_err(|error| error.to_string())?;
    let (_, answer) = linked.handle.call(proxy, method, bytes, timeout);
    match answer.recv() {
        Ok(CallResult::Ok(Reply::Json(value))) => Ok(value),
        Ok(CallResult::Ok(_)) => Ok(Value::Null),
        Ok(CallResult::Err(error)) => Err(error.as_ref().and_then(|error| error["message"].as_str()).unwrap_or("the extension failed").to_owned()),
        Err(_) => Err("the extension host stopped".to_owned()),
    }
}

/// webview.ts `getWebviewResolvedFailedContent`: a plain line saying why the editor is empty.
fn failure_page(error: &str) -> String {
    let escaped = error.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!("<!DOCTYPE html><html><body style=\"font-family: system-ui, sans-serif; padding: 16px;\">This editor could not open: {escaped}</body></html>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_match_like_vscode() {
        assert!(pattern_matches("*.png", Path::new("/p/img/a.PNG")));
        assert!(pattern_matches("*.{dwl,xml}", Path::new("/p/a.dwl")));
        assert!(pattern_matches("**/src/main/mule/*.xml", Path::new("/p/src/main/mule/flow.xml")));
        assert!(!pattern_matches("**/src/main/mule/*.xml", Path::new("/p/src/test/flow.xml")));
        assert!(!pattern_matches("*.png", Path::new("/p/a.png.txt")));
        assert!(pattern_matches("package.json", Path::new("/p/package.json")));
    }

    #[test]
    fn failures_read_as_text() {
        assert!(failure_page("<x> & y").contains("&lt;x&gt; &amp; y"));
    }
}
