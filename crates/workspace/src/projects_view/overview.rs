//! Projects hub pieces: the page header (project dropdown, Open folder, ⋯ menu), the tab bar and the
//! Overview tab ("What this project uses").

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, ProjectCall};
use office::ProjectLink;

use super::{ProjectRow, group_box};
use crate::settings_view::SettingsTab;
use crate::{MiraiWindow, short_folder_name};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectTab {
    Overview,
    Connections,
    AiRules,
    Memory,
    Checks,
}

const TABS: [(ProjectTab, &str); 5] = [
    (ProjectTab::Overview, "Overview"),
    (ProjectTab::Connections, "Connections"),
    (ProjectTab::AiRules, "AI & rules"),
    (ProjectTab::Memory, "Memory"),
    (ProjectTab::Checks, "Checks"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dot {
    Ok,
    Untested,
    Failed,
    Unknown,
}

fn state_word(dot: Dot) -> Option<&'static str> {
    match dot {
        Dot::Ok => Some("Ready"),
        Dot::Untested => Some("Not tested"),
        Dot::Failed => Some("Failed"),
        Dot::Unknown => None,
    }
}

/// "Global default" (grey) or "This project" (accent tint).
pub(super) fn source_chip(this_project: bool, cx: &App) -> Div {
    ui::kit::settings::source_chip(this_project, cx)
}

fn small_chip(label: &str, cx: &App) -> Div {
    let theme = cx.theme();
    div().flex_none().px_2().py(px(1.)).text_xs().rounded(theme.radius).bg(theme.muted_foreground.opacity(0.12)).text_color(theme.muted_foreground).child(label.to_string())
}

/// One Overview line: label, value, then "This project" or "Default" and a chevron. The whole line clicks.
struct OverviewLine {
    id: &'static str,
    label: &'static str,
    value: String,
    this_project: bool,
    warning: bool,
}

impl MiraiWindow {
    fn link_of(&self, folder: &str) -> Option<ProjectLink> {
        self.project_filters.links.iter().find(|link| agent::projects::same_folder(&link.local_root, folder)).cloned()
    }

    pub(super) fn dot_for(&self, folder: &str) -> Dot {
        let Some(link) = self.link_of(folder) else { return Dot::Unknown };
        if link.connector_id.is_empty() {
            return Dot::Unknown;
        }
        match self.project_filters.test_results.get(folder) {
            Some(true) => Dot::Ok,
            Some(false) => Dot::Failed,
            None => Dot::Untested,
        }
    }

    fn summary_for(&self, folder: &str) -> String {
        let Some(link) = self.link_of(folder) else { return "local".into() };
        let mut parts = Vec::new();
        if !link.connector_id.is_empty() {
            parts.push("server");
        }
        if !link.mysql_connection.is_empty() {
            parts.push("db");
        }
        if parts.is_empty() { "local".into() } else { parts.join(" · ") }
    }

    /// The page: no project list column; the header's dropdown switches projects.
    pub(super) fn render_projects_layout(&mut self, _rows: &[ProjectRow], _chosen: Option<&ProjectRow>, detail: Div, _cx: &mut Context<Self>) -> Div {
        v_flex().w_full().child(detail)
    }

    /// The project name as a dropdown: search, projects grouped by workspace with "server · db" on the right, Add project.
    fn render_project_page_switcher(&self, rows: &[ProjectRow], chosen: &ProjectRow, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let view = cx.entity();
        let current = chosen.folder.clone();
        let mut groups: Vec<(String, Vec<(String, String, String)>)> = Vec::new();
        let mut ordered: Vec<&ProjectRow> = rows.iter().filter(|project| !project.archived).collect();
        ordered.extend(rows.iter().filter(|project| project.archived));
        for project in ordered {
            let group = if project.archived { "Archived".to_string() } else { project.workspace.clone().unwrap_or_else(|| "No workspace".into()) };
            let entry = (project.folder.clone(), project.name.clone(), self.summary_for(&project.folder));
            match groups.iter_mut().find(|(name, _)| *name == group) {
                Some((_, members)) => members.push(entry),
                None => groups.push((group, vec![entry])),
            }
        }
        let trigger = h_flex()
            .gap_1p5()
            .items_center()
            .child(div().text_size(ui::kit::scale::TypeStyle::Display.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).truncate().child(chosen.name.clone()))
            .child(ui::mirai_icon("chevron-down").text_color(theme.muted_foreground));
        Button::new("project-switcher").ghost().child(trigger).dropdown_menu(move |menu, _, _| {
            let mut menu = menu;
            for (group, members) in &groups {
                menu = menu.label(group.clone());
                for (folder, name, summary) in members {
                    let view = view.clone();
                    let target = folder.clone();
                    let (name, summary) = (name.clone(), summary.clone());
                    let search = name.clone();
                    let entry = PopupMenuItem::element(move |_, cx| {
                        let muted = cx.theme().muted_foreground;
                        h_flex().w_full().min_w(px(240.)).gap_4().justify_between().child(div().truncate().child(name.clone())).child(div().flex_none().text_xs().text_color(muted).child(summary.clone()))
                    });
                    menu = menu.item(entry.search_text(search).checked(*folder == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.choose_project_page(target.clone(), cx))));
                }
            }
            let new_view = view.clone();
            let existing_view = view.clone();
            menu = menu
                .separator()
                .item(PopupMenuItem::new("New project…").on_click(move |_, window, cx| new_view.update(cx, |this, cx| this.open_new_project(window, cx))))
                .item(PopupMenuItem::new("Add existing folder…").on_click(move |_, _, cx| existing_view.update(cx, |this, cx| this.pick_project_folder(cx))));
            ui::picker_menu(menu)
        })
    }

    /// Archive and Remove, behind the ⋯ button.
    fn render_project_more_menu(&self, row: &ProjectRow, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let hub = self.hub.clone();
        let folder = row.folder.clone();
        let archived = row.archived;
        Button::new("project-more").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("more")).tooltip("More").dropdown_menu(move |menu, _, _| {
            let archive_hub = hub.clone();
            let archive_folder = folder.clone();
            let remove_view = view.clone();
            let remove_folder = folder.clone();
            menu.item(PopupMenuItem::new(if archived { "Unarchive project" } else { "Archive project" }).on_click(move |_, _, _| {
                archive_hub.send(HubCall::Project(ProjectCall::Archive { folder: archive_folder.clone(), archived: !archived }))
            }))
            .separator()
            .item(PopupMenuItem::new("Remove from Mirai…").on_click(move |_, window, cx| remove_view.update(cx, |this, cx| this.confirm_remove_project(remove_folder.clone(), window, cx))))
        })
    }

    pub(super) fn render_project_head(&self, rows: &[ProjectRow], row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let open_folder = row.folder.clone();
        let threads = if row.threads == 1 { "1 thread".to_string() } else { format!("{} threads", row.threads) };
        h_flex()
            .gap_4()
            .items_start()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(h_flex().gap_2().items_center().child(self.render_project_page_switcher(rows, row, cx)).children(row.workspace.as_ref().map(|name| small_chip(name, cx))))
                    .child(div().px_1().text_sm().text_color(theme.muted_foreground).truncate().child(row.folder.clone()))
                    .child(div().px_1().text_xs().text_color(theme.muted_foreground.opacity(0.8)).child(threads)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .child(Button::new("project-open-folder").outline().label("Open folder").on_click(move |_, _, cx| cx.open_with_system(std::path::Path::new(&open_folder))))
                    .child(self.render_project_more_menu(row, cx)),
            )
    }

    pub(super) fn render_project_tabs(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let current = self.project_filters.tab;
        h_flex().w_full().gap_x_1().border_b_1().border_color(theme.border).children(TABS.iter().map(|(tab, label)| {
            let tab = *tab;
            let active = tab == current;
            div()
                .id(SharedString::from(format!("project-tab-{label}")))
                .px_3()
                .py_2()
                .flex_none()
                .text_sm()
                .cursor_pointer()
                .border_b_2()
                .border_color(if active { theme.primary } else { gpui_kit::transparent_black() })
                .text_color(if active { theme.foreground } else { theme.muted_foreground })
                .hover(|style| style.text_color(theme.foreground))
                .child(*label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project_filters.tab = tab;
                    cx.notify();
                }))
        }))
    }

    fn render_overview_line(&self, line: OverviewLine, first: bool, on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static, cx: &mut Context<Self>) -> Stateful<Div> {
        use ui::kit::tokens::{border, foreground, foreground_secondary, space, text_ui};
        let theme = cx.theme().clone();
        let (scope, scope_color) = if line.this_project { ("This project", theme.primary) } else { ("Default", foreground_secondary(cx)) };
        h_flex()
            .id(line.id)
            .w_full()
            .gap(space(3.))
            .px(space(3.))
            .h(px(44.))
            .items_center()
            .cursor_pointer()
            .hover(|style| style.bg(theme.foreground.opacity(0.03)))
            .when(!first, |row| row.border_t_1().border_color(border(cx)))
            .child(div().w(px(170.)).flex_none().text_size(text_ui(cx)).text_color(foreground(cx)).child(line.label))
            .child(div().flex_1().min_w_0().text_size(text_ui(cx)).text_color(if line.warning { theme.danger } else { foreground_secondary(cx) }).truncate().child(line.value))
            .child(div().flex_none().text_xs().font_weight(FontWeight::MEDIUM).text_color(scope_color).child(scope))
            .child(ui::mirai_icon("chevron-right").size(px(14.)).text_color(foreground_secondary(cx)))
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
    }

    fn agent_with_model(&self, link: Option<&ProjectLink>) -> String {
        let hub = self.hub.read();
        let name = (hub.default_agent < hub.pool.agent_count()).then(|| hub.pool.agent(hub.default_agent).spec.display_name.clone()).unwrap_or_else(|| "None".into());
        let Some(model) = link.and_then(|link| link.default_model.clone()) else { return name };
        let model_name = hub.threads.iter().filter(|thread| thread.agent_index == hub.default_agent).flat_map(|thread| thread.models.iter()).find(|(id, _)| *id == model).map(|(_, name)| name.clone()).unwrap_or(model);
        format!("{name} · {model_name}")
    }

    pub(super) fn render_project_overview(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let data = self.project_filters.data.as_ref().expect("page data loaded");
        let link = data.link.clone();
        let connector = link.as_ref().and_then(|link| data.connectors.iter().find(|connector| connector.id == link.connector_id));
        let dot = self.dot_for(&row.folder);
        let server_value = match connector {
            Some(connector) => {
                let root = link.as_ref().map(|link| link.remote_root.clone()).unwrap_or_default();
                let state = state_word(dot).map(|word| format!(" · {word}")).unwrap_or_default();
                format!("{} · {root}{state}", connector.name)
            }
            None => "Not linked".into(),
        };
        let connection_name = link.as_ref().and_then(|link| data.mysql_connections.iter().find(|(id, _)| *id == link.mysql_connection)).map(|(_, name)| name.clone());
        let database_value = match (&connection_name, link.as_ref()) {
            (Some(name), Some(link)) if !link.database.is_empty() => format!("{name} · {}", link.database),
            (Some(name), _) => name.clone(),
            _ => "None".into(),
        };
        let servers_value = match (data.on_defaults, data.servers_on.len()) {
            (_, 0) => "None on".to_string(),
            (true, on) => format!("{on} on"),
            (false, on) => format!("{on} of {} on", data.library.len()),
        };
        let rules = self.hub.read().project_rules(&row.folder);
        let rule_lines = rules.lines().filter(|line| !line.trim().is_empty()).count();
        let rules_value = if rule_lines == 0 { "Global rules only".to_string() } else { format!("{rule_lines} lines") };
        let go_to = |tab: ProjectTab| move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            this.project_filters.tab = tab;
            cx.notify();
        };
        let lines = [
            (OverviewLine { id: "overview-remote", label: "Remote server", value: server_value, this_project: connector.is_some(), warning: dot == Dot::Failed }, ProjectTab::Connections),
            (OverviewLine { id: "overview-database", label: "Database", value: database_value, this_project: connection_name.is_some(), warning: false }, ProjectTab::Connections),
            (OverviewLine { id: "overview-mcp", label: "MCP servers", value: servers_value, this_project: !data.on_defaults, warning: false }, ProjectTab::Connections),
            (OverviewLine { id: "overview-ai", label: "AI account", value: self.agent_with_model(link.as_ref()), this_project: link.as_ref().is_some_and(|link| link.default_model.is_some()), warning: false }, ProjectTab::AiRules),
            (OverviewLine { id: "overview-rules", label: "Rules", value: rules_value, this_project: rule_lines > 0, warning: false }, ProjectTab::AiRules),
        ];
        let mut card = group_box(cx);
        for (index, (line, tab)) in lines.into_iter().enumerate() {
            card = card.child(self.render_overview_line(line, index == 0, go_to(tab), cx));
        }
        let workspace = OverviewLine { id: "overview-workspace", label: "Workspace", value: row.workspace.clone().unwrap_or_else(|| "None".into()), this_project: row.workspace.is_some(), warning: false };
        card = card.child(self.render_overview_line(workspace, false, |this, _, cx| this.open_settings(SettingsTab::Workspaces, cx), cx));
        v_flex()
            .gap_2()
            .child(v_flex().gap_0p5().child(ui::kit::settings::settings_section_label("What this project uses", cx)).child(div().text_xs().text_color(theme.muted_foreground).child("Click a line to change it.")))
            .child(card)
            .child(div().text_xs().text_color(theme.muted_foreground).child("Default follows your global settings. This project is set only here."))
    }

    /// Model for new threads in this project (AI & rules tab).
    pub(super) fn render_project_model(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let data = self.project_filters.data.as_ref().expect("page data loaded");
        let model_link = data.link.clone().unwrap_or_else(|| ProjectLink { local_root: row.folder.clone(), name: short_folder_name(&row.folder), auto_backup: true, ..Default::default() });
        let known_models: Vec<(String, String)> = {
            let hub = self.hub.read();
            let mut models: Vec<(String, String)> = Vec::new();
            for model in hub.threads.iter().filter(|thread| thread.agent_index == hub.default_agent).flat_map(|thread| thread.models.iter()) {
                if !models.contains(model) {
                    models.push(model.clone());
                }
            }
            models
        };
        let current = model_link.default_model.as_ref().map(|id| known_models.iter().find(|(known, _)| known == id).map(|(_, name)| name.clone()).unwrap_or_else(|| id.clone())).unwrap_or_else(|| "Account default".into());
        let view = cx.entity();
        let picker = Button::new("project-model").outline().label(current).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let mut menu = menu.item(PopupMenuItem::new("Account default").checked(model_link.default_model.is_none()).on_click({
                let (view, changed) = (view.clone(), ProjectLink { default_model: None, ..model_link.clone() });
                move |_, _, cx| view.update(cx, |this, cx| this.save_project_link(changed.clone(), cx))
            }));
            if known_models.is_empty() {
                menu = menu.label("Open a thread to list models");
            }
            for (id, name) in known_models.iter().cloned() {
                let (view, changed) = (view.clone(), ProjectLink { default_model: Some(id.clone()), ..model_link.clone() });
                menu = menu.item(PopupMenuItem::new(name).checked(model_link.default_model.as_deref() == Some(id.as_str())).on_click(move |_, _, cx| view.update(cx, |this, cx| this.save_project_link(changed.clone(), cx))));
            }
            ui::picker_menu(menu)
        });
        let account = Button::new("project-accounts").ghost().label("Accounts…").on_click(cx.listener(|this, _, _, cx| this.open_settings(SettingsTab::Accounts, cx)));
        let rows = group_box(cx)
            .child(super::page_row("Account", "New threads use your default account.", h_flex().gap_2().items_center().child(super::value_text(self.agent_with_model(None), cx)).child(account), true, cx))
            .child(super::page_row("Model", "For new threads in this project.", picker, false, cx));
        super::page_section("AI account", "", None, rows, cx)
    }
}
