//! Settings → MCP servers: Mirai's own servers (built in, no delete), then the ones in ~/.mirai/mcp.json with a
//! quiet status line, tools count, enable switch and the projects that use them. "Add server" writes the file.
//! Show tools lists a server's tools; on an added server, click a tool to hide it from agents (`blockedTools`).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use paths::mirai_servers::{self, MiraiServer};
use serde_json::{Map, Value, json};
use ui::kit::settings::{settings_card, settings_page_header, settings_row, settings_section};

use crate::MiraiWindow;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list, segment, segment_track};
use ui::kit::accounts::figure_card;
use crate::mcp_config;
use crate::mcp_servers_cards::card_grid;

/// Width of the group label column inside an opened server.
const GROUP_LABEL_WIDTH: Pixels = px(130.);
const SHEET_WIDTH: Pixels = px(520.);

/// (name, description) of Mirai's own tools on one server.
pub(crate) fn mirai_tools_on(server: &MiraiServer) -> Vec<(String, String)> {
    let all = mirai_mcp::tool_list().as_array().cloned().unwrap_or_default();
    let text_of = |tool: &Value, key: &str| tool.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    all.iter().filter(|tool| mirai_servers::server_of(&text_of(tool, "name")) == server.path).map(|tool| (text_of(tool, "name"), text_of(tool, "description"))).collect()
}

/// The main server is long, so it is split into the jobs a leader does; the others are one group each.
fn group_of(server: &MiraiServer, tool: &str) -> &'static str {
    if !server.path.is_empty() {
        return "Tools";
    }
    if tool.starts_with("agent") || tool.starts_with("task_") || tool.starts_with("chain_") {
        "Workers"
    } else if tool.starts_with("thread") {
        "Threads"
    } else if tool.starts_with("review_") || tool == "scorecard" {
        "Review"
    } else {
        "Projects"
    }
}

pub(crate) fn grouped(server: &MiraiServer, tools: Vec<(String, String)>) -> Vec<(&'static str, Vec<(String, String)>)> {
    let mut groups: Vec<(&'static str, Vec<(String, String)>)> = Vec::new();
    for tool in tools {
        let group = group_of(server, &tool.0);
        match groups.iter_mut().find(|(name, _)| *name == group) {
            Some((_, members)) => members.push(tool),
            None => groups.push((group, vec![tool])),
        }
    }
    groups
}

pub(crate) fn tool_chip(id: SharedString, name: String, description: String, blocked: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let tip = if description.is_empty() { name.clone() } else { description };
    h_flex()
        .id(id)
        .h(px(22.))
        .px_2()
        .items_center()
        .rounded(theme.radius)
        .text_size(ui::kit::tokens::text_ui_sm(cx))
        .when(blocked, |chip| chip.bg(theme.danger.opacity(0.10)).text_color(theme.danger).line_through())
        .when(!blocked, |chip| chip.bg(theme.secondary).text_color(theme.foreground))
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
        .child(name)
}

pub(crate) fn group_row(label: &'static str, chips: Div, cx: &App) -> Div {
    h_flex().w_full().items_start().gap_4().child(div().w(GROUP_LABEL_WIDTH).flex_none().pt_0p5().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().foreground).child(label)).child(chips)
}

/// Projects that use an added server: all of them when it is on by default, else those that picked it.
fn used_by_projects(server: &agent::mcp_router::ServerEntry, projects: &[(String, String)]) -> Vec<String> {
    let uses = |folder: &str| match agent::project_mcp::assigned(folder) {
        Some(names) => names.contains(&server.name),
        None => !server.disabled,
    };
    let users: Vec<String> = projects.iter().filter(|(folder, _)| uses(folder)).map(|(_, name)| name.clone()).collect();
    if !projects.is_empty() && users.len() == projects.len() { vec!["All projects".into()] } else { users }
}

pub(crate) fn server_target(server: &agent::mcp_router::ServerEntry) -> String {
    match &server.kind {
        agent::mcp_router::ServerKind::Stdio { command, args, .. } => format!("{command} {}", args.join(" ")),
        agent::mcp_router::ServerKind::Http { url, .. } => url.clone(),
    }
}

/// The server being added or edited, in the sheet.
struct McpForm {
    editing: Option<String>,
    name: Entity<InputState>,
    command: Entity<InputState>,
    args: Entity<InputState>,
    url: Entity<InputState>,
    env: Entity<TextareaState>,
    is_url: bool,
    global: bool,
    error: Option<String>,
}

