//! Above the Home composer: the project the new thread starts in, and the branch it is on.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::look;

impl MmwmWindow {
    pub(super) fn render_project_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folder = self.current_folder();
        let hub = self.hub.clone();
        let view = cx.entity();
        let chosen = folder.clone();
        let content = h_flex()
            .gap(px(8.))
            .items_center()
            .child(ui::mirai_icon("folder").size(px(15.)).text_color(look::muted(cx)))
            .child(div().text_size(look::TEXT_UI).font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(self.shown.composer.project.clone()))
            .child(ui::mirai_icon("chevron-down").size(px(12.)).text_color(look::muted(cx)));
        let project = Button::new("mmwm-home-project").ghost().h(px(30.)).px(px(8.)).child(content).dropdown_menu(move |mut menu, _, _| {
            let choices = hub.read().project_choices();
            for (folder, title) in choices {
                let view = view.clone();
                let checked = agent::projects::same_folder(&folder, &chosen);
                menu = menu.item(PopupMenuItem::new(title).checked(checked).on_click(move |_, _, cx| view.update(cx, |this, cx| this.pick_home_project(folder.clone(), cx))));
            }
            ui::picker_menu(menu)
        });
        let branch = self.branches.of(&folder).map(|branch| {
            h_flex().gap(px(6.)).items_center().child(ui::mirai_icon("branch").size(px(13.)).text_color(look::muted(cx))).child(look::code(branch, look::muted(cx), cx))
        });
        h_flex().gap(px(8.)).items_center().child(project).children(branch)
    }

    fn pick_home_project(&mut self, folder: String, cx: &mut Context<Self>) {
        play(Sound::Select);
        self.home_project = Some(folder);
        self.refresh_from_hub(cx);
        cx.notify();
    }
}
