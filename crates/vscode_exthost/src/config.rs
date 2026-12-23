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

/// Settings VS Code itself contributes that extensions read as a whole section. Windsurf (Codeium) reads
/// `getConfiguration().http.proxy` while it activates and fails when the `http` section is missing.
fn core_defaults() -> Vec<(&'static str, Value)> {
    vec![
        ("http.proxy", json!("")),
        ("http.proxyStrictSSL", json!(true)),
        ("http.proxyKerberosServicePrincipal", json!("")),
        ("http.noProxy", json!([])),
        ("http.proxyAuthorization", Value::Null),
        ("http.proxySupport", json!("override")),
        ("http.systemCertificates", json!(true)),
        ("http.electronFetch", json!(false)),
        ("http.fetchAdditionalSupport", json!(true)),
    ]
}

/// The defaults model and `configurationScopes` of these extensions, over VS Code's own (`core_defaults`).
pub fn defaults(extensions: &[ScannedExtension]) -> (Model, Value) {
    let mut model = Model::default();
    let mut scopes = Vec::new();
    for (key, value) in core_defaults() {
        model.set(key, value);
        scopes.push(json!([key, 1]));
    }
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

/// `config.<section.key>` context keys, as VS Code offers them to `when` clauses: every default, with the user's
/// flat `section.key` values over them.
pub fn context_keys(extensions: &[ScannedExtension], user: &Map<String, Value>) -> std::collections::HashMap<String, Value> {
    let mut keys = std::collections::HashMap::new();
    for (key, value) in core_defaults() {
        keys.insert(format!("config.{key}"), value);
    }
    for extension in extensions {
        for (key, property) in properties(&extension.description) {
            let default = property.get("default").cloned().unwrap_or_else(|| type_default(&property["type"]));
            keys.insert(format!("config.{key}"), default);
        }
    }
    for (key, value) in user {
        if !key.starts_with('[') {
            keys.insert(format!("config.{key}"), value.clone());
        }
    }
    keys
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
        let contents = &model.to_json()["contents"];
        assert_eq!(contents["a"], json!({ "b": true }));
        assert_eq!(contents["c"], json!({ "d": "" }));
        let scopes = scopes.as_array().unwrap();
        let core = core_defaults().len();
        assert_eq!(scopes[core..], [json!(["a.b", 4]), json!(["c.d", 3]), json!(["launch", 4]), json!(["task", 4])]);
    }

    #[test]
    fn config_context_keys_take_the_users_values_over_defaults() {
        let gemini = extension(json!({ "contributes": { "configuration": { "properties": { "geminicodeassist.enable": { "type": "boolean", "default": true }, "g.off": { "type": "boolean" } } } } }));
        let mut user = Map::new();
        user.insert("g.off".into(), json!(true));
        let keys = context_keys(&[gemini], &user);
        assert_eq!(keys["config.geminicodeassist.enable"], json!(true));
        assert_eq!(keys["config.g.off"], json!(true));
        assert_eq!(keys["config.http.proxy"], json!(""));
    }

    #[test]
    fn the_http_section_is_always_there() {
        let (model, _) = defaults(&[]);
        assert_eq!(model.to_json()["contents"]["http"]["proxy"], json!(""));
        assert_eq!(model.to_json()["contents"]["http"]["proxyStrictSSL"], json!(true));
    }
}
