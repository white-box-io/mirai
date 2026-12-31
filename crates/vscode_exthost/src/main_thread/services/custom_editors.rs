//! `MainThreadCustomEditors`: editors extensions draw in a webview for a kind of file (`window.registerCustomEditorProvider`,
//! such as a visual flow designer or an image editor). The providers are kept here; the window opens one in a
//! webview tab (`ext_host_ui::custom_editors`).

use std::collections::{BTreeMap, BTreeSet};

use super::{json_arg, str_arg};
use crate::main_thread::Handled;
use crate::rpc::{Arg, Reply};
use crate::session::Session;

/// One `registerCustomEditorProvider` or `registerCustomTextEditorProvider`.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomEditorProvider {
    pub extension_id: String,
    /// A text editor provider works on the file's text document; a custom one on its own document.
    pub text: bool,
    /// `IWebviewPanelOptions` the provider registered with.
    pub options: serde_json::Value,
}

impl Session {
    pub(super) fn handle_custom_editors(&mut self, _req: u32, method: &str, args: &[Arg]) -> Option<Handled> {
        let empty = Some(Handled::Reply(Reply::Empty));
        match method {
            "$registerTextEditorProvider" | "$registerCustomEditorProvider" => {
                let extension = json_arg(args, 0);
                let extension_id = extension["id"]["value"].as_str().or(extension["id"].as_str()).unwrap_or_default().to_owned();
                let provider = CustomEditorProvider { extension_id, text: method == "$registerTextEditorProvider", options: json_arg(args, 2) };
                let view_type = str_arg(args, 1);
                self.change_services(|services| drop(services.custom_editors.insert(view_type, provider)));
                empty
            }
            "$unregisterEditorProvider" => {
                let view_type = str_arg(args, 0);
                self.change_services(|services| drop(services.custom_editors.remove(&view_type)));
                empty
            }
            // An edit in a custom editor: its document has unsaved changes.
            "$onDidEdit" | "$onContentChange" => {
                let key = document_key(&json_arg(args, 0), &str_arg(args, 1));
                self.change_services(|services| drop(services.custom_editor_dirty.insert(key)));
                empty
            }
            "$onDidChangeCustomTextEditorSelection" | "$onDidChangeCustomEditorOutline" => empty,
            _ => None,
        }
    }
}

/// How a custom document is named among the dirty ones: view type and uri path.
pub fn document_key(uri: &serde_json::Value, view_type: &str) -> String {
    format!("{view_type}|{}|{}", uri["scheme"].as_str().unwrap_or_default(), uri["path"].as_str().unwrap_or_default())
}

/// Kept in `Services`: providers by view type, and custom documents with unsaved edits.
pub type Providers = BTreeMap<String, CustomEditorProvider>;
pub type Dirty = BTreeSet<String>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn documents_are_named_by_view_type_and_path() {
        assert_eq!(document_key(&json!({ "scheme": "file", "path": "/p/flow.xml" }), "mule.flow"), "mule.flow|file|/p/flow.xml");
    }
}
