//! `IConfigurationInitData` for `$initializeConfiguration`: the defaults extensions contribute
//! (`contributes.configuration`) and the user's values, both as `IConfigurationModel`s. A cut-down form of rscode's
//! config crate: no language overrides and no settings files yet, just flat `section.key` values.

use serde_json::{Map, Value, json};

use crate::scan::ScannedExtension;

/// configurationRegistry.ts `ConfigurationScope`.
fn scope_number(scope: Option<&str>) -> u8 {
    match scope {
        Some("application") => 1,
        Some("machine") => 2,
        Some("resource") => 4,
        Some("language-overridable") => 5,
        Some("machine-overridable") => 6,
        // "window" and no scope at all.
        _ => 3,
    }
}

/// `IConfigurationModel` JSON of flat `section.key` values: nested `contents` and the flat `keys`.
#[derive(Debug, Default, Clone)]
pub struct Model {
    contents: Map<String, Value>,
    keys: Vec<String>,
}

impl Model {
    pub fn set(&mut self, key: &str, value: Value) {
        if key.starts_with('[') {
            // A language override ("[php]"): not carried yet.
            return;
        }
        let mut parts = key.split('.').peekable();
        let mut node = &mut self.contents;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                node.insert(part.to_owned(), value);
                break;
            }
            let child = node.entry(part.to_owned()).or_insert_with(|| Value::Object(Map::new()));
            if !child.is_object() {
                *child = Value::Object(Map::new());
            }
            node = child.as_object_mut().expect("made an object above");
        }
        if !self.keys.iter().any(|existing| existing == key) {
            self.keys.push(key.to_owned());
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "contents": self.contents, "keys": self.keys, "overrides": [] })
    }
}

/// Every property of an extension's `contributes.configuration`, which is one object or a list of them.
fn properties(description: &Value) -> Vec<(&String, &Value)> {
    let configuration = &description["contributes"]["configuration"];
    let sections: Vec<&Value> = match configuration {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![configuration],
        _ => Vec::new(),
    };
    sections.into_iter().filter_map(|section| section["properties"].as_object()).flat_map(|properties| properties.iter()).collect()
}

/// The defaults model and `configurationScopes` of these extensions.
pub fn defaults(extensions: &[ScannedExtension]) -> (Model, Value) {
    let mut model = Model::default();
    let mut scopes = Vec::new();
    for extension in extensions {
        for (key, property) in properties(&extension.description) {
            let default = property.get("default").cloned().unwrap_or_else(|| type_default(&property["type"]));
            model.set(key, default);
            scopes.push(json!([key, scope_number(property["scope"].as_str())]));
        }
    }
    scopes.push(json!(["launch", 4]));
    scopes.push(json!(["task", 4]));
    (model, Value::Array(scopes))
}

/// configurationRegistry.ts `getDefaultValue`: the empty value of a property's type.
fn type_default(kind: &Value) -> Value {
    let kind = match kind {
        Value::Array(kinds) => kinds.first().and_then(Value::as_str),
        kind => kind.as_str(),
    };
    match kind {
        Some("boolean") => json!(false),
        Some("integer" | "number") => json!(0),
        Some("string") => json!(""),
        Some("array") => json!([]),
        Some("object") => json!({}),
        _ => Value::Null,
    }
}

/// `IConfigurationInitData` with the extensions' defaults and the user's flat `section.key` values.
pub fn init_data(extensions: &[ScannedExtension], user: &Map<String, Value>) -> Value {
    let (defaults, scopes) = defaults(extensions);
    let mut user_model = Model::default();
    for (key, value) in user {
        user_model.set(key, value.clone());
    }
    let empty = Model::default().to_json();
    json!({
        "defaults": defaults.to_json(),
        "policy": empty,
        "application": empty,
        "userLocal": user_model.to_json(),
        "userRemote": empty,
        "workspace": empty,
        "folders": [],
        "configurationScopes": scopes,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;

    fn extension(description: Value) -> ScannedExtension {
        ScannedExtension { id: "p.e".into(), location: PathBuf::new(), description: Arc::new(description) }
    }

    #[test]
    fn dotted_keys_nest() {
        let mut model = Model::default();
        model.set("prettier.tabWidth", json!(4));
        model.set("prettier.semi", json!(false));
        model.set("[php]", json!({}));
        assert_eq!(model.to_json(), json!({ "contents": { "prettier": { "tabWidth": 4, "semi": false } }, "keys": ["prettier.tabWidth", "prettier.semi"], "overrides": [] }));
    }

    #[test]
    fn defaults_come_from_one_or_many_sections() {
        let one = extension(json!({ "contributes": { "configuration": { "properties": { "a.b": { "type": "boolean", "default": true, "scope": "resource" } } } } }));
        let many = extension(json!({ "contributes": { "configuration": [ { "properties": { "c.d": { "type": "string" } } } ] } }));
        let (model, scopes) = defaults(&[one, many]);
        assert_eq!(model.to_json()["contents"], json!({ "a": { "b": true }, "c": { "d": "" } }));
        assert_eq!(scopes, json!([["a.b", 4], ["c.d", 3], ["launch", 4], ["task", 4]]));
    }
}
