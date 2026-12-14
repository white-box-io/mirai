//! Reads the `Bookmarks` JSON file that Chrome and Edge keep in their profile folder.

use std::path::PathBuf;

use serde_json::Value;

use super::bookmark_html::TreeBuilder;
use super::bookmark_tree::Bookmark;

pub(crate) const CHROME_NAME: &str = "Chrome";
pub(crate) const EDGE_NAME: &str = "Edge";

pub(crate) fn browser_bookmarks_file(browser: &str) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let profile = match browser {
        CHROME_NAME => local.join("Google").join("Chrome"),
        EDGE_NAME => local.join("Microsoft").join("Edge"),
        _ => return None,
    };
    Some(profile.join("User Data").join("Default").join("Bookmarks"))
}

pub(crate) fn browser_has_bookmarks(browser: &str) -> bool {
    browser_bookmarks_file(browser).is_some_and(|file| file.is_file())
}

pub(super) fn parse_chrome_json(text: &str) -> Result<Vec<Bookmark>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("not a bookmarks file: {error}"))?;
    let roots = root.get("roots").ok_or("not a bookmarks file: no roots")?;
    let mut builder = TreeBuilder::default();
    if let Some(bar) = roots.get("bookmark_bar") {
        add_children(&mut builder, bar, None);
    }
    for (key, name) in [("other", "Other bookmarks"), ("synced", "Mobile bookmarks")] {
        if let Some(node) = roots.get(key) {
            add_children(&mut builder, node, Some(name));
        }
    }
    Ok(builder.entries)
}

fn add_children(builder: &mut TreeBuilder, folder: &Value, container: Option<&str>) {
    let Some(children) = folder.get("children").and_then(Value::as_array) else { return };
    for child in children {
        let name = child.get("name").and_then(Value::as_str).unwrap_or_default();
        match child.get("type").and_then(Value::as_str) {
            Some("url") => builder.add_page(container, child.get("url").and_then(Value::as_str).unwrap_or_default(), name),
            Some("folder") => {
                let inner = container.unwrap_or(name);
                if !inner.trim().is_empty() {
                    builder.ensure_folder(inner);
                }
                add_children(builder, child, (!inner.trim().is_empty()).then_some(inner));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reads_bar_folders_and_other() {
        let json = r#"{"roots":{
            "bookmark_bar":{"children":[
                {"type":"url","name":"A","url":"https://a.com"},
                {"type":"folder","name":"Dev","children":[
                    {"type":"url","name":"D","url":"https://d.com"},
                    {"type":"folder","name":"Deep","children":[{"type":"url","name":"E","url":"https://e.com"}]}]}]},
            "other":{"children":[{"type":"url","name":"O","url":"https://o.com"}]},
            "synced":{"children":[]}}}"#;
        let entries = parse_chrome_json(json).unwrap();
        let titles: Vec<&str> = entries.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "Dev", "Other bookmarks"]);
        assert_eq!(entries[1].children.len(), 2);
        assert!(parse_chrome_json("{}").is_err());
    }
}
