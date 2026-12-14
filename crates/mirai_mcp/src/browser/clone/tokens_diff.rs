//! Differences between the design tokens of two pages (`browser_compare`).

use std::collections::HashSet;

use serde_json::{Value, json};

const CATEGORIES: [(&str, &str); 11] = [
    ("text colors", "/colors/text"),
    ("background colors", "/colors/background"),
    ("border colors", "/colors/border"),
    ("font families", "/fontFamilies"),
    ("font sizes", "/fontSizes"),
    ("font weights", "/fontWeights"),
    ("line heights", "/lineHeights"),
    ("spacing", "/spacing"),
    ("radii", "/radii"),
    ("shadows", "/shadows"),
    ("breakpoints", "/breakpoints"),
];
const MAX_VALUES_LISTED: usize = 15;

fn value_text(value: &Value) -> String {
    value.as_str().map(String::from).unwrap_or_else(|| value.to_string())
}

/// The token values of one category, most used first.
fn values_in(tokens: &Value, pointer: &str) -> Vec<String> {
    let entries = tokens.pointer(pointer).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    entries.iter().filter_map(|entry| entry.get("value")).map(value_text).collect()
}

fn missing_from(values: &[String], other: &HashSet<&String>) -> Vec<String> {
    values.iter().filter(|value| !other.contains(value)).take(MAX_VALUES_LISTED).cloned().collect()
}

pub fn compare_tokens(original: &Value, clone: &Value) -> Vec<Value> {
    let mut differences = Vec::new();
    for (label, pointer) in CATEGORIES {
        let original_values = values_in(original, pointer);
        let clone_values = values_in(clone, pointer);
        let only_in_original = missing_from(&original_values, &clone_values.iter().collect());
        let only_in_clone = missing_from(&clone_values, &original_values.iter().collect());
        if only_in_original.is_empty() && only_in_clone.is_empty() {
            continue;
        }
        differences.push(json!({ "category": label, "only_in_original": only_in_original, "only_in_clone": only_in_clone }));
    }
    differences
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn lists_values_missing_on_each_side() {
        let original = json!({ "colors": { "text": [{ "value": "#111111", "count": 9 }, { "value": "#ffffff", "count": 2 }] }, "spacing": [{ "value": 8, "count": 4 }] });
        let clone = json!({ "colors": { "text": [{ "value": "#111111", "count": 7 }, { "value": "#222222", "count": 3 }] }, "spacing": [{ "value": 8, "count": 1 }] });
        let differences = compare_tokens(&original, &clone);
        assert_eq!(differences.len(), 1);
        assert_eq!(differences[0]["category"], "text colors");
        assert_eq!(differences[0]["only_in_original"], json!(["#ffffff"]));
        assert_eq!(differences[0]["only_in_clone"], json!(["#222222"]));
    }

    #[::core::prelude::v1::test]
    fn same_tokens_give_no_differences() {
        let tokens = json!({ "fontSizes": [{ "value": "16px", "count": 5 }] });
        assert!(compare_tokens(&tokens, &tokens).is_empty());
    }
}
