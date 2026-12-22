//! The pill above the Home composer: folder + project + chevron, then the branch. Picking a project sets
//! where the new chat starts.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::details::read_branch;
use crate::data::projects::project_name;
use crate::look;

impl MmwmWindow {
    pub(super) fn render_project_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folder = self.current_folder();
        let (name, choices) = {
            let hub = self.hub.read();
            (project_name(&hub, &folder), hub.project_choices())
        };
        let branch = read_branch(&folder);
        let view = cx.entity();
        let chosen = folder.clone();
        let project_button = Button::new("mmwm-home-project")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(ui::mirai_icon("folder").size(px(14.)).text_color(look::muted(cx)))
                    .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(name))
                    .child(ui::mirai_icon("chevron-down").size(px(12.)).text_color(look::muted(cx))),
            )
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                for (folder, title) in &choices {
                    let view = view.clone();
                    let picked = folder.clone();
                    menu = menu.item(PopupMenuItem::new(title.clone()).checked(agent::projects::same_folder(folder, &chosen)).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.home_project = Some(picked.clone());
                            cx.notify();
                        })
                    }));
                }
                ui::picker_menu(menu)
            });
        let branch = branch.map(|branch| {
            h_flex()
                .gap(px(4.))
                .items_center()
                .child(div().text_color(look::faint(cx)).child("·"))
                .child(ui::mirai_icon("branch").size(px(13.)).text_color(look::muted(cx)))
                .child(look::mono_text(branch, 11.5, look::muted(cx), cx))
        });
        h_flex().child(h_flex().pr(px(10.)).gap(px(4.)).items_center().border_1().border_color(look::hairline(cx)).bg(look::card_bg(cx)).child(project_button).children(branch))
    }
}
