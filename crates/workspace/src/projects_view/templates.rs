//! Project templates in Settings → Projects: the Templates tab, the apply dialog (also the "Start from template"
//! offer when a project is added), and the template editor. The logic lives in `agent::project_templates`.

use gpui_kit::component::scroll::ScrollableElement as _;
use std::rc::Rc;

use agent::project_templates::{self, ApplyPlan, ProjectTemplate};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};
use office::{Connector, ProjectLink};
use ui::kit::settings::{LineTone, settings_card, settings_line, settings_list_row, settings_row};

use super::{ProjectRow, page_section};
use crate::dialogs::{dialog_button, quiet_button};
use crate::settings_kit::CONTROL_HEIGHT;
use crate::{MiraiWindow, NoticeExt as _};

type PickFn = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// A dropdown button over (value, label) options; `current` is the ticked value.
fn option_picker(id: &'static str, label: String, current: String, options: Vec<(String, String)>, on_pick: PickFn) -> impl IntoElement {
    Button::new(id).outline().h(CONTROL_HEIGHT).label(label).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
        let mut menu = menu;
        for (value, text) in &options {
            let checked = *value == current;
            let (value, on_pick) = (value.clone(), on_pick.clone());
            menu = menu.item(PopupMenuItem::new(text.clone()).checked(checked).on_click(move |_, window, cx| on_pick(value.clone(), window, cx)));
        }
        ui::picker_menu(menu)
    })
}

fn label_of(options: &[(String, String)], value: &str) -> String {
    options.iter().find(|(option, _)| option == value).map(|(_, label)| label.clone()).unwrap_or_else(|| options.first().map(|(_, label)| label.clone()).unwrap_or_default())
}

fn template_summary(template: &ProjectTemplate) -> String {
    let rule_lines = template.rules.lines().filter(|line| !line.trim().is_empty()).count();
    format!("{} MCP servers · {} rule lines · upload on save {} · pull on open {}", template.mcp_servers.len(), rule_lines, on_off(template.upload_on_save), on_off(template.pull_on_open))
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn connector_options(connectors: &[Connector], none_label: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), none_label.to_string())).chain(connectors.iter().map(|connector| (connector.id.clone(), connector.name.clone()))).collect()
}

struct ApplyState {
    folder: String,
    templates: Vec<ProjectTemplate>,
    selected_id: String,
    connector_choice: String,
    connectors: Vec<Connector>,
    library: Vec<String>,
    existing_link: Option<ProjectLink>,
    applied: Option<Vec<String>>,
}

impl ApplyState {
    fn selected(&self) -> Option<&ProjectTemplate> {
        self.templates.iter().find(|template| template.id == self.selected_id)
    }

    fn plan(&self) -> Option<ApplyPlan> {
        let template = self.selected()?;
        Some(project_templates::plan_apply(template, &self.folder, self.existing_link.as_ref(), &self.connector_choice, &self.library, &self.connectors))
    }
}

struct EditorState {
    servers: Vec<(String, bool)>,
    upload_on_save: bool,
    pull_on_open: bool,
    connector_id: String,
    mysql_connection: String,
    agent_id: String,
}

/// What the template editor lists, read from disk off the UI thread.
struct EditorChoices {
    library: Vec<String>,
    connectors: Vec<Connector>,
    mysql_options: Vec<(String, String)>,
}

fn load_editor_choices() -> EditorChoices {
    EditorChoices {
        library: agent::mcp_router::load().into_iter().map(|entry| entry.name).collect(),
        connectors: office::connection::connectors(),
        mysql_options: std::iter::once((String::new(), "None".to_string())).chain(office::mysql::load().into_iter().map(|connection| (connection.id, connection.name))).collect(),
    }
}

pub(super) fn field(label: &str, control: impl IntoElement, cx: &App) -> Div {
    v_flex().gap_1().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(label.to_string())).child(control)
}

