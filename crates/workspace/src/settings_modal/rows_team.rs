use super::*;
use ui::kit::settings::{settings_card, settings_section};

use super::rows::schema_row;

impl MiraiWindow {
    pub(crate) fn agent_team_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = ["team.growth", "team.maxSize"].iter().map(|key| schema_row(&self.settings_inputs, key, cx)).collect();
        settings_section("Agent teams", "How a team's leader adds helpers.", settings_card(rows, cx), cx).into_any_element()
    }
}
