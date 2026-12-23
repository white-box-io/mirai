//! MainThreadStorage: each extension's `globalState` and `workspaceState`, one JSON value per extension, kept in
//! `<userData>/User/globalStorage/extension-state.json` and `<userData>/User/workspaceStorage/<id>/extension-state.json`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value};

const FILE_NAME: &str = "extension-state.json";

/// Several hosts (one per extension tab) share these files: one writes at a time.
static WRITING: Mutex<()> = Mutex::new(());

/// One storage file, loaded on first use and written after each change.
#[derive(Default)]
struct Store {
    file: Option<PathBuf>,
    values: Option<Map<String, Value>>,
}

impl Store {
    fn new(file: Option<PathBuf>) -> Self {
        Store { file, values: None }
    }

    fn values(&mut self) -> &mut Map<String, Value> {
        if self.values.is_none() {
            let loaded = self.file.as_ref().and_then(|file| std::fs::read(file).ok()).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
            self.values = Some(loaded.and_then(|value| value.as_object().cloned()).unwrap_or_default());
        }
        self.values.as_mut().expect("loaded above")
    }

    /// Forgets the loaded values when the file can be read again.
    fn reload(&mut self) {
        if self.file.as_ref().is_some_and(|file| file.is_file()) {
            self.values = None;
        }
    }

    fn save(&mut self) {
        let Some(file) = self.file.clone() else { return };
        let text = serde_json::to_vec(&Value::Object(self.values().clone())).unwrap_or_default();
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Written beside it, then moved over it, so a crash never leaves half a file.
        let partial = file.with_extension("json.partial");
        if std::fs::write(&partial, text).is_ok() {
            let _ = std::fs::rename(&partial, &file);
        }
    }
}

/// Global and workspace storage of one host session.
#[derive(Default)]
pub struct Storage {
    global: Store,
    workspace: Store,
}

impl Storage {
    /// `user_data` is the host's user data folder; `workspace_id` the window's workspace (none without a project).
    pub fn new(user_data: &Path, workspace_id: Option<&str>) -> Self {
        let global = user_data.join("User").join("globalStorage").join(FILE_NAME);
        let workspace = workspace_id.map(|id| user_data.join("User").join("workspaceStorage").join(id).join(FILE_NAME));
        Storage { global: Store::new(Some(global)), workspace: Store::new(workspace) }
    }

    fn store(&mut self, shared: bool) -> &mut Store {
        if shared { &mut self.global } else { &mut self.workspace }
    }

    /// `$initializeExtensionStorage(shared, extensionId)`: the stored JSON as text, or `None` (undefined).
    pub fn initial_value(&mut self, shared: bool, extension_id: &str) -> Option<String> {
        self.store(shared).values().get(&extension_id.to_lowercase()).map(Value::to_string)
    }

    /// `$setValue(shared, extensionId, value)`.
    pub fn set_value(&mut self, shared: bool, extension_id: &str, value: Value) {
        let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let store = self.store(shared);
        // Read again: another host may have saved its own extension's state since.
        store.reload();
        store.values().insert(extension_id.to_lowercase(), value);
        store.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn two_hosts_keep_each_others_values() {
        let folder = std::env::temp_dir().join(format!("mirai-storage-shared-test-{}", std::process::id()));
        let (mut first, mut second) = (Storage::new(&folder, None), Storage::new(&folder, None));
        first.initial_value(true, "pub.one");
        second.initial_value(true, "pub.two");
        first.set_value(true, "pub.one", json!(1));
        second.set_value(true, "pub.two", json!(2));
        first.set_value(true, "pub.one", json!(3));
        let mut again = Storage::new(&folder, None);
        let values = (again.initial_value(true, "pub.one"), again.initial_value(true, "pub.two"));
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(values, (Some("3".to_string()), Some("2".to_string())));
    }

    #[test]
    fn values_survive_a_new_storage() {
        let folder = std::env::temp_dir().join(format!("mirai-storage-test-{}", std::process::id()));
        let mut storage = Storage::new(&folder, Some("ws1"));
        assert_eq!(storage.initial_value(true, "Pub.Ext"), None);
        storage.set_value(true, "Pub.Ext", json!({ "a": 1 }));
        storage.set_value(false, "pub.ext", json!({ "b": 2 }));
        let mut again = Storage::new(&folder, Some("ws1"));
        let global = again.initial_value(true, "pub.ext");
        let workspace = again.initial_value(false, "PUB.EXT");
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(global.as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(workspace.as_deref(), Some(r#"{"b":2}"#));
    }
}
