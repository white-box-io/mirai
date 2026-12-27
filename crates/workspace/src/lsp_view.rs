//! Language servers in the window: switches in Settings → Look, the running list in Settings → Language servers.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use lsp_client::ServerInfo;
use std::time::Duration;

use crate::MiraiWindow;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};
use ui::kit::accounts::{card, figure_card, mono, spread_row};
use ui::kit::settings::settings_section;

const BYTES_PER_MB: u64 = 1_048_576;

fn group_title(group: &str) -> String {
    match group {
        "typescript" => "typescript (JS/TS)".to_string(),
        other => other.to_string(),
    }
}

fn command_label(command: Option<&str>) -> String {
    command.map_or_else(|| "not installed".to_string(), |command| format!("found: {command}"))
}

fn idle_label(idle: Duration) -> String {
    match idle.as_secs() {
        0..=59 => "idle <1 min".to_string(),
        seconds => format!("idle {} min", seconds / 60),
    }
}

fn server_detail(server: &ServerInfo, ram_mb: u64) -> String {
    let files = server.open_documents;
    let files_label = if files == 1 { "1 open file".to_string() } else { format!("{files} open files") };
    let activity = if files == 0 { idle_label(server.idle) } else { files_label };
    format!("{ram_mb} MB · {activity}")
}

fn root_label(server: &ServerInfo) -> String {
    agent::projects::short_folder_name(&server.root.to_string_lossy())
}

fn find_commands() -> Vec<(&'static str, Option<String>)> {
    lsp_client::languages()
        .iter()
        .map(|language| {
            let command = lsp_client::pick_server(language).map(|(candidate, _)| candidate.command.to_string());
            (language.name, command)
        })
        .collect()
}

fn group_is_running(group: &str, servers: &[ServerInfo]) -> bool {
    let Some(language) = lsp_client::languages().iter().find(|language| language.name == group) else { return false };
    servers.iter().any(|server| language.candidates.iter().any(|candidate| candidate.name == server.name))
}

fn key_value_line(key: &str, value: String, cx: &App) -> Div {
    let theme = cx.theme();
    spread_row().child(mono(key.to_string(), theme.muted_foreground.opacity(0.7), cx)).child(div().flex_1()).child(div().min_w_0().child(mono(value, theme.foreground, cx).truncate()))
}

impl MiraiWindow {
    pub(crate) fn render_language_servers_body(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let servers = self.editor_pane.read(cx).lsp_servers();
        let commands = self.lsp_commands.get_or_insert_with(find_commands).clone();
        let disabled = agent::store::load_preferences().lsp_disabled;
        let installed = commands.iter().filter(|(_, command)| command.is_some()).count();
        let figures = h_flex()
            .w_full()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(figure_card(commands.len().to_string(), "servers", None, "one per language group".into(), cx))
            .child(figure_card(servers.len().to_string(), "running", None, "stop after 10 idle minutes".into(), cx))
            .child(figure_card(installed.to_string(), "languages covered", None, format!("{} not installed", commands.len() - installed), cx));
        let group_cards: Vec<AnyElement> = commands
            .into_iter()
            .map(|(group, command)| {
                let enabled = !disabled.iter().any(|name| name == group);
                self.render_language_group_card(group, command, enabled, group_is_running(group, &servers), cx)
            })
            .collect();
        let running_cards: Vec<AnyElement> = servers.iter().map(|server| running_server_card(server, cx)).collect();
        let running: AnyElement = if running_cards.is_empty() {
            let close = Button::new("lsp-open-file").outline().h(CONTROL_HEIGHT).label("Close settings").on_click(cx.listener(|this, _, _, cx| this.close_settings_modal(cx)));
            empty_list("code", "None running. A server starts when you open a matching file.", Some(close.into_any_element()), cx).into_any_element()
        } else {
            card_grid(running_cards)
        };
        v_flex()
            .w_full()
            .gap(px(24.))
            .child(figures)
            .child(settings_section("Servers", "", card_grid(group_cards), cx))
            .child(settings_section("Running now", "", running, cx))
    }