pub(super) fn tick_row(id: impl Into<ElementId>, checked: bool, label: String, on_change: impl Fn(bool, &mut App) + 'static) -> Div {
    h_flex().gap_2().items_center().child(Checkbox::new(id).checked(checked).on_click(move |checked, window, cx| {
        on_change(*checked, cx);
        window.refresh();
    })).child(div().text_sm().min_w_0().truncate().child(label))
}

/// After a project is added (from a background task): opens the "Start from template" dialog in the active window.
pub(crate) fn offer_templates(this: &WeakEntity<MiraiWindow>, folder: String, cx: &mut AsyncApp) {
    let Some(window) = cx.update(|app| app.active_window()) else { return };
    let this = this.clone();
    let _ = cx.update(|app| {
        let _ = window.update(app, |_, window, app| {
            let _ = this.update(app, |this, cx| this.open_start_from_template(folder, window, cx));
        });
    });
}

impl MiraiWindow {
    pub(super) fn render_project_templates(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let templates = project_templates::all();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, template) in templates.iter().enumerate() {
            let (apply_id, edit_template, delete_id) = (template.id.clone(), template.clone(), template.id.clone());
            let folder = row.folder.clone();
            let apply = Button::new(("template-apply", index)).outline().h(CONTROL_HEIGHT).label("Apply").on_click(cx.listener(move |this, _, window, cx| this.open_apply_template(folder.clone(), apply_id.clone(), window, cx)));
            let edit_label = if template.builtin { "Copy & edit" } else { "Edit" };
            let edit = Button::new(("template-edit", index)).outline().h(CONTROL_HEIGHT).label(edit_label).on_click(cx.listener(move |this, _, window, cx| this.open_template_editor(edit_template.clone(), window, cx)));
            let delete = (!template.builtin).then(|| {
                Button::new(("template-delete", index)).ghost().h(CONTROL_HEIGHT).text_color(cx.theme().danger).label("Delete").on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(error) = project_templates::delete_user(&delete_id) {
                        this.hub.read_notice(format!("Could not delete the template: {error:#}"));
                    }
                    cx.notify();
                }))
            });
            let lines = vec![settings_line(template_summary(template), LineTone::Muted, cx)];
            let title = if template.builtin { format!("{} · built in", template.name) } else { template.name.clone() };
            rows.push(settings_list_row(None, title, lines, h_flex().gap_2().child(apply).child(edit).children(delete), cx).into_any_element());
        }
        let save_folder = row.folder.clone();
        let save_current = Button::new("template-save-current").outline().h(CONTROL_HEIGHT).label("Save this project").on_click(cx.listener(move |this, _, window, cx| this.open_save_current_as_template(save_folder.clone(), window, cx)));
        let new_template = Button::new("template-new").ghost().h(CONTROL_HEIGHT).label("New").icon(ui::mirai_icon("plus")).on_click(cx.listener(|this, _, window, cx| this.open_template_editor(ProjectTemplate::default(), window, cx)));
        let actions = h_flex().gap_2().child(new_template).child(save_current).into_any_element();
        page_section("Templates", "A saved setup you apply to a project in one go: MCP servers, rules, server, database and editor settings.", Some(actions), settings_card(rows, cx), cx)
    }

    /// Applies the plan: link and MCP files, then rules and default agent through the hub.
    fn apply_template_plan(&mut self, folder: &str, plan: &ApplyPlan, cx: &mut Context<Self>) -> anyhow::Result<()> {
        project_templates::apply_files(folder, plan)?;
        if let Some(rules) = &plan.rules {
            self.hub.send(HubCall::Project(ProjectCall::SetRules { folder: folder.to_string(), rules: rules.clone() }));
        }
        if let Some(agent_id) = &plan.agent_id {
            self.hub.send(HubCall::SetDefaultAgent { agent_id: agent_id.clone() });
        }
        self.reload_project_page(cx);
        Ok(())
    }

    /// "Start from template" after a project is added: the same dialog with no template chosen yet.
    pub(crate) fn open_start_from_template(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        self.project_filters.chosen = Some(folder.clone());
        self.open_apply_template(folder, String::new(), window, cx);
    }

    pub(super) fn open_apply_template(&mut self, folder: String, template_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|_| ApplyState {
            existing_link: office::connection::link_for_project(&folder),
            folder,
            templates: project_templates::all(),
            selected_id: template_id,
            connector_choice: String::new(),
            connectors: office::connection::connectors(),
            library: agent::mcp_router::load().into_iter().map(|entry| entry.name).collect(),
            applied: None,
        });
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let snapshot = state.read(cx);
            let folder_name = crate::short_folder_name(&snapshot.folder);
            let mut body = v_flex().gap_3().child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("Project: {folder_name}")));
            let mut footer = h_flex().gap_2().justify_end();
            if let Some(applied) = &snapshot.applied {
                body = body.child(div().text_sm().child("Applied. This was set:"));
                for line in applied {
                    body = body.child(div().text_sm().text_color(theme.muted_foreground).child(line.clone()));
                }
                footer = footer.child(dialog_button("template-done", "Done").primary().on_click(|_, window, cx| window.close_dialog(cx)));
            } else {
                let template_options: Vec<(String, String)> = std::iter::once((String::new(), "None".to_string())).chain(snapshot.templates.iter().map(|template| (template.id.clone(), template.name.clone()))).collect();
                let template_label = label_of(&template_options, &snapshot.selected_id);
                let pick_state = state.clone();
                let template_picker = option_picker(
                    "template-pick",
                    template_label,
                    snapshot.selected_id.clone(),
                    template_options,
                    Rc::new(move |value, window, cx| {
                        pick_state.update(cx, |state, _| {
                            state.selected_id = value;
                            state.connector_choice.clear();
                        });
                        window.refresh();
                    }),
                );
                let mut rows = vec![settings_row("Template", "Start this project from a saved setup.", template_picker, cx).into_any_element()];
                if let Some(template) = snapshot.selected() {
                    let none_label = if template.connector_id.is_empty() { "Not set" } else { "Template's server" };
                    let options = connector_options(&snapshot.connectors, none_label);
                    let server_state = state.clone();
                    let server_picker = option_picker(
                        "template-server",
                        label_of(&options, &snapshot.connector_choice),
                        snapshot.connector_choice.clone(),
                        options,
                        Rc::new(move |value, window, cx| {
                            server_state.update(cx, |state, _| state.connector_choice = value);
                            window.refresh();
                        }),
                    );
                    rows.push(settings_row("Server", "Pick the live server for this project.", server_picker, cx).into_any_element());
                }
                body = body.child(settings_card(rows, cx));
                if let Some(plan) = snapshot.plan() {
                    body = body.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Applying will set:"));
                    for line in &plan.summary {
                        body = body.child(div().text_sm().text_color(theme.muted_foreground).child(line.clone()));
                    }
                }
                let can_apply = snapshot.selected().is_some();
                let (apply_state, apply_view) = (state.clone(), view.clone());
                footer = footer
                    .child(quiet_button("template-skip", "Skip").on_click(|_, window, cx| window.close_dialog(cx)))
                    .child(dialog_button("template-apply-now", "Apply").primary().disabled(!can_apply).on_click(move |_, window, cx| {
                        let Some(plan) = apply_state.read(cx).plan() else { return };
                        let folder = apply_state.read(cx).folder.clone();
                        let result = apply_view.update(cx, |this, cx| this.apply_template_plan(&folder, &plan, cx));
                        match result {
                            Ok(()) => apply_state.update(cx, |state, _| state.applied = Some(plan.summary.clone())),
                            Err(error) => apply_view.update(cx, |this, _| this.hub.read_notice(format!("Could not apply the template: {error:#}"))),
                        }
                        window.refresh();
                    }));
            }
            dialog.title("Start from template").w(px(480.)).child(body).footer(footer)
        });
    }

    pub(super) fn open_save_current_as_template(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let link = office::connection::link_for_project(&folder);
        let assigned: Vec<String> = agent::project_mcp::servers_for(&folder).into_iter().map(|entry| entry.name).collect();
        let groups = agent::worker_mirai_tools::groups_for(&folder);
        let mirai_servers = project_templates::MIRAI_SERVERS.iter().filter(|(_, group)| groups.iter().any(|on| on == group)).map(|(name, _)| name.to_string());
        let servers: Vec<String> = mirai_servers.chain(assigned).collect();
        let rules = self.hub.read().project_rules(&folder);
        let agent_id = {
            let hub = self.hub.read();
            (hub.default_agent < hub.pool.agent_count()).then(|| hub.pool.agent(hub.default_agent).spec.id.clone()).unwrap_or_default()
        };
        let name = format!("{} setup", crate::short_folder_name(&folder));
        let seed = project_templates::from_project(&name, link.as_ref(), servers, &rules, &agent_id);
        self.open_template_editor(seed, window, cx);
    }

    /// New, edit, copy of a built-in, or "save this project": all one dialog over a seed template.
    pub(super) fn open_template_editor(&mut self, seed: ProjectTemplate, window: &mut Window, cx: &mut Context<Self>) {
        let work = cx.background_executor().spawn(async { load_editor_choices() });
        cx.spawn_in(window, async move |this, cx| {
            let choices = work.await;
            let _ = this.update_in(cx, |this, window, cx| this.show_template_editor(seed, choices, window, cx));
        })
        .detach();
    }

    fn show_template_editor(&mut self, seed: ProjectTemplate, choices: EditorChoices, window: &mut Window, cx: &mut Context<Self>) {
        let EditorChoices { library, connectors, mysql_options } = choices;
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Template name").default_value(seed.name.clone()));
        let rules_input = cx.new(|cx| TextareaState::new(window, cx).rows(7).placeholder("One rule per line").default_value(seed.rules.clone()));
        let database_input = cx.new(|cx| InputState::new(window, cx).placeholder("Database name (optional)").default_value(seed.database.clone()));
        let model_input = cx.new(|cx| InputState::new(window, cx).placeholder("Model (optional)").default_value(seed.model.clone()));
        let mut names: Vec<String> = project_templates::MIRAI_SERVERS.iter().map(|(name, _)| name.to_string()).chain(library).collect();
        for name in &seed.mcp_servers {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        let servers = names.into_iter().map(|name| (seed.mcp_servers.contains(&name), name)).map(|(on, name)| (name, on)).collect();
        let state = cx.new(|_| EditorState {
            servers,
            upload_on_save: seed.upload_on_save,
            pull_on_open: seed.pull_on_open,
            connector_id: seed.connector_id.clone(),
            mysql_connection: seed.mysql_connection.clone(),
            agent_id: seed.agent_id.clone(),
        });
        let agent_options: Vec<(String, String)> = {
            let hub = self.hub.read();
            std::iter::once((String::new(), "Leave unchanged".to_string())).chain((0..hub.pool.agent_count()).map(|index| (hub.pool.agent(index).spec.id.clone(), hub.agent_name(index)))).collect()
        };
        let view = cx.entity();
        let title = if seed.builtin { "Copy built-in template" } else if seed.name.is_empty() { "New template" } else { "Template" };
        window.open_dialog(cx, move |dialog, _, cx| {
            let snapshot = state.read(cx);
            let (upload_on_save, pull_on_open) = (snapshot.upload_on_save, snapshot.pull_on_open);
            let mut server_list = v_flex().gap_1();
            for (index, (name, on)) in snapshot.servers.iter().enumerate() {
                let state = state.clone();
                server_list = server_list.child(tick_row(("template-server-tick", index), *on, name.clone(), move |checked, cx| state.update(cx, |state, _| state.servers[index].1 = checked)));
            }
            let picker = |id: &'static str, current: &str, options: &Vec<(String, String)>, apply: fn(&mut EditorState, String)| {
                let state = state.clone();
                option_picker(id, label_of(options, current), current.to_string(), options.clone(), Rc::new(move |value, window, cx| {
                    state.update(cx, |state, _| apply(state, value));
                    window.refresh();
                }))
            };
            let server_options = connector_options(&connectors, "Pick when applying");
            let server_picker = picker("template-editor-server", &snapshot.connector_id, &server_options, |state, value| state.connector_id = value);
            let mysql_picker = picker("template-editor-mysql", &snapshot.mysql_connection, &mysql_options, |state, value| state.mysql_connection = value);
            let agent_picker = picker("template-editor-agent", &snapshot.agent_id, &agent_options, |state, value| state.agent_id = value);
            let (upload_state, pull_state) = (state.clone(), state.clone());
            let form = v_flex()
                .id("template-editor-form")
                .gap_3()
                .max_h(px(520.))
                .overflow_y_scrollbar()
                .child(field("Name", Input::new(&name_input).h(CONTROL_HEIGHT), cx))
                .child(field("MCP servers", server_list, cx))
                .child(field("Project rules", Textarea::new(&rules_input), cx))
                .child(field("Server", server_picker, cx))
                .child(field("Database connection", mysql_picker, cx))
                .child(field("Database", Input::new(&database_input).h(CONTROL_HEIGHT), cx))
                .child(tick_row("template-upload-on-save", upload_on_save, "Upload on save".into(), move |checked, cx| upload_state.update(cx, |state, _| state.upload_on_save = checked)))
                .child(tick_row("template-pull-on-open", pull_on_open, "Pull on open".into(), move |checked, cx| pull_state.update(cx, |state, _| state.pull_on_open = checked)))
                .child(field("Default agent", agent_picker, cx))
                .child(field("Model", Input::new(&model_input).h(CONTROL_HEIGHT), cx));
            let (save_state, save_view, seed, inputs) = (state.clone(), view.clone(), seed.clone(), (name_input.clone(), rules_input.clone(), database_input.clone(), model_input.clone()));
            let footer = h_flex()
                .gap_2()
                .justify_end()
                .child(quiet_button("template-editor-cancel", "Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                .child(dialog_button("template-editor-save", "Save").primary().on_click(move |_, window, cx| {
                    let (name_input, rules_input, database_input, model_input) = &inputs;
                    let name = name_input.read(cx).value().trim().to_string();
                    if name.is_empty() {
                        save_view.update(cx, |this, _| this.hub.read_notice("Give the template a name.".into()));
                        return;
                    }
                    let editor = save_state.read(cx);
                    let template = ProjectTemplate {
                        id: seed.id.clone(),
                        name,
                        builtin: false,
                        mcp_servers: editor.servers.iter().filter(|(_, on)| *on).map(|(name, _)| name.clone()).collect(),
                        rules: rules_input.read(cx).value().trim().to_string(),
                        connector_id: editor.connector_id.clone(),
                        mysql_connection: editor.mysql_connection.clone(),
                        database: database_input.read(cx).value().trim().to_string(),
                        upload_on_save: editor.upload_on_save,
                        pull_on_open: editor.pull_on_open,
                        agent_id: editor.agent_id.clone(),
                        model: model_input.read(cx).value().trim().to_string(),
                    };
                    let result = project_templates::save_user(&template);
                    save_view.update(cx, |this, cx| {
                        if let Err(error) = &result {
                            this.hub.read_notice(format!("Could not save the template: {error:#}"));
                        }
                        cx.notify();
                    });
                    if result.is_ok() {
                        window.close_dialog(cx);
                    }
                }));
            dialog.title(title).w(px(480.)).child(form).footer(footer)
        });
    }
}
