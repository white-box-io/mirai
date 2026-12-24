//! The terminal launcher: shown when the Terminal pane has no tabs or "+" is pressed. Pick project, what runs,
//! the account and where, then "Open terminal". "Quick start" repeats one of the last four combinations.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ClaudePanel;
use crate::adapter::{self, LeaderAccount};
use crate::launcher_run::{self, RunKind};
use crate::terminal_recent::{self, RecentLaunch};
use crate::terminal_tabs::SessionProject;

actions!(claude_panel, [OpenLauncherTerminal]);

pub const LAUNCHER_CONTEXT: &str = "TerminalLauncher";

/// The window's ASCII picture drawn behind the launcher; the workspace sets it at start.
pub static LAUNCHER_BACKDROP: std::sync::OnceLock<fn(&App) -> Option<AnyElement>> = std::sync::OnceLock::new();

const LAUNCHER_MAX_WIDTH: Pixels = px(460.);
const ROW_HEIGHT: Pixels = px(44.);
const TRIGGER_MAX_WIDTH: Pixels = px(240.);

#[derive(Clone)]
pub(crate) struct LauncherChoice {
    project: Option<SessionProject>,
    run: RunKind,
    account: Option<LeaderAccount>,
    recent: Vec<RecentLaunch>,
}

type MenuEntry<T> = (String, bool, T);

fn choice_menu<T: Clone + 'static>(menu: PopupMenu, entries: &[MenuEntry<T>], view: &Entity<ClaudePanel>, apply: fn(&mut LauncherChoice, T)) -> PopupMenu {
    let mut menu = menu;
    for (label, chosen, value) in entries {
        let (view, value) = (view.clone(), value.clone());
        menu = menu.item(PopupMenuItem::new(label.clone()).checked(*chosen).on_click(move |_, _, cx| {
            view.update(cx, |panel, cx| {
                if let Some(choice) = panel.launcher.as_mut() {
                    apply(choice, value.clone());
                }
                cx.notify();
            });
        }));
    }
    ui::picker_menu(menu)
}

fn trigger_button(id: &'static str, icon: AnyElement, text: String, theme: &Theme) -> Button {
    let content = h_flex()
        .gap_2()
        .items_center()
        .min_w_0()
        .child(icon)
        .child(div().min_w_0().truncate().text_sm().child(text))
        .child(ui::mirai_icon("chevron-down").size(px(14.)).text_color(theme.muted_foreground));
    Button::new(id).outline().rounded(ui::kit::tokens::button_radius()).max_w(TRIGGER_MAX_WIDTH).child(content)
}

fn setting_row(icon_name: &'static str, label: &'static str, trigger: impl IntoElement, last: bool, theme: &Theme) -> Div {
    h_flex()
        .h(ROW_HEIGHT)
        .px_3()
        .gap_3()
        .items_center()
        .justify_between()
        .when(!last, |row| row.border_b_1().border_color(theme.border))
        .child(h_flex().gap_2().items_center().flex_none().child(ui::mirai_icon(icon_name).size(px(16.)).text_color(theme.muted_foreground)).child(div().text_sm().child(label)))
        .child(div().min_w_0().flex().justify_end().child(trigger))
}

fn account_label(account: &Option<LeaderAccount>) -> String {
    account.as_ref().map(|account| account.label.clone()).unwrap_or_else(|| "Main login".into())
}

fn same_folder(project: &Option<SessionProject>, other: &Option<SessionProject>) -> bool {
    project.as_ref().map(|(folder, _)| folder) == other.as_ref().map(|(folder, _)| folder)
}