impl McpForm {
    fn new(server: Option<&agent::mcp_router::ServerEntry>, window: &mut Window, cx: &mut App) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut App| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let form = Self {
            editing: server.map(|server| server.name.clone()),
            name: input("my-server", window, cx),
            command: input("npx", window, cx),
            args: input("-y @modelcontextprotocol/server-everything", window, cx),
            url: input("https://example.com/mcp", window, cx),
            env: cx.new(|cx| TextareaState::new(window, cx).rows(4).placeholder("API_KEY=secret:my-key\nREGION=eu")),
            is_url: false,
            global: true,
            error: None,
        };
        let Some(server) = server else { return form };
        let (command, args, url, env_lines, is_url) = match &server.kind {
            agent::mcp_router::ServerKind::Stdio { command, args, env } => (command.clone(), mcp_config::join_args(args), String::new(), mcp_config::env_lines(env), false),
            agent::mcp_router::ServerKind::Http { url, headers } => (String::new(), String::new(), url.clone(), mcp_config::env_lines(headers), true),
        };
        form.name.update(cx, |input, cx| input.set_value(server.name.clone(), window, cx));
        form.command.update(cx, |input, cx| input.set_value(command, window, cx));
        form.args.update(cx, |input, cx| input.set_value(args, window, cx));
        form.url.update(cx, |input, cx| input.set_value(url, window, cx));
        form.env.update(cx, |input, cx| input.set_value(env_lines, window, cx));
        Self { is_url, global: !server.disabled, ..form }
    }

    fn spec(&self, cx: &App) -> Result<(String, Value), String> {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let name = text(&self.name);
        if name.is_empty() || name.contains(['/', ' ']) {
            return Err("Give it a short name without spaces.".into());
        }
        let env = mcp_config::parse_env(&self.env.read(cx).value());
        let mut spec = Map::new();
        if self.is_url {
            let url = text(&self.url);
            if url.is_empty() {
                return Err("Enter the server URL.".into());
            }
            spec.insert("url".into(), json!(url));
            if !env.is_empty() {
                spec.insert("headers".into(), json!(env));
            }
        } else {
            let command = text(&self.command);
            if command.is_empty() {
                return Err("Enter the command to run.".into());
            }
            spec.insert("command".into(), json!(command));
            spec.insert("args".into(), json!(mcp_config::split_args(&text(&self.args))));
            if !env.is_empty() {
                spec.insert("env".into(), json!(env));
            }
        }
        spec.insert("disabled".into(), json!(!self.global));
        Ok((name, Value::Object(spec)))
    }
}

impl MiraiWindow {
    pub(crate) fn render_mcp_servers(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let projects = self.project_choices();
        let built_in_cards: Vec<AnyElement> = mirai_servers::SERVERS.iter().map(|server| self.render_mirai_server_card(server, cx)).collect();
        let servers = agent::mcp_router::load();
        let figures = self.render_mcp_figures(&servers, cx);
        let mut added_cards: Vec<AnyElement> = Vec::new();
        for server in servers {
            let used = used_by_projects(&server, &projects);
            added_cards.push(self.render_added_server_card(server, used, cx));
        }
        let added: AnyElement = if added_cards.is_empty() {
            let add_first = Button::new("mcp-first").outline().h(CONTROL_HEIGHT).label("Add server").on_click(cx.listener(|this, _, window, cx| this.open_mcp_sheet(None, window, cx)));
            empty_list("plug", "No servers of your own yet.", Some(add_first.into_any_element()), cx).into_any_element()
        } else {
            card_grid(added_cards).into_any_element()
        };
        let add_button = Button::new("mcp-add").primary().h(CONTROL_HEIGHT).label("Add server").icon(ui::mirai_icon("plus")).on_click(cx.listener(|this, _, window, cx| this.open_mcp_sheet(None, window, cx)));
        let open_file = Button::new("open-mcp-file").outline().h(CONTROL_HEIGHT).label("Open mcp.json").icon(ui::mirai_icon("file-text")).on_click(cx.listener(|this, _, window, cx| {
            agent::mcp_router::ensure_config_file();
            this.open_file(paths::mcp_file(), window, cx);
        }));
        let actions = h_flex().gap_2().items_center().flex_wrap().child(open_file).child(add_button);
        v_flex()
            .gap_6()
            .child(settings_page_header("MCP servers", "Tools every agent Mirai starts can use. A project can pick its own list.", actions, cx))
            .child(figures)
            .child(settings_section("Your servers", "", added, cx))
            .child(settings_section("Built in", "Mirai's own servers. They cannot be removed.", card_grid(built_in_cards), cx))
    }

    fn render_mcp_figures(&self, servers: &[agent::mcp_router::ServerEntry], cx: &App) -> Div {
        let on = servers.iter().filter(|server| !server.disabled).count();
        let listed: Vec<usize> = servers.iter().filter_map(|server| agent::mcp_router::cached_tools(&server.name)).map(|tools| tools.len()).collect();
        let mut figures = h_flex()
            .w_full()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(figure_card(servers.len().to_string(), "servers", None, "in ~/.mirai/mcp.json".into(), cx))
            .child(figure_card(on.to_string(), "on", None, format!("{} turned off", servers.len() - on), cx));
        if !listed.is_empty() {
            figures = figures.child(figure_card(listed.iter().sum::<usize>().to_string(), "tools", None, format!("from {} listed servers", listed.len()), cx));
        }
        figures
    }

    pub(crate) fn toggle_mcp_row(&mut self, name: &str, cx: &mut Context<Self>) {
        if !self.expanded_mcp_servers.remove(name) {
            self.expanded_mcp_servers.insert(name.to_string());
        }
        cx.notify();
    }

