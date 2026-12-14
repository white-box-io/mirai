use office::db_prefs::PanelPref;

/// Every card the sidebar can show: id saved in the prefs, title, Mirai icon.
pub(crate) const PANEL_CATALOG: [(&str, &str, &str); 7] = [
    ("tables", "Tables", "layout"),
    ("templates", "Templates", "book"),
    ("history", "History", "clock"),
    ("pinned", "Pinned tables", "pin"),
    ("columns", "Columns", "code"),
    ("saved", "Saved queries", "file-text"),
    ("activity", "Activity", "compare"),
];

pub(crate) fn default_panels() -> Vec<PanelPref> {
    office::db_prefs::DbPrefs::default().panels
}

pub(crate) fn panel_title(id: &str) -> &'static str {
    PANEL_CATALOG.iter().find(|(panel_id, _, _)| *panel_id == id).map(|(_, title, _)| *title).unwrap_or("Panel")
}

pub(crate) fn panel_icon(id: &str) -> &'static str {
    PANEL_CATALOG.iter().find(|(panel_id, _, _)| *panel_id == id).map(|(_, _, icon)| *icon).unwrap_or("layout")
}

/// Adds any catalog card a saved prefs file does not know yet (hidden), so new cards can be picked.
pub(crate) fn with_missing_panels(mut panels: Vec<PanelPref>) -> Vec<PanelPref> {
    for (id, _, _) in PANEL_CATALOG {
        if !panels.iter().any(|panel| panel.id == id) {
            panels.push(PanelPref { id: id.to_string(), shown: false, open: false });
        }
    }
    panels
}

/// Moves the card at `from_shown` (counting shown cards only) to where `target_id` is.
pub(crate) fn move_panel_onto(panels: &mut Vec<PanelPref>, from_shown: usize, target_id: &str) {
    let Some(source_id) = panels.iter().filter(|panel| panel.shown).nth(from_shown).map(|panel| panel.id.clone()) else { return };
    if source_id == target_id {
        return;
    }
    let Some(from) = panels.iter().position(|panel| panel.id == source_id) else { return };
    let panel = panels.remove(from);
    let to = panels.iter().position(|other| other.id == target_id).map(|at| if from < at { at + 1 } else { at }).unwrap_or(panels.len());
    panels.insert(to, panel);
}

/// Moves a card one place up (-1) or down (1); a card at the end stays.
pub(crate) fn move_panel(panels: &mut [PanelPref], id: &str, step: isize) {
    let Some(position) = panels.iter().position(|panel| panel.id == id) else { return };
    let target = position as isize + step;
    if target < 0 || target as usize >= panels.len() {
        return;
    }
    panels.swap(position, target as usize);
}
