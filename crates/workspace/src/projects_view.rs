//! Settings → Projects hub: the project name is a dropdown to switch projects; the page has tabs
//! (Overview, Connections, AI & rules, Memory, Checks). Archive and Remove sit in the ⋯ menu.

mod checks;
mod lessons;
mod overview;
mod templates;

pub(crate) use overview::ProjectTab;
pub(crate) use templates::offer_templates;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, ProjectCall};
use office::{Connection, Connector, ProjectLink};
use serde_json::Value;

use crate::settings_kit::{CONTROL_HEIGHT, empty_list};
use crate::settings_view::SettingsTab;
use crate::{MiraiWindow, NoticeExt as _, short_folder_name};

/// Files the page shows for the chosen project, read once when the choice changes (not on every frame).
struct PageData {
    folder: String,
    link: Option<ProjectLink>,
    connectors: Vec<Connector>,
    mysql_connections: Vec<(String, String)>,
    /// The project has `.vscode/sftp.json` (or remote-dir-diff.json) to import from.
    has_vscode_config: bool,
    library: Vec<String>,
    servers_on: Vec<String>,
    on_defaults: bool,
    groups_on: Vec<String>,
    /// All project links, for the summary line per project in the list.
    all_links: Vec<ProjectLink>,
}

impl PageData {
    fn load(folder: &str) -> Self {
        Self {
            all_links: office::connection::links(),
            folder: folder.to_string(),
            link: office::connection::link_for_project(folder),
            connectors: office::connection::connectors(),
            mysql_connections: office::mysql::load().into_iter().map(|connection| (connection.id, connection.name)).collect(),
            has_vscode_config: ["sftp.json", "remote-dir-diff.json"].iter().any(|name| std::path::Path::new(folder).join(".vscode").join(name).is_file()),
            library: agent::mcp_router::load().into_iter().map(|entry| entry.name).collect(),
            servers_on: agent::project_mcp::servers_for(folder).into_iter().map(|entry| entry.name).collect(),
            on_defaults: agent::project_mcp::assigned(folder).is_none(),
            groups_on: agent::worker_mirai_tools::groups_for(folder),
        }
    }
}

pub(crate) struct ProjectFilters {
    search: Entity<InputState>,
    /// The project the page shows; None = the one new threads open in.
    chosen: Option<String>,
    data: Option<PageData>,
    /// Folder the page last showed, so a reload of the same project keeps the Test result.
    shown_folder: String,
    remote_root: Entity<InputState>,
    backup_root: Entity<InputState>,
    ignore: Entity<InputState>,
    /// Result of the server row's Test: (ok, text).
    server_test: Option<(bool, String)>,
    /// Databases on the project's MySQL connection: (connection id, names or the error).
    databases: Option<(String, Result<Vec<String>, String>)>,
    tab: ProjectTab,
    /// All project links, read when the page data reloads (the list shows a summary per project).
    links: Vec<ProjectLink>,
    /// Last Test result per project folder, this session only.
    test_results: std::collections::HashMap<String, bool>,
    /// The project list built from the hub, with the hub change count it was built at.
    rows_cache: Option<(u64, std::rc::Rc<Vec<ProjectRow>>)>,
    /// Folder whose page data is loading in the background.
    loading_folder: Option<String>,
    /// The link inputs must be refilled from the page data on the next render (needs a window).
    inputs_stale: bool,
}

impl ProjectFilters {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut App| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        Self {
            search: input("Search projects", window, cx),
            chosen: None,
            data: None,
            shown_folder: String::new(),
            remote_root: input("/home/site/public_html/app", window, cx),
            backup_root: input("~/.mirai/backups", window, cx),
            ignore: input(".git, node_modules, _Memory", window, cx),
            server_test: None,
            databases: None,
            tab: ProjectTab::Overview,
            links: Vec::new(),
            test_results: std::collections::HashMap::new(),
            rows_cache: None,
            loading_folder: None,
            inputs_stale: false,
        }
    }

    fn fill_link_inputs(&self, link: Option<&ProjectLink>, window: &mut Window, cx: &mut App) {
        let link = link.cloned().unwrap_or_default();
        for (input, value) in [(&self.remote_root, link.remote_root), (&self.backup_root, link.backup_root), (&self.ignore, link.ignore.join(", "))] {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }

    /// The link with the typed remote root, backup folder and ignore list.
    fn typed_link(&self, link: &ProjectLink, cx: &App) -> ProjectLink {
        let value = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        ProjectLink {
            remote_root: value(&self.remote_root).trim_end_matches('/').to_string(),
            backup_root: value(&self.backup_root),
            ignore: value(&self.ignore).split(',').map(str::trim).filter(|entry| !entry.is_empty()).map(String::from).collect(),
            ..link.clone()
        }
    }

    pub fn search_input(&self) -> &Entity<InputState> {
        &self.search
    }
}

struct ProjectRow {
    folder: String,
    name: String,
    workspace: Option<String>,
    archived: bool,
    selected: bool,
    threads: u64,
}

impl ProjectRow {
    fn from_json(project: &Value) -> Self {
        let text = |key: &str| project.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        Self {
            folder: text("folder"),
            name: text("name"),
            workspace: project.get("workspace").and_then(Value::as_str).map(String::from),
            archived: project.get("archived").and_then(Value::as_bool).unwrap_or(false),
            selected: project.get("selected").and_then(Value::as_bool).unwrap_or(false),
            threads: project.get("threads").and_then(Value::as_u64).unwrap_or(0),
        }
    }
}

/// A hairline card of rows (Synara `SETTINGS_CARD`).
pub(crate) fn group_box(cx: &App) -> Div {
    ui::kit::settings::settings_card_frame(cx)
}

/// A labelled group: the label outside the card with small actions on its right, then the rows.
pub(crate) fn page_section(title: &str, description: &str, actions: Option<AnyElement>, rows: Div, cx: &App) -> Div {
    ui::kit::settings::settings_section_shell(title.to_string(), description.to_string(), actions, rows, cx)
}

/// One row: label (and muted description) on the left, control on the right; the control wraps under the text on narrow panes.
/// `first` skips the divider.
pub(crate) fn page_row(label: &str, description: &str, control: impl IntoElement, first: bool, cx: &App) -> Div {
    use ui::kit::tokens::{border, foreground, foreground_secondary, space, text_ui};
    h_flex()
        .w_full()
        .flex_wrap()
        .gap_x(space(2.5))
        .gap_y(space(2.))
        .px(space(4.))
        .py(space(2.))
        .min_h(px(52.))
        .items_center()
        .when(!first, |row| row.border_t_1().border_color(border(cx)))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(200.))
                .gap(space(0.5))
                .child(div().text_size(text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(foreground(cx)).child(label.to_string()))
                .when(!description.is_empty(), |column| column.child(div().text_size(text_ui(cx)).text_color(foreground_secondary(cx)).child(description.to_string()))),
        )
        .child(h_flex().flex_none().max_w_full().gap_2().items_center().child(control))
}

fn value_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().muted_foreground).max_w(px(320.)).truncate().child(text.into())
}

mod actions;
mod render;
mod sections;
mod lifecycle;