    pub(crate) fn list_mcp_tools(&mut self, server: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = hub.call(hub::HubCall::ListMcpTools { server }).await;
            let _ = this.update(cx, |this, cx| {
                let problem = match answer {
                    Ok(answer) => answer.get("error").and_then(Value::as_str).map(String::from),
                    Err(error) => Some(error.to_string()),
                };
                if let Some(problem) = problem {
                    this.hub.read().notice.replace(format!("could not list tools: {problem}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn confirm_remove_mcp(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let (view, name) = (view.clone(), name.clone());
            dialog
                .title(format!("Remove {name}?"))
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("It is removed from ~/.mirai/mcp.json for every project."))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("mcp-remove-cancel").outline().label("Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("mcp-remove-confirm").danger().label("Remove").on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            let name = name.clone();
                            view.update(cx, |this, cx| {
                                if let Err(error) = mcp_config::remove_server(&name) {
                                    this.hub.read().notice.replace(format!("could not remove {name}: {error:#}"));
                                }
                                cx.notify();
                            });
                        })),
                )
        });
    }

    pub(crate) fn open_mcp_sheet(&mut self, server: Option<agent::mcp_router::ServerEntry>, window: &mut Window, cx: &mut Context<Self>) {
        let form = cx.new(|cx| McpForm::new(server.as_ref(), window, cx));
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| fill_mcp_sheet(sheet, &form, &view, cx));
    }
}

fn type_buttons(form: &Entity<McpForm>, cx: &App) -> Div {
    let is_url = form.read(cx).is_url;
    let mut row = segment_track(cx);
    for (index, (label, url)) in [("Command", false), ("URL", true)].into_iter().enumerate() {
        let form = form.clone();
        row = row.child(segment(("mcp-type", index), is_url == url, cx).child(label).on_click(move |_, window, cx| {
            form.update(cx, |form, _| form.is_url = url);
            window.refresh();
        }));
    }
    row
}

fn scope_buttons(form: &Entity<McpForm>, cx: &App) -> Div {
    let global = form.read(cx).global;
    let mut row = segment_track(cx);
    for (index, (label, is_global)) in [("Global", true), ("Projects", false)].into_iter().enumerate() {
        let form = form.clone();
        row = row.child(segment(("mcp-scope", index), global == is_global, cx).child(label).on_click(move |_, window, cx| {
            form.update(cx, |form, _| form.global = is_global);
            window.refresh();
        }));
    }
    row
}

fn fill_mcp_sheet(sheet: Sheet, form_entity: &Entity<McpForm>, view: &Entity<MiraiWindow>, cx: &App) -> Sheet {
    let theme = cx.theme();
    let form = form_entity.read(cx);
    let title = if form.editing.is_some() { "Edit server" } else { "Add server" };
    let field = |label: &str, description: &str, input: &Entity<InputState>| settings_row(label.to_string(), description.to_string(), div().w(px(260.)).child(Input::new(input).h(CONTROL_HEIGHT)), cx).into_any_element();
    let mut rows = vec![field("Name", "", &form.name), settings_row("Type", "", type_buttons(form_entity, cx), cx).into_any_element()];
    if form.is_url {
        rows.push(field("URL", "", &form.url));
    } else {
        rows.push(field("Command", "", &form.command));
        rows.push(field("Arguments", "Separate with spaces.", &form.args));
    }
    rows.push(
        v_flex()
            .w_full()
            .py_2()
            .gap_1p5()
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(if form.is_url { "Headers" } else { "Environment variables" }))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("One KEY=value per line. Use secret:<name> to read a saved key."))
            .child(Textarea::new(&form.env))
            .into_any_element(),
    );
    rows.push(settings_row("Scope", if form.global { "On for every project." } else { "Off by default. Turn it on per project." }, scope_buttons(form_entity, cx), cx).into_any_element());
    let error = form.error.clone().map(|text| div().px_3().py_2().rounded(theme.radius).bg(theme.danger.opacity(0.1)).text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.danger).child(text));
    let body = v_flex().gap_6().pb_4().child(settings_section("Server", "", settings_card(rows, cx), cx)).children(error);
    let (save_form, save_view) = (form_entity.clone(), view.clone());
    let footer = h_flex()
        .w_full()
        .gap_2()
        .child(div().flex_1())
        .child(Button::new("mcp-sheet-cancel").outline().h(CONTROL_HEIGHT).label("Cancel").on_click(|_, window, cx| window.close_sheet(cx)))
        .child(Button::new("mcp-sheet-save").primary().h(CONTROL_HEIGHT).label("Save").on_click(move |_, window, cx| {
            let outcome = save_form.read(cx).spec(cx).and_then(|(name, spec)| mcp_config::write_server(save_form.read(cx).editing.as_deref(), &name, spec).map_err(|error| format!("{error:#}")));
            match outcome {
                Ok(()) => {
                    window.close_sheet(cx);
                    save_view.update(cx, |_, cx| cx.notify());
                }
                Err(message) => {
                    save_form.update(cx, |form, _| form.error = Some(message));
                    window.refresh();
                }
            }
        }));
    sheet.title(title).size(SHEET_WIDTH).child(body).footer(footer)
}
