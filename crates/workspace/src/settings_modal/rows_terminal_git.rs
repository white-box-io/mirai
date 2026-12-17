use super::*;
use ui::kit::settings::{settings_card, settings_section};

use super::rows::schema_row;

impl MiraiWindow {
    pub(crate) fn terminal_and_git_sections(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let terminal_keys = ["terminal.fontSize", "terminal.fontFamily", "terminal.shell"];
        let git_keys = ["git.autofetch", "git.autofetchPeriod"];
        [("Terminal", &terminal_keys[..]), ("Git", &git_keys[..])]
            .into_iter()
            .map(|(title, keys)| {
                let rows = keys.iter().map(|key| schema_row(&self.settings_inputs, *key, cx)).collect();
                settings_section(title, "", settings_card(rows, cx), cx).into_any_element()
            })
            .collect()
    }
}
