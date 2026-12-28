//! Right drawer that edits the rules every session receives: Project (saved worker rules of the
//! open project) and Global (`~/.mirai/rules.md`). Each tab has a multi-line editor and a Save button.
//! A third tab, Mirai, shows the built-in rules that come first in every session (read only).

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::brain;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle, ProjectCall};

use crate::drawer::Drawer;
use crate::settings_kit::{CONTROL_HEIGHT, segment, segment_track};
use crate::{MiraiWindow, short_folder_name};

#[derive(Clone, Copy, PartialEq)]
enum RulesTab {
    Project,
    Global,
    Mirai,
}

struct RulesView {
    hub: HubHandle,
    folder: String,
    tab: RulesTab,
    project_editor: Entity<TextareaState>,
    global_editor: Entity<TextareaState>,
    saved_project: String,
    saved_global: String,
}

/// Opens the rules editor in the right drawer.
pub(crate) fn open_rules_drawer(mirai: &mut MiraiWindow, window: &mut Window, cx: &mut Context<MiraiWindow>) {
    let folder = mirai.project_root.clone();
    open_rules_drawer_for(mirai, folder, false, window, cx);
}

pub(crate) fn open_rules_drawer_for(mirai: &mut MiraiWindow, folder: String, show_global: bool, window: &mut Window, cx: &mut Context<MiraiWindow>) {
    let projects = mirai.hub.read().projects.clone();
    let reading = cx.background_executor().spawn(async move {
        let saved_project = if folder.is_empty() { String::new() } else { brain::project_rules(&projects, Some(&folder), &folder) };
        let saved_global = std::fs::read_to_string(paths::rules_file()).unwrap_or_default();
        (folder, saved_project, saved_global)
    });
    cx.spawn_in(window, async move |mirai, cx| {
        let (folder, saved_project, saved_global) = reading.await;
        let _ = mirai.update_in(cx, |mirai, window, cx| show_rules_drawer(mirai, folder, saved_project, saved_global, show_global, window, cx));
    })
    .detach();
}

fn show_rules_drawer(mirai: &mut MiraiWindow, folder: String, saved_project: String, saved_global: String, show_global: bool, window: &mut Window, cx: &mut Context<MiraiWindow>) {
    let project_editor = cx.new(|cx| TextareaState::new(window, cx).rows(20).placeholder("Rules added to every new session in this project.").default_value(saved_project.clone()));
    let global_editor = cx.new(|cx| TextareaState::new(window, cx).rows(20).placeholder("Rules added to every new session, every project.").default_value(saved_global.clone()));
    let tab = if folder.is_empty() || show_global { RulesTab::Global } else { RulesTab::Project };
    let subtitle = if folder.is_empty() { "Global rules".to_string() } else { short_folder_name(&folder) };
    let view = cx.new(|_| RulesView { hub: mirai.hub.clone(), folder, tab, project_editor, global_editor, saved_project, saved_global });
    let drawer = Drawer::new("Rules".to_string(), subtitle, view.into(), cx);
    mirai.open_drawer(drawer, window, cx);
}

impl RulesView {
    fn editor(&self) -> &Entity<TextareaState> {
        if self.tab == RulesTab::Project { &self.project_editor } else { &self.global_editor }
    }

    fn saved_text(&self) -> &str {
        if self.tab == RulesTab::Project { &self.saved_project } else { &self.saved_global }
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.tab != RulesTab::Mirai && self.editor().read(cx).value().as_ref() != self.saved_text()
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let text = self.editor().read(cx).value().to_string();
        match self.tab {
            RulesTab::Project => {
                self.hub.send(HubCall::Project(ProjectCall::SetRules { folder: self.folder.clone(), rules: text.clone() }));
                self.saved_project = text;
            }
            RulesTab::Global => {
                match paths::safe_file::atomic_write(&paths::rules_file(), text.as_bytes()) {
                    Ok(()) => self.saved_global = text,
                    Err(error) => eprintln!("could not save global rules: {error}"),
                }
            }
            RulesTab::Mirai => {}
        }
        cx.notify();
    }

    fn render_tab(&self, tab: RulesTab, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        segment(label, self.tab == tab, cx).child(label).on_click(cx.listener(move |this, _, _, cx| {
            this.tab = tab;
            cx.notify();
        }))
    }
}

impl Render for RulesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = ::theme::palette(cx).text_muted;
        let dirty = self.is_dirty(cx);
        let project_missing = self.tab == RulesTab::Project && self.folder.is_empty();
        let note = match self.tab {
            RulesTab::Project => "Saved with the project. Sent in the first message of each new session.",
            RulesTab::Global => "~/.mirai/rules.md. Sent in the first message of every new session and to every leader terminal.",
            RulesTab::Mirai => "Built into Mirai and sent first to every agent, in every project. Your global and project rules come after these.",
        };
        let is_mirai = self.tab == RulesTab::Mirai;
        let body = if is_mirai {
            div()
                .id("rules-mirai")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .p_3()
                .rounded(ui::kit::tokens::radius_lg())
                .bg(::theme::palette(cx).recess)
                .text_size(ui::kit::tokens::text_ui(cx))
                .children(brain::MIRAI_RULES.lines().map(|line| div().min_h(px(8.)).child(line.to_string())))
        } else {
            div().id("rules-editor").flex_1().min_h_0().overflow_y_scrollbar().child(Textarea::new(self.editor()))
        };
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(segment_track(cx).child(self.render_tab(RulesTab::Project, "Project", cx)).child(self.render_tab(RulesTab::Global, "Global", cx)).child(self.render_tab(RulesTab::Mirai, "Mirai", cx)))
                    .child(div().flex_1())
                    .when(dirty, |row| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Unsaved")))
                    .when(!is_mirai, |row| row.child(Button::new("rules-save").label("Save").primary().h(CONTROL_HEIGHT).disabled(!dirty || project_missing).on_click(cx.listener(|this, _, _, cx| this.save(cx))))),
            )
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(if project_missing { "Open a project to edit its rules." } else { note }))
            .child(body)
    }
}
