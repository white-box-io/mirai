//! Running: the pinned threads on top, then each project with its threads of the last two days. Folding a project
//! is shared with the main window. A last row leads to the older threads in Projects.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use super::{SidebarTab, row_shape};
use crate::MmwmWindow;
use crate::data::projects::ProjectData;
use crate::data::sidebar_lists::older_label;
use crate::kit::{Sound, icon_button, outline_button, play, state_note};
use crate::look;

/// A quiet heading over a group: "Pinned".
fn group_label(label: &'static str, cx: &App) -> Div {
    h_flex().h(look::ROW_HEIGHT).px(px(8.)).items_center().text_size(look::TEXT_SMALL).text_color(look::muted(cx)).child(label)
}

impl MmwmWindow {
    pub(super) fn render_running_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (pinned, projects, older) = (self.snapshot.pinned.clone(), self.snapshot.running.clone(), self.snapshot.older);
        let empty = pinned.is_empty() && projects.is_empty();
        let pinned_rows: Vec<AnyElement> = pinned.iter().map(|row| self.render_thread_row(row, window, cx)).collect();
        let pinned_group = (!pinned_rows.is_empty()).then(|| v_flex().gap(px(2.)).child(group_label("Pinned", cx)).children(pinned_rows));
        let groups: Vec<AnyElement> = projects.iter().map(|project| self.render_running_project(project, window, cx)).collect();
        let nothing = empty.then(|| {
            let start = outline_button("mmwm-running-new", "New thread", cx).on_click(cx.listener(|this, _, window, cx| this.start_new_thread(None, window, cx)));
            state_note("message", "Threads from the last two days show here.", Some(start), cx)
        });
        let older_row = (older > 0).then(|| {
            row_shape("mmwm-older", Some(look::NAV_ROW_HEIGHT), false, cx)
                .text_color(look::muted(cx))
                .child(ui::mirai_icon("clock").text_color(look::muted(cx)))
                .child(div().flex_1().child(older_label(older)))
                .child(ui::mirai_icon("chevron-right").text_color(look::muted(cx)))
                .on_click(cx.listener(|this, _, _, cx| this.show_sidebar_tab(SidebarTab::Projects, cx)))
        });
        v_flex().w_full().gap(px(8.)).children(pinned_group).children(groups).children(nothing).children(older_row)
    }

    fn render_running_project(&mut self, project: &ProjectData, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (fold_folder, new_folder) = (project.folder.clone(), project.folder.clone());
        let new_thread = div().invisible().group_hover("mmwm-project", |style| style.visible()).child(
            icon_button(SharedString::from(format!("mmwm-project-new-{}", project.folder)), "plus", "New thread here", 20., cx).on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.start_new_thread(Some(new_folder.clone()), window, cx);
            })),
        );
        let heading = row_shape(SharedString::from(format!("mmwm-project-{}", project.folder)), Some(look::ROW_HEIGHT), false, cx)
            .group("mmwm-project")
            .text_color(look::muted(cx))
            .child(ui::mirai_icon(if project.folded { "chevron-right" } else { "chevron-down" }).text_color(look::muted(cx)))
            .child(div().flex_1().min_w_0().truncate().child(project.name.clone()))
            .child(new_thread)
            .child(look::number(project.threads.len().to_string(), look::muted(cx), cx))
            .on_click(cx.listener(move |this, _, _, _| {
                play(Sound::Toggle);
                this.hub.send(HubCall::Project(ProjectCall::ToggleFolded { folder: fold_folder.clone() }));
            }));
        let rows: Vec<AnyElement> = if project.folded { Vec::new() } else { project.threads.iter().map(|row| self.render_thread_row(row, window, cx)).collect() };
        v_flex().w_full().gap(px(2.)).child(heading).children(rows).into_any_element()
    }
}
