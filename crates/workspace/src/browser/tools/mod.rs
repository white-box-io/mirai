//! The "Tools" button in the browser toolbar: Design, Developer and Everyday tools in one dropdown.
//! Design tools live in `design/`, Developer tools in `dev/`, Everyday tools in `everyday/`.

mod design;
mod dev;
mod everyday;
mod messages;
mod recent_colours;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use serde_json::json;
use ui::kit::tokens;

use crate::MiraiWindow;

/// Drops per-tab state when a tab closes.
pub(crate) fn forget_tab(id: u32) {
    dev::forget_tab(id);
}

const TOOLS_ICON: Pixels = px(18.);

type ToolAction = fn(&mut MiraiWindow, u32, &mut Window, &mut Context<MiraiWindow>);

const DESIGN_TOOLS: [(&str, &str, ToolAction); 5] = [
    ("Font finder", "tool-font-finder", MiraiWindow::browser_tool_font_finder),
    ("Colour picker", "tool-colour-picker", MiraiWindow::browser_tool_colour_picker),
    ("Page colours and fonts", "tool-page-palette", MiraiWindow::browser_tool_page_palette),
    ("Ruler and spacing", "tool-ruler", MiraiWindow::browser_tool_ruler),
    ("Image grabber", "tool-image-grabber", MiraiWindow::browser_tool_image_grabber),
];

const DEVELOPER_TOOLS: [(&str, &str, ToolAction); 5] = [
    ("JSON viewer", "tool-json", MiraiWindow::browser_tool_json_viewer),
    ("Cookies and storage", "tool-cookies", MiraiWindow::browser_tool_cookies),
    ("User agent", "tool-user-agent", MiraiWindow::browser_tool_user_agent),
    ("Disable JavaScript / CSS", "tool-disable-scripts", MiraiWindow::browser_tool_disable_scripts),
    ("QR code for this page", "tool-qr-code", MiraiWindow::browser_tool_qr_code),
];

const EVERYDAY_TOOLS: [(&str, &str, ToolAction); 5] = [
    ("Video downloader", "tool-video-download", MiraiWindow::browser_tool_video_downloader),
    ("Password generator", "tool-password", MiraiWindow::browser_tool_password),
    ("Full-page screenshot", "tool-screenshot", MiraiWindow::browser_tool_screenshot),
    ("Lorem ipsum filler", "tool-lorem", MiraiWindow::browser_tool_lorem),
    ("Encode / decode, timestamps", "tool-encode", MiraiWindow::browser_tool_encode),
];

fn tool_item(view: &Entity<MiraiWindow>, id: u32, (label, icon, action): (&'static str, &'static str, ToolAction)) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).icon(ui::mirai_icon(icon)).on_click(move |_, window, cx| view.update(cx, |this, cx| action(this, id, window, cx)))
}

fn add_section(mut menu: PopupMenu, heading: &'static str, tools: &[(&'static str, &'static str, ToolAction)], view: &Entity<MiraiWindow>, id: u32) -> PopupMenu {
    menu = menu.separator().label(heading);
    for tool in tools {
        menu = menu.item(tool_item(view, id, *tool));
    }
    menu
}

/// The newest picked colours at the top of the menu; a click copies the colour again.
fn add_recent_colours(mut menu: PopupMenu, view: &Entity<MiraiWindow>) -> PopupMenu {
    let recent = recent_colours::load_recent_colours();
    if recent.is_empty() {
        return menu;
    }
    menu = menu.label("RECENT COLOURS");
    for hex in recent {
        let view = view.clone();
        let copied = hex.clone();
        menu = menu.item(PopupMenuItem::new(hex).on_click(move |_, _, cx| view.update(cx, |this, cx| this.on_tool_message(&json!({ "kind": "tool-copy", "text": copied, "colour": true }), cx))));
    }
    menu
}

impl MiraiWindow {
    pub(crate) fn render_tools_button(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        Button::new("browser-tools")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-tools").size(TOOLS_ICON).text_color(cx.theme().muted_foreground))
            .tooltip("Tools")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let menu = add_recent_colours(menu, &view);
                let menu = add_section(menu, "DESIGN", &DESIGN_TOOLS, &view, id);
                let menu = add_section(menu, "DEVELOPER", &DEVELOPER_TOOLS, &view, id);
                ui::picker_menu(add_section(menu, "EVERYDAY", &EVERYDAY_TOOLS, &view, id))
            })
            .into_any_element()
    }
}