impl ClaudePanel {
    /// Shows the launcher with the active project and the last used CLI preselected.
    pub(crate) fn show_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = LauncherChoice { project: self.current_project(), run: RunKind::Agent(self.leader_cli), account: None, recent: terminal_recent::load() };
        self.launcher = Some(choice);
        self.launcher_on_page = false;
        self.terminal_error = None;
        window.focus(&self.launcher_focus, cx);
        cx.notify();
    }

    fn choice_folder(&self, choice: &LauncherChoice) -> String {
        match &choice.project {
            Some((folder, _)) => folder.clone(),
            None => {
                let working_folder = self.hub.read().working_folder.clone();
                if working_folder.is_empty() { std::env::var("USERPROFILE").unwrap_or_default() } else { working_folder }
            }
        }
    }

    fn linked_server_name(&self, choice: &LauncherChoice) -> Option<String> {
        let connection = office::connection_for(&self.choice_folder(choice)).filter(|connection| connection.protocol_name() != "ftp")?;
        Some(office::connection::server_name(&connection.connector_id, &connection.host))
    }

    pub(crate) fn open_launcher_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(choice) = self.launcher.clone() {
            self.start_choice(&choice, window, cx);
        }
    }

    fn open_recent(&mut self, recent: &RecentLaunch, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = RunKind::from_key(&recent.run) else { return };
        let account = match (&run, &recent.account_id) {
            (RunKind::Agent(cli), Some(id)) => adapter::accounts_for(*cli).into_iter().find(|account| &account.id == id),
            _ => None,
        };
        let choice = LauncherChoice { project: recent.project.clone(), run, account, recent: Vec::new() };
        self.start_choice(&choice, window, cx);
    }

    /// Starts the chosen terminal. The launcher closes when a tab opened; on failure it stays with the error.
    fn start_choice(&mut self, choice: &LauncherChoice, window: &mut Window, cx: &mut Context<Self>) {
        let tabs_before = self.terminal_tabs.len();
        let folder = self.choice_folder(choice);
        let project_name = choice.project.as_ref().map(|(_, name)| name.clone()).unwrap_or_else(|| agent::projects::short_folder_name(&folder));
        match &choice.run {
            RunKind::Agent(cli) => {
                self.leader_cli = *cli;
                self.leader_account = choice.account.clone();
                self.new_terminal_tab_in(choice.project.clone(), window, cx);
            }
            RunKind::Ssh => self.start_ssh_choice(&project_name, &folder, window, cx),
            shell => match shell.shell_command(&folder) {
                Some((program, arguments)) => self.open_command_tab(format!("{project_name} · {}", shell.label(None)), program, arguments, folder, window, cx),
                None => self.terminal_error = Some(format!("{} is not installed", shell.label(None))),
            },
        }
        if self.terminal_tabs.len() > tabs_before {
            terminal_recent::remember(RecentLaunch {
                project: choice.project.clone(),
                run: choice.run.key(),
                account_id: choice.account.as_ref().map(|account| account.id.clone()),
                account_label: choice.account.as_ref().map(|account| account.label.clone()),
            });
        }
        if self.terminal_tabs.len() > tabs_before {
            self.launcher_on_page = false;
            self.announce_started_thread(cx);
        }
        cx.notify();
    }

    fn announce_started_thread(&mut self, cx: &mut Context<Self>) {
        let started = self.terminal_tabs.last().and_then(|tab| tab.thread_id.clone()).and_then(|thread_id| self.terminal_store.get(&thread_id));
        if let Some(thread) = started {
            cx.emit(crate::ClaudePanelEvent::TerminalThreadStarted(thread));
        }
    }

    fn start_ssh_choice(&mut self, project_name: &str, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = office::connection_for(folder).filter(|connection| connection.protocol_name() != "ftp") else {
            self.terminal_error = Some("This project is not linked to an SSH server".into());
            return;
        };
        let server = office::connection::server_name(&connection.connector_id, &connection.host);
        let title = format!("{project_name} · SSH · {server}");
        let arguments = office::connection::connection_ssh_arguments(&connection);
        self.open_command_tab(title, office::connection::SSH_PROGRAM.to_string(), arguments, connection.local_root.clone(), window, cx);
    }

    pub(crate) fn render_launcher(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(choice) = self.launcher.clone() else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let view = cx.entity();
        let server = self.linked_server_name(&choice);

        let project_entries: Vec<MenuEntry<Option<SessionProject>>> = self
            .hub
            .read()
            .project_choices()
            .into_iter()
            .map(|project| (project.1.clone(), same_folder(&Some(project.clone()), &choice.project), Some(project)))
            .collect();
        let project_name = choice.project.as_ref().map(|(_, name)| name.clone()).unwrap_or_else(|| "Working folder".into());
        let project_view = view.clone();
        let project_trigger = trigger_button("launcher-project", ui::mirai_icon("folder").size(px(16.)).text_color(theme.muted_foreground).into_any_element(), project_name, &theme)
            .dropdown_menu(move |menu, _, _| choice_menu(menu, &project_entries, &project_view, |choice, project| choice.project = project));

        let on_page = self.launcher_on_page;
        let run_entries: Vec<MenuEntry<RunKind>> = launcher_run::available_runs(server.is_some()).into_iter().filter(|run| !on_page || matches!(run, RunKind::Agent(_))).map(|run| (run.label(server.as_deref()), run == choice.run, run)).collect();
        let run_view = view.clone();
        let run_trigger = trigger_button("launcher-run", choice.run.icon(&theme), choice.run.label(server.as_deref()), &theme)
            .dropdown_menu(move |menu, _, _| choice_menu(menu, &run_entries, &run_view, |choice, run| {
                choice.run = run;
                choice.account = None;
            }));

        let accounts = match &choice.run {
            RunKind::Agent(cli) => adapter::accounts_for(*cli),
            _ => Vec::new(),
        };
        let account_row = (!accounts.is_empty()).then(|| {
            let chosen_id = choice.account.as_ref().map(|account| account.id.clone());
            let mut entries: Vec<MenuEntry<Option<LeaderAccount>>> = vec![("Main login".into(), chosen_id.is_none(), None)];
            entries.extend(accounts.into_iter().map(|account| (account.label.clone(), chosen_id.as_deref() == Some(account.id.as_str()), Some(account))));
            let account_view = view.clone();
            let trigger = trigger_button("launcher-account", ui::mirai_icon("user").size(px(16.)).text_color(theme.muted_foreground).into_any_element(), account_label(&choice.account), &theme)
                .dropdown_menu(move |menu, _, _| choice_menu(menu, &entries, &account_view, |choice, account| choice.account = account));
            setting_row("user", "Account", trigger, false, &theme)
        });

        let where_label = match (&choice.run, &server) {
            (RunKind::Ssh, Some(server)) => server.clone(),
            _ => "This computer".to_string(),
        };
        let where_entries: Vec<MenuEntry<()>> = vec![(where_label.clone(), true, ())];
        let where_view = view.clone();
        let where_trigger = trigger_button("launcher-where", ui::mirai_icon(if choice.run == RunKind::Ssh { "server" } else { "layout" }).size(px(16.)).text_color(theme.muted_foreground).into_any_element(), where_label, &theme)
            .dropdown_menu(move |menu, _, _| choice_menu(menu, &where_entries, &where_view, |_, _| {}));

        let card = v_flex()
            .w_full()
            .border_1()
            .border_color(theme.border)
            .rounded(ui::kit::tokens::radius_lg())
            .child(setting_row("folder", "Project", project_trigger, false, &theme))
            .child(setting_row("terminal", "Run", run_trigger, false, &theme))
            .children(account_row)
            .child(setting_row("server", "Where", where_trigger, true, &theme));

        let open_button = Button::new("launcher-open")
            .primary()
            .rounded(ui::kit::tokens::button_radius())
            .w_full()
            .label("Open terminal")
            .on_click(cx.listener(|this, _, window, cx| this.open_launcher_choice(window, cx)));

        let header = v_flex()
            .items_center()
            .gap_1()
            .child(ui::mirai_icon("terminal").size(px(24.)).text_color(theme.muted_foreground))
            .child(div().text_size(ui::kit::scale::TypeStyle::Heading.size(cx)).font_weight(FontWeight::SEMIBOLD).child("New terminal"))
            .child(div().text_sm().text_center().text_color(theme.muted_foreground).child("Pick where it runs and what starts in it."));

        let error = self.terminal_error.clone().map(|message| div().text_sm().text_color(theme.danger).child(message));
        let quick_start = self.render_quick_start(&choice.recent, &theme, cx);

        let column = v_flex()
            .w_full()
            .max_w(LAUNCHER_MAX_WIDTH)
            .my_auto()
            .p_4()
            .gap_4()
            .bg(theme.background.opacity(0.94))
            .border_1()
            .border_color(theme.border)
            .rounded(ui::kit::tokens::radius_2xl())
            .shadow_lg().child(header).child(card).children(error).child(open_button).children(quick_start);
        let launcher = v_flex()
            .id("terminal-launcher")
            .size_full()
            .items_center()
            .overflow_y_scroll()
            .track_focus(&self.launcher_focus)
            .key_context(LAUNCHER_CONTEXT)
            .on_action(cx.listener(|this, _: &OpenLauncherTerminal, window, cx| this.open_launcher_choice(window, cx)))
            .child(column);
        let backdrop = LAUNCHER_BACKDROP.get().and_then(|draw_backdrop| draw_backdrop(cx));
        div().relative().size_full().children(backdrop).child(launcher).into_any_element()
    }

    fn render_quick_start(&self, recent: &[RecentLaunch], theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let rows: Vec<Stateful<Div>> = recent.iter().enumerate().filter_map(|(index, launch)| self.quick_start_row(index, launch, theme, cx)).collect();
        if rows.is_empty() {
            return None;
        }
        let heading = div().px_3().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child("Quick start");
        Some(v_flex().w_full().gap_1().child(heading).children(rows))
    }

    fn quick_start_row(&self, index: usize, launch: &RecentLaunch, theme: &Theme, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let run = RunKind::from_key(&launch.run).filter(|run| !self.launcher_on_page || matches!(run, RunKind::Agent(_)))?;
        let project_name = launch.project.as_ref().map(|(_, name)| name.clone()).unwrap_or_else(|| "Working folder".into());
        let detail = match &launch.account_label {
            Some(account) => format!("{project_name} · {account}"),
            None => project_name,
        };
        let launch = launch.clone();
        let hover_background = theme.accent;
        Some(
            h_flex()
                .id(("terminal-quick-start", index))
                .h(ROW_HEIGHT)
                .px_3()
                .gap_3()
                .items_center()
                .cursor_pointer()
                .rounded(ui::kit::tokens::radius_lg())
                .hover(move |style| style.bg(hover_background))
                .child(run.icon(theme))
                .child(div().text_sm().flex_none().child(run.label(None)))
                .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme.muted_foreground).child(detail))
                .on_click(cx.listener(move |this, _, window, cx| this.open_recent(&launch, window, cx))),
        )
    }
}
