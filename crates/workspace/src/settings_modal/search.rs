//! Settings search: with a query typed, rows from every page that is built from rows are filtered by label, description and key.
//! `@modified` shows only the settings that differ from their default.

use super::*;
use ui::kit::settings::{search, settings_empty_state};

/// Pages built from setting rows: a search shows their matching rows on one page, like VS Code.
const SEARCHABLE_PAGES: [SettingsTab; 8] = [SettingsTab::Look, SettingsTab::Editor, SettingsTab::Notifications, SettingsTab::Voice, SettingsTab::Models, SettingsTab::RulesPrompts, SettingsTab::Advanced, SettingsTab::Updates];

/// What to say when no setting matches.
pub(super) fn no_results_text(query: &str) -> (&'static str, &'static str) {
    if query.trim().eq_ignore_ascii_case(search::MODIFIED_FILTER) {
        ("Nothing changed", "Every setting is at its default.")
    } else {
        ("No matching settings", "Pages in the list on the left may still match by name.")
    }
}

impl MiraiWindow {
    /// Every setting that matches the query, grouped by page.
    pub(super) fn render_settings_results(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut results = v_flex().w_full().gap(ui::kit::tokens::space(8.));
        let mut found = false;
        for tab in SEARCHABLE_PAGES {
            search::begin(query);
            let page = self.render_settings_page(tab, window, cx);
            if search::take_page_matches() > 0 {
                found = true;
                results = results.child(page);
            }
        }
        search::end();
        if !found {
            let (title, hint) = no_results_text(query);
            return settings_empty_state(title, hint, cx).into_any_element();
        }
        results.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent::store::Preferences;
    use agent::user_settings::schema;

    fn row_shows(query: &str, key: &str, preferences: &Preferences) -> bool {
        let (label, description) = rows::ROW_TEXT.iter().find(|(row_key, _, _)| *row_key == key).map(|(_, label, description)| (*label, *description)).unwrap();
        search::matches_row(query, label, description, key, schema::is_changed(key, preferences))
    }

    #[::core::prelude::v1::test]
    fn a_word_matches_the_label_the_description_or_the_key() {
        let defaults = Preferences::default();
        assert!(row_shows("font", "editor.fontSize", &defaults));
        assert!(row_shows("pixels", "editor.fontSize", &defaults));
        assert!(row_shows("editor.fontsize", "editor.fontSize", &defaults));
        assert!(!row_shows("minimap", "editor.fontSize", &defaults));
    }

    #[::core::prelude::v1::test]
    fn modified_shows_only_rows_that_differ_from_the_default() {
        let mut preferences = Preferences::default();
        assert!(!row_shows("@modified", "editor.fontSize", &preferences));
        preferences.editor_font_size = 18.;
        assert!(row_shows("@modified", "editor.fontSize", &preferences));
        assert!(!row_shows("@modified", "editor.lineHeight", &preferences));
        assert!(row_shows("@modified size", "editor.fontSize", &preferences));
        assert!(!row_shows("@modified tab", "editor.fontSize", &preferences));
    }

    #[::core::prelude::v1::test]
    fn the_empty_message_depends_on_the_query() {
        assert_eq!(no_results_text("@modified").0, "Nothing changed");
        assert_eq!(no_results_text("zzz").0, "No matching settings");
    }
}
