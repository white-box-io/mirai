//! MainThreadConfiguration: extensions change their own settings (`getConfiguration().update`). Mirai keeps the
//! values extensions read in `<userData>/User/settings.json` as flat `section.key` entries, and tells the host each
//! change with `$acceptConfigurationChanged`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::scan::ScannedExtension;

pub struct Settings {
    file: PathBuf,
    values: Map<String, Value>,
}

impl Settings {
    /// Loads `<userData>/User/settings.json`; `start` values (Mirai's own) go under it and win.
    pub fn load(user_data: &Path, start: &Map<String, Value>) -> Self {
        let file = user_data.join("User").join("settings.json");
        let mut values = read_settings(&file);
        values.extend(start.iter().map(|(key, value)| (key.clone(), value.clone())));
        Settings { file, values }
    }

    pub fn values(&self) -> &Map<String, Value> {
        &self.values
    }

    /// `$updateConfigurationOption(target, key, value, overrides, scopeToLanguage)`; `None` removes the key.
    /// Answers the arguments of `ExtHostConfiguration.$acceptConfigurationChanged`.
    pub fn update(&mut self, key: &str, value: Option<Value>, extensions: &[ScannedExtension]) -> Vec<Value> {
        match value {
            Some(value) => {
                self.values.insert(key.to_owned(), value);
            }
            None => {
                self.values.remove(key);
            }
        }
        self.save();
        let data = crate::config::init_data(extensions, &self.values);
        vec![data, json!({ "keys": [key], "overrides": [] })]
    }

    fn save(&self) {
        if let Some(parent) = self.file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_vec_pretty(&Value::Object(self.values.clone())) {
            let _ = std::fs::write(&self.file, text);
        }
    }
}

fn read_settings(file: &Path) -> Map<String, Value> {
    let Ok(text) = std::fs::read_to_string(file) else { return Map::new() };
    serde_json::from_str::<Value>(&text).ok().and_then(|value| value.as_object().cloned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_are_saved_and_reported() {
        let folder = std::env::temp_dir().join(format!("mirai-settings-test-{}", std::process::id()));
        let mut settings = Settings::load(&folder, &Map::new());
        let change = settings.update("claudeCode.useTerminal", Some(json!(true)), &[]);
        let again = Settings::load(&folder, &Map::new());
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(again.values()["claudeCode.useTerminal"], json!(true));
        assert_eq!(change[1]["keys"], json!(["claudeCode.useTerminal"]));
        assert_eq!(change[0]["userLocal"]["contents"]["claudeCode"]["useTerminal"], json!(true));
    }
}
