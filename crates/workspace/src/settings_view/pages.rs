use super::*;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};
use ui::kit::accounts::{card, figure_card, mono, spread_row};

impl MiraiWindow {
    pub(crate) fn render_updates_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (status, mode) = {
            let update = self.update_status.read(cx);
            (update.event.clone(), update.mode)
        };
        let mode_text = crate::update_status::mode_name(mode);
        let mut description = crate::update_status::event_label(&status).to_string();
        if let Some(updater::UpdateEvent::Failed { reason }) = status { description = reason; }
        let version = crate::status_bar::app_version().unwrap_or_default();
        let rows = vec![
            setting_row("Current version", version, div().text_color(cx.theme().muted_foreground).child(version), cx),
            setting_row(
                "Made by",
                "Mirai by WhiteBox. Open source under GPL-3.0: each release's source is at github.com/white-box-io/mirai.",
                div().text_color(cx.theme().muted_foreground).child("WhiteBox"),
                cx,
            ),
            setting_row("Update mode", "Choose how Mirai checks for updates.", crate::settings_modal::dropdown_control("update.mode", &["auto", "notify", "off"], mode_text), cx),
            setting_row("Check now", "Look for an update immediately.", Button::new("updates-check-now").outline().h(CONTROL_HEIGHT).label("Check now").on_click(|_, _, _| updater::check_now()), cx),
            setting_row("Status", &description, div().text_color(cx.theme().muted_foreground).child(" "), cx),
        ];
        v_flex().gap_4().child(settings_page_header("Updates", "Mirai app updates.", div(), cx)).child(settings_section("Updates", "", settings_card(rows, cx), cx))
    }

    pub(crate) fn render_workspaces(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (workspaces, shown, projects_per_workspace) = {
            let hub = self.hub.read();
            let count = |name: &str| hub.project_workspaces.values().filter(|workspace| workspace.as_str() == name).count();
            let counts: Vec<usize> = hub.workspaces.iter().map(|name| count(name)).collect();
            (hub.workspaces.clone(), hub.workspace.clone(), counts)
        };
        let total_projects: usize = projects_per_workspace.iter().sum();
        let theme = cx.theme().clone();
        let mut workspace_rows: Vec<AnyElement> = Vec::new();
        for (position, name) in workspaces.iter().enumerate() {
            let (show_name, remove_name) = (name.clone(), name.clone());
            let projects = projects_per_workspace.get(position).copied().unwrap_or(0);
            let is_shown = shown == *name;
            let count_text = if projects == 1 { "1 project".to_string() } else { format!("{projects} projects") };
            let detail = if is_shown { format!("{count_text} · shown") } else { count_text };
            let show_button = (!is_shown).then(|| {
                Button::new(SharedString::from(format!("show-{name}"))).outline().h(CONTROL_HEIGHT).label("Show").on_click(cx.listener(move |this, _, _, _| {
                    this.hub.send(HubCall::Project(ProjectCall::Workspace { action: "show".into(), name: show_name.clone(), new_name: String::new(), folder: String::new() }))
                }))
            });
            let remove_button = Button::new(SharedString::from(format!("remove-{name}"))).ghost().icon(ui::mirai_icon("trash"))
                .tooltip("Remove workspace (projects stay)")
                .on_click(cx.listener(move |this, _, _, _| {
                    this.hub.send(HubCall::Project(ProjectCall::Workspace { action: "remove".into(), name: remove_name.clone(), new_name: String::new(), folder: String::new() }))
                }));
            let footer = spread_row().child(div().flex_1()).children(show_button).child(remove_button);
            let workspace_card = card(cx)
                .flex_1()
                .min_w(px(340.))
                .p(px(18.))
                .gap(px(12.))
                .child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child(name.clone()))
                .child(mono(detail, theme.muted_foreground, cx))
                .child(div().flex_1())
                .child(footer);
            workspace_rows.push(workspace_card.into_any_element());
        }
        let table: AnyElement = if workspace_rows.is_empty() {
            let name_first = Button::new("first-workspace").outline().h(CONTROL_HEIGHT).label("Name one").on_click(cx.listener(|this, _, window, cx| {
                this.settings_inputs.new_workspace.update(cx, |input, cx| input.focus(window, cx));
            }));
            empty_list("layout", "No workspaces yet. Work and Personal are a good start.", Some(name_first.into_any_element()), cx).into_any_element()
        } else {
            ui::kit::accounts::card_grid(workspace_rows).into_any_element()
        };
        let figures = h_flex()
            .w_full()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(figure_card(workspaces.len().to_string(), "workspaces", None, format!("{shown} is shown"), cx))
            .child(figure_card(total_projects.to_string(), "projects", None, "across all workspaces".into(), cx));
        let create = h_flex().flex_wrap().gap_2().items_center().child(div().w(px(200.)).child(Input::new(&self.settings_inputs.new_workspace).h(CONTROL_HEIGHT))).child(
            Button::new("create-workspace").primary().h(CONTROL_HEIGHT).label("New workspace").icon(ui::mirai_icon("plus")).on_click(cx.listener(|this, _, window, cx| {
                let name = this.settings_inputs.new_workspace.read(cx).value().trim().to_string();
                if name.is_empty() {
                    return;
                }
                this.hub.send(HubCall::Project(ProjectCall::Workspace { action: "create".into(), name, new_name: String::new(), folder: String::new() }));
                this.settings_inputs.new_workspace.update(cx, |input, cx| input.set_value("", window, cx));
            })),
        );
        v_flex()
            .gap_4()
            .child(settings_page_header("Workspaces", "Groups of projects. Switch them in the title bar.", create, cx))
            .child(figures)
            .child(table)
    }

    pub(crate) fn render_look(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Read the hub once: a second lock inside the element chain below would wait on the first forever.
        let dark = self.hub.read().dark_theme;
        let preferences = agent::store::load_preferences();
        ensure_icon_theme_scan(cx);
        let backdrop_settings = crate::empty_chat_backdrop::BackdropSettings::load();
        let dark_switch = Switch::new("dark-theme").checked(dark).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.hub.send(HubCall::SetTheme { dark: *on });
            theme::set_dark(*on, cx);
        }));
        let dock_left_switch = Switch::new("dock-on-left").checked(preferences.dock_on_left).on_click(cx.listener(|this, on: &bool, window, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.dock_on_left = *on;
            let mut preferences = agent::store::load_preferences();
            preferences.dock_on_left = *on;
            agent::store::save_preferences(&preferences);
            window.refresh();
            cx.notify();
        }));
        let backdrop_switch = Switch::new("empty-chat-backdrop").checked(backdrop_settings.empty_enabled).on_click(cx.listener(|_, on: &bool, window, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.hide_empty_chat_backdrop = !*on;
            agent::store::save_preferences(&preferences);
            window.refresh();
            cx.notify();
        }));
        let thread_blur_switch = Switch::new("thread-backdrop-blur").checked(backdrop_settings.thread_enabled).on_click(cx.listener(|_, on: &bool, window, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.hide_thread_backdrop = !*on;
            agent::store::save_preferences(&preferences);
            window.refresh();
            cx.notify();
        }));
        let blur_slider = div().w(px(160.)).min_w(px(100.)).child(Slider::new(&self.settings_inputs.backdrop_blur));
        let restore_defaults = Button::new("restore-look-defaults").outline().h(CONTROL_HEIGHT).disabled(!self.look_differs_from_defaults()).label("Restore defaults")
            .on_click(cx.listener(|this, _, window, cx| this.restore_look_defaults(window, cx)));
        let animation_picker = working_animation_picker(cx).into_any_element();
        let appearance_rows = vec![
            setting_row("Dark mode", "Uses the dark theme below when on, the light theme when off.", dark_switch, cx),
            setting_row("Dark theme", "Quite, Mirai, One, GitHub and more. Type to search.", theme_picker(true, &preferences, cx), cx),
            setting_row("Light theme", "Quite, Mirai, One, GitHub and more. Type to search.", theme_picker(false, &preferences, cx), cx),
            setting_row("File icon theme", "Icons in the file tree: Seti or an icon theme from an installed VS Code extension.", icon_theme_picker(&preferences), cx),
            crate::settings_modal::keyed_row("workbench.chatOnLeft", "Chat on left", "Show the chat panel left of the editor. Off keeps it on the right, like Cursor.", dock_left_switch, cx),
            crate::settings_modal::keyed_row("workbench.emptyChatBackdrop", "Empty chat backdrop", "A dotted classical scene behind the start-a-thread page, tinted by the theme.", backdrop_switch, cx),
            crate::settings_modal::keyed_row("workbench.threadBackdrop", "Blur backdrop in threads", "Keep the scene behind a running thread, blurred like glass. Off shows no scene.", thread_blur_switch, cx),
            setting_row("Blur amount", "How soft the scene behind a thread looks.", blur_slider, cx),
            crate::settings_modal::keyed_row("workbench.workingAnimation", "Working animation", "The loader shown while a thread runs.", animation_picker, cx),
        ];
        let corners = self.corners_section(cx);
        v_flex()
            .gap_4()
            .child(settings_page_header("Appearance", "Themes and where the panels sit.", restore_defaults, cx))
            .child(settings_section("Theme", "Colours for the dark and light modes.", settings_card(appearance_rows, cx), cx))
            .child(corners)
    }

    pub(crate) fn render_advanced(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dev_mcp_on = agent::store::load_preferences().dev_mcp;

        let dev_mcp_switch = Switch::new("dev-mcp").checked(dev_mcp_on).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.dev_mcp = *on;
            agent::store::save_preferences(&preferences);
            mirai_dev_mcp::set_enabled(*on, cx);
            cx.notify();
        }));
        let description = format!("Lets a tool click, type and take screenshots in this window, for UI tests. Local only: {}", mirai_dev_mcp::url());
        let port_field = h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(110.)).child(Input::new(&self.settings_inputs.mcp_port).h(CONTROL_HEIGHT)))
            .child(Button::new("save-mcp-port").outline().h(CONTROL_HEIGHT).label("Save").on_click(cx.listener(|this, _, _, cx| this.save_mcp_port(cx))));
        let mysql_field = h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(240.)).min_w(px(120.)).child(Input::new(&self.settings_inputs.local_mysql).h(CONTROL_HEIGHT)))
            .child(Button::new("save-local-mysql").outline().h(CONTROL_HEIGHT).label("Save").on_click(cx.listener(|this, _, _, cx| this.save_local_mysql(cx))));
        let computer_rows = vec![
            setting_row("mirai-mcp port", "Empty = 10130. Mirai must restart; agents and .mcp.json files that name the old port need the new one.", port_field, cx),
            setting_row("Local mysql.exe", "Loads pulled tables into local MySQL. Empty = the default location.", mysql_field, cx),
        ];
        let developer_rows = vec![setting_row("Dev MCP (UI control)", &description, dev_mcp_switch, cx)];
        v_flex()
            .gap_4()
            .child(settings_page_header("This computer", "Per-computer paths and developer tools.", div(), cx))
            .child(settings_section("This computer", "Paths and ports that differ between machines.", settings_card(computer_rows, cx), cx))
            .child(settings_section("Developer", "For testing Mirai itself.", settings_card(developer_rows, cx), cx))
            .when(!ui::kit::settings::search::active(), |page| page.child(card(cx).overflow_hidden().px(px(16.)).py(px(12.)).gap(px(4.)).child(muted_row(format!("Mirai keeps its files in {}", paths::mirai_dir().display()), cx).px_0()).child(muted_row(
                format!("mirai-mcp: http://127.0.0.1:{}/mcp", paths::mcp_port()),
                cx,
            ).px_0())))
    }
}
