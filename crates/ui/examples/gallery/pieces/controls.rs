//! Mirai's real form controls: gpui-component switch, checkbox, radio, tabs, input, badge.

use super::{row, stack};
use crate::catalog::{Piece, Shared};
use gpui_kit::component::badge::Badge;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::*;

const GROUP: &str = "Controls";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Switch", GROUP, "Off, on, labelled, disabled.", switches).search_words("toggle"),
        Piece::new("Checkbox", GROUP, "Off, on, mixed, labelled, disabled.", checkboxes).search_words("check tick"),
        Piece::new("Radio", GROUP, "Single radios and a group.", radios).search_words("option group"),
        Piece::new("Text input", GROUP, "Input with clear button; small search with icon.", inputs).search_words("field textbox search"),
        Piece::new("Tabs", GROUP, "TabBar: pill, underline, segmented.", tabs).wide().search_words("tabbar segmented pill underline"),
        Piece::new("Badge", GROUP, "Count, max, dot, icon, sizes.", badges).search_words("count dot notification"),
    ]
}

fn switches(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .gap_4()
        .child(Switch::new("switch-off"))
        .child(Switch::new("switch-on").checked(true))
        .child(Switch::new("switch-label").checked(true).label("Enabled"))
        .child(Switch::new("switch-disabled").checked(true).disabled(true))
        .into_any_element()
}

fn checkboxes(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .gap_4()
        .child(Checkbox::new("check-off"))
        .child(Checkbox::new("check-on").checked(true))
        .child(Checkbox::new("check-mixed").indeterminate(true))
        .child(Checkbox::new("check-label").checked(true).label("Remember me"))
        .child(Checkbox::new("check-disabled").checked(true).disabled(true))
        .into_any_element()
}

fn radios(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    let singles = row()
        .gap_4()
        .child(Radio::new("radio-off"))
        .child(Radio::new("radio-on").checked(true))
        .child(Radio::new("radio-disabled").checked(true).disabled(true));
    let group = RadioGroup::horizontal("radio-group")
        .selected_index(Some(1))
        .child(Radio::new("radio-first").label("First"))
        .child(Radio::new("radio-second").label("Second"))
        .child(Radio::new("radio-third").label("Third"));
    stack().child(singles).child(group).into_any_element()
}

fn inputs(shared: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    stack()
        .w_full()
        .child(Input::new(&shared.name_input).cleanable(true))
        .child(Input::new(&shared.search_input).cleanable(true).prefix(ui::mirai_icon("search")))
        .into_any_element()
}

fn tabs(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    let pill = TabBar::new("tabs-pill").pill().selected_index(0).child(Tab::new().label("Overview")).child(Tab::new().label("Activity")).child(Tab::new().label("Settings"));
    let underline = TabBar::new("tabs-underline")
        .underline()
        .selected_index(1)
        .child(Tab::new().label("Files"))
        .child(Tab::new().label("Changes"))
        .child(Tab::new().label("Preview").disabled(true));
    let segmented = TabBar::new("tabs-segmented").segmented().selected_index(0).child(Tab::new().label("Day")).child(Tab::new().label("Week")).child(Tab::new().label("Month"));
    stack().child(pill).child(underline).child(segmented).into_any_element()
}

fn badges(_: &Shared, _: &mut Window, _: &mut App) -> AnyElement {
    row()
        .gap_4()
        .child(Badge::new().count(3))
        .child(Badge::new().count(120).max(99))
        .child(Badge::new().dot())
        .child(Badge::new().icon(ui::mirai_icon("bell")))
        .child(Badge::new().count(5).small())
        .child(Badge::new().count(5).large())
        .into_any_element()
}
