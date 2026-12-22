//! PROJECTS: each project (folder icon, name, thread count) with its threads under it.
//! A click on a project starts a new chat there; the plus adds a project folder.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use crate::MmwmWindow;
use crate::data::projects::ProjectData;
use crate::look;

impl MmwmWindow {
    pub(super) fn render_projects_heading(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let add = look::icon_button("mmwm-add-project", "plus", 22., cx).on_click(cx.listener(|this, _, _, cx| this.pick_project_folder(cx)));
        h_flex().pt(px(16.)).pb(px(4.)).px(px(10.)).items_center().child(look::section_label("PROJECTS", cx)).child(div().flex_1()).child(add)
    }

    pub(super) fn render_project_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let projects = self.snapshot.projects.clone();
        v_flex().gap(px(6.)).pb(px(8.)).children(projects.iter().enumerate().map(|(index, project)| self.render_project_group(index, project, window, cx)))
    }

    fn render_project_group(&mut self, index: usize, project: &ProjectData, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let hover = look::hover_fill(cx);
        let folder = project.folder.clone();
        let heading = h_flex()
            .id(("mmwm-project", index))
            .w_full()
            .py(px(6.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(ui::mirai_icon("folder").size(px(16.)).text_color(look::muted(cx)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(ui::kit::tokens::foreground_secondary(cx)).child(project.name.clone()))
            .child(look::mono_text(project.threads.len().to_string(), 11., look::muted(cx), cx))
            .on_click(cx.listener(move |this, _, window, cx| this.new_chat(Some(folder.clone()), window, cx)));
        let rows: Vec<AnyElement> = project.threads.iter().map(|row| self.render_thread_row(row, window, cx)).collect();
        v_flex().gap(px(1.)).child(heading).children(rows).into_any_element()
    }

    /// Asks for a folder and adds it as a project; the Home page then starts there.
    fn pick_project_folder(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Add project".into()) });
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(folder) = paths.first().map(|path| path.to_string_lossy().into_owned()) else { return };
            let _ = hub.call(HubCall::Project(ProjectCall::Create { folder: folder.clone() })).await;
            let _ = this.update(cx, |this, cx| {
                this.home_project = Some(folder);
                cx.notify();
            });
        })
        .detach();
    }
}
