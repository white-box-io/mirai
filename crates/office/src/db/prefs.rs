//! Database page layout choices: sidebar cards, drawers, pinned tables, shown columns per table.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::templates::write_json_atomic;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelPref {
    pub id: String,
    pub shown: bool,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DbPrefs {
    pub sidebar_open: bool,
    pub drawer_open: bool,
    pub panels: Vec<PanelPref>,
    pub pinned_tables: Vec<String>,
    /// Key `<connection id>/<db>/<table>`; value: the shown columns in order.
    pub table_columns: BTreeMap<String, Vec<String>>,
    pub page_size: usize,
}

fn panel(id: &str, shown: bool, open: bool) -> PanelPref {
    PanelPref { id: id.to_string(), shown, open }
}

impl Default for DbPrefs {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            drawer_open: false,
            panels: vec![
                panel("tables", true, true),
                panel("templates", true, false),
                panel("history", true, false),
                panel("pinned", true, false),
                panel("columns", false, false),
                panel("saved", false, false),
                panel("activity", false, false),
            ],
            pinned_tables: Vec::new(),
            table_columns: BTreeMap::new(),
            page_size: 100,
        }
    }
}

/// Key used in `table_columns`.
pub fn table_key(connection_id: &str, database: &str, table: &str) -> String {
    format!("{connection_id}/{database}/{table}")
}

fn prefs_file() -> std::path::PathBuf {
    paths::mirai_dir().join("db-prefs.json")
}

pub fn load() -> DbPrefs {
    let text = std::fs::read_to_string(prefs_file()).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save(prefs: &DbPrefs) -> Result<()> {
    write_json_atomic(&prefs_file(), prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let prefs = DbPrefs::default();
        assert!(prefs.sidebar_open);
        assert!(!prefs.drawer_open);
        assert_eq!(prefs.page_size, 100);
        let ids: Vec<&str> = prefs.panels.iter().map(|panel| panel.id.as_str()).collect();
        assert_eq!(ids, vec!["tables", "templates", "history", "pinned", "columns", "saved", "activity"]);
        let shown: Vec<bool> = prefs.panels.iter().map(|panel| panel.shown).collect();
        assert_eq!(shown, vec![true, true, true, true, false, false, false]);
        assert!(prefs.panels[0].open);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let prefs: DbPrefs = serde_json::from_str(r#"{"drawer_open": true}"#).unwrap();
        assert!(prefs.drawer_open);
        assert!(prefs.sidebar_open);
        assert_eq!(prefs.page_size, 100);
        assert_eq!(prefs.panels.len(), 7);
    }

    #[test]
    fn table_key_format() {
        assert_eq!(table_key("local", "shop", "users"), "local/shop/users");
    }
}
