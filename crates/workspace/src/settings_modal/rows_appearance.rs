use super::*;
use ui::kit::settings::{settings_card, settings_section};

use super::rows::schema_row;

impl MiraiWindow {
    /// Corners (Sharp, Soft, Round) and the radius override.
    pub(crate) fn corners_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = vec![schema_row(&self.settings_inputs, "ui.corners", cx), schema_row(&self.settings_inputs, "ui.radius", cx)];
        settings_section("Shape", "", settings_card(rows, cx), cx).into_any_element()
    }
}