    fn render_language_group_card(&self, group: &'static str, command: Option<String>, enabled: bool, running: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (state, state_color) = match (enabled, running) {
            (false, _) => ("off", theme.muted_foreground),
            (true, true) => ("running", theme.muted_foreground),
            (true, false) => ("stopped", theme.muted_foreground),
        };
        let top = spread_row()
            .items_start()
            .child(v_flex().flex_1().min_w_0().gap(px(3.)).child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child(group_title(group))).child(mono(command_label(command.as_deref()), theme.muted_foreground, cx).truncate()))
            .child(mono(state, state_color, cx));
        let switch = Switch::new(SharedString::from(format!("lsp-{group}"))).checked(enabled).on_click(cx.listener(move |this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            this.set_language_server_enabled(group, *on, cx);
        }));
        let footer = spread_row().child(mono("starts on first matching file", theme.muted_foreground, cx)).child(div().flex_1()).child(switch);
        language_card(cx).child(top).child(key_value_line("command", command.unwrap_or_else(|| "none".to_string()), cx)).child(div().flex_1()).child(footer).into_any_element()
    }

    fn set_language_server_enabled(&mut self, group: &'static str, enabled: bool, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.lsp_disabled.retain(|name| name != group);
        if !enabled {
            preferences.lsp_disabled.push(group.to_string());
        }
        agent::store::save_preferences(&preferences);
        let disabled = preferences.lsp_disabled;
        self.editor_pane.update(cx, |pane, _| pane.set_lsp_disabled(disabled));
        cx.notify();
    }

}

fn language_card(cx: &App) -> Div {
    card(cx).flex_1().min_w(px(340.)).p(px(18.)).gap(px(12.))
}

fn card_grid(cards: Vec<AnyElement>) -> AnyElement {
    ui::kit::accounts::card_grid(cards).into_any_element()
}

fn running_server_card(server: &ServerInfo, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let ram_mb = agent::winproc::usage(server.process_id).ram_bytes / BYTES_PER_MB;
    let top = spread_row()
        .items_start()
        .child(v_flex().flex_1().min_w_0().gap(px(3.)).child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child(server.name.clone())).child(mono(root_label(server), theme.muted_foreground, cx).truncate()))
        .child(mono("running", theme.muted_foreground, cx));
    let footer = mono(server_detail(server, ram_mb), theme.muted_foreground, cx);
    language_card(cx).child(top).child(key_value_line("pid", server.process_id.to_string(), cx)).child(div().flex_1()).child(footer).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{command_label, group_title, idle_label, server_detail};
    use lsp_client::ServerInfo;
    use std::path::PathBuf;
    use std::time::Duration;

    fn server(open_documents: usize, idle_seconds: u64) -> ServerInfo {
        ServerInfo {
            name: "rust-analyzer".to_string(),
            root: PathBuf::from("C:/p"),
            process_id: 1,
            open_documents,
            idle: Duration::from_secs(idle_seconds),
        }
    }

    #[::core::prelude::v1::test]
    fn missing_commands_say_not_installed() {
        assert_eq!(command_label(None), "not installed");
        assert_eq!(command_label(Some("pylsp")), "found: pylsp");
    }

    #[::core::prelude::v1::test]
    fn typescript_names_javascript_too() {
        assert_eq!(group_title("typescript"), "typescript (JS/TS)");
        assert_eq!(group_title("php"), "php");
    }

    #[::core::prelude::v1::test]
    fn idle_time_is_in_minutes() {
        assert_eq!(idle_label(Duration::from_secs(30)), "idle <1 min");
        assert_eq!(idle_label(Duration::from_secs(185)), "idle 3 min");
    }

    #[::core::prelude::v1::test]
    fn open_files_replace_idle_time() {
        assert_eq!(server_detail(&server(2, 0), 80), "80 MB · 2 open files");
        assert_eq!(server_detail(&server(1, 0), 80), "80 MB · 1 open file");
        assert_eq!(server_detail(&server(0, 300), 80), "80 MB · idle 5 min");
    }
}
