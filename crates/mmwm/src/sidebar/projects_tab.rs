//! Projects: one row per project with what its threads are doing. A click unfolds all its open threads, old ones
//! too; opening one of those brings it back to Running. The last row adds a project.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use super::{row_shape, toggle};
use crate::MmwmWindow;
use crate::data::projects::{ProjectData, ThreadRowData};
use crate::data::sidebar_lists::{project_age, project_counts};
use crate::data::thread_groups::split_by_group;
use crate::kit::{Sound, icon_button, play, status_ring};
use crate::look;

impl MmwmWindow {
    pub(super) fn render_projects_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let projects = self.snapshot.projects.clone();
        let rows: Vec<AnyElement> = projects.iter().map(|project| self.render_project(project, cx)).collect();
        let add = row_shape("mmwm-add-project", Some(look::NAV_ROW_HEIGHT), false, cx)
            .text_color(look::muted(cx))
            .child(ui::mirai_icon("folder-plus").size(px(15.)).text_color(look::muted(cx)))
            .child("Add project")
            .on_click(cx.listener(|this, _, window, cx| this.pick_project_folder(window, cx)));
        v_flex().w_full().gap(px(2.)).children(rows).child(add)
    }

    fn render_project(&mut self, project: &ProjectData, cx: &mut Context<Self>) -> AnyElement {
        let open = self.sidebar.open_projects.contains(&project.folder);
        let (toggle_folder, new_folder) = (project.folder.clone(), project.folder.clone());
        let new_thread = div().invisible().group_hover("mmwm-project", |style| style.visible()).child(
            icon_button(SharedString::from(format!("mmwm-projects-new-{}", project.folder)), "plus", "New thread here", 20., cx).on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.start_new_thread(Some(new_folder.clone()), window, cx);
            })),
        );
        let counts = project_counts(project).into_iter().enumerate().map(|(index, (text, phase))| {
            let color = phase.map(|phase| look::phase_color(phase, cx)).unwrap_or(look::muted(cx));
            h_flex().flex_none().children((index > 0).then(|| div().px(px(4.)).text_color(look::muted(cx)).child("·"))).child(div().text_color(color).child(text))
        });
        let first_line = h_flex()
            .w_full()
            .gap(px(6.))
            .items_center()
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(project.name.clone()))
            .child(new_thread)
            .child(look::number(project_age(project), look::muted(cx), cx));
        let second_line = h_flex().w_full().overflow_hidden().text_size(look::TEXT_SMALL).children(counts);
        let heading = row_shape(SharedString::from(format!("mmwm-projects-{}", project.folder)), None, false, cx)
            .group("mmwm-project")
            .py(px(7.))
            .items_start()
            .child(ui::mirai_icon(if open { "folder-open" } else { "folder" }).size(px(15.)).mt(px(2.)).text_color(look::muted(cx)))
            .child(v_flex().flex_1().min_w_0().gap(px(2.)).child(first_line).child(second_line))
            .on_click(cx.listener(move |this, _, _, cx| {
                play(Sound::Toggle);
                toggle(&mut this.sidebar.open_projects, &toggle_folder);
                cx.notify();
            }));
        let threads: Vec<AnyElement> = if open { self.render_project_threads(project, cx) } else { Vec::new() };
        let threads = open.then(|| ui::motion::row_enter(v_flex().w_full().pl(px(23.)).gap(px(2.)).children(threads), SharedString::from(format!("mmwm-projects-open-{}", project.folder))));
        v_flex().w_full().gap(px(2.)).child(heading).children(threads).into_any_element()
    }

    /// Each thread group with a small heading (its colour dot and name), then the threads in no group.
    fn render_project_threads(&self, project: &ProjectData, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (groups, rest) = split_by_group(&project.threads);
        let mut rows = Vec::new();
        for group in &groups {
            let heading = h_flex()
                .h(px(24.))
                .px(px(8.))
                .gap(px(7.))
                .items_center()
                .text_size(look::TEXT_SMALL)
                .text_color(look::muted(cx))
                .child(div().size(px(7.)).flex_none().rounded_full().bg(look::group_color(group.group.color, cx)))
                .child(div().flex_1().min_w_0().truncate().child(group.group.name.clone()))
                .child(look::number(group.threads.len().to_string(), look::muted(cx), cx));
            rows.push(heading.into_any_element());
            rows.extend(group.threads.iter().map(|row| self.render_project_thread(row, cx)));
        }
        if !groups.is_empty() && !rest.is_empty() {
            rows.push(div().h(px(4.)).into_any_element());
        }
        rows.extend(rest.iter().map(|row| self.render_project_thread(row, cx)));
        rows
    }

    /// One line: the ring, the title and the age.
    fn render_project_thread(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.page().thread_id() == Some(row.id.as_str());
        let thread_id = row.id.clone();
        row_shape(SharedString::from(format!("mmwm-projects-thread-{}", row.id)), Some(look::NAV_ROW_HEIGHT), selected, cx)
            .child(status_ring(row.phase, self.frame, cx))
            .child(div().flex_1().min_w_0().truncate().when(row.unread, |title| title.font_weight(FontWeight::SEMIBOLD)).child(row.title.clone()))
            .child(look::number(row.age.clone(), look::muted(cx), cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::ThreadSelect);
                this.brought_back.insert(thread_id.clone());
                this.open_thread(thread_id.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// Asks for a folder and adds it as a project; Home then starts there.
    pub(crate) fn pick_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Add project".into()) });
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(folders))) = picked.await else { return };
            let Some(folder) = folders.first().map(|path| path.to_string_lossy().into_owned()) else { return };
            let _ = hub.call(HubCall::Project(ProjectCall::Create { folder: folder.clone() })).await;
            let _ = this.update_in(cx, |this, window, cx| this.new_chat(Some(folder), window, cx));
        })
        .detach();
    }
}
