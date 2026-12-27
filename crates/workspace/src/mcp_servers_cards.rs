//! Settings → MCP servers cards, in the Accounts look: one card per server in a two-per-row grid,
//! name and state on top, mono key/value lines, then the switch and buttons.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use paths::mirai_servers::{self, MiraiServer};

use crate::MiraiWindow;
use crate::settings_kit::CONTROL_HEIGHT;
use ui::kit::accounts::{card, mono, spread_row};
use crate::mcp_servers_view::{group_row, grouped, mirai_tools_on, server_target, tool_chip};
use crate::settings_list::used_by_text;

fn server_card(cx: &App) -> Div {
    card(cx).flex_1().min_w(px(340.)).p(px(18.)).gap(px(12.))
}

fn key_value_line(key: &str, value: String, cx: &App) -> Div {
    let theme = cx.theme();
    spread_row().child(mono(key.to_string(), theme.muted_foreground.opacity(0.7), cx)).child(div().flex_1()).child(div().min_w_0().child(mono(value, theme.foreground, cx).truncate()))
}

fn title_block(name: String, sub: String, state: &str, state_color: Hsla, cx: &App) -> Div {
    let theme = cx.theme();
    spread_row()
        .items_start()
        .child(v_flex().flex_1().min_w_0().gap(px(3.)).child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::MEDIUM).child(name)).child(mono(sub, theme.muted_foreground, cx).truncate()))
        .child(div().max_w(px(150.)).child(mono(state.to_string(), state_color, cx).truncate()))
}

/// The server as an entry to paste under "mcpServers" in any .mcp.json.
fn mcp_json_entry(server: &MiraiServer) -> String {
    format!("\"{}\": {{ \"type\": \"http\", \"url\": \"{}\" }}", server.name, mirai_servers::url(server, None))
}

fn copy_entry_button(server: &'static MiraiServer) -> Button {
    Button::new(SharedString::from(format!("mcp-copy-{}", server.name)))
        .ghost()
        .with_size(CONTROL_HEIGHT)
        .icon(ui::mirai_icon("copy"))
        .tooltip("Copy for .mcp.json")
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(mcp_json_entry(server))))
}

pub(crate) fn card_grid(cards: Vec<AnyElement>) -> Div {
    ui::kit::accounts::card_grid(cards)
}

impl MiraiWindow {
    pub(crate) fn render_mirai_server_card(&self, server: &'static MiraiServer, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let name = server.name;
        let open = self.expanded_mcp_servers.contains(name);
        let tools = mirai_tools_on(server);
        let who = if server.admin_only { "your threads only" } else { "all projects" };
        let tools_button = Button::new(SharedString::from(format!("mcp-tools-{name}"))).outline().h(CONTROL_HEIGHT).label(if open { "Hide tools" } else { "Show tools" }).on_click(cx.listener(move |this, _, _, cx| this.toggle_mcp_row(name, cx)));
        let footer = spread_row().child(mono(server.detail, theme.muted_foreground, cx).truncate()).child(div().flex_1()).child(tools_button);
        let mut body = server_card(cx)
            .child(h_flex().w_full().items_start().gap_2().child(div().flex_1().min_w_0().child(title_block(name.to_string(), format!("built in · {who}"), "running", theme.muted_foreground, cx))).child(copy_entry_button(server)))
            .child(key_value_line("tools", tools.len().to_string(), cx))
            .child(key_value_line("url", mirai_servers::url(server, None), cx))
            .child(div().flex_1())
            .child(footer);
        if open {
            let mut panel = v_flex().w_full().gap_3().pt_3().border_t_1().border_color(theme.border);
            for (group, members) in grouped(server, tools) {
                let mut chips = h_flex().flex_1().min_w_0().flex_wrap().gap_1p5();
                for (tool, description) in members {
                    chips = chips.child(tool_chip(SharedString::from(format!("mirai-tool-{tool}")), tool, description, false, cx));
                }
                panel = panel.child(group_row(group, chips, cx));
            }
            body = body.child(panel);
        }
        body.into_any_element()
    }

    pub(crate) fn render_added_server_card(&self, server: agent::mcp_router::ServerEntry, used: Vec<String>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let name = server.name.clone();
        let open = self.expanded_mcp_servers.contains(&name);
        let is_stdio = matches!(server.kind, agent::mcp_router::ServerKind::Stdio { .. });
        let running = if is_stdio { agent::mcp_router::is_running(&name) } else { None };
        let (state, state_color, note) = match (server.disabled, is_stdio, running) {
            (true, _, _) => ("off", theme.muted_foreground, "turned off"),
            (false, false, _) => ("remote", theme.muted_foreground, "reached over HTTP"),
            (false, true, Some(true)) => ("running", theme.muted_foreground, "shared by every agent"),
            (false, true, Some(false)) => ("idle", theme.muted_foreground, "starts on first use"),
            (false, true, None) => ("starting", theme.muted_foreground, "starting"),
        };
        let cached = if is_stdio { agent::mcp_router::cached_tools(&name) } else { None };
        let tools_text = match (&cached, is_stdio) {
            (Some(tools), _) => tools.len().to_string(),
            (None, true) => "not listed yet".to_string(),
            (None, false) => "remote".to_string(),
        };
        let sub = format!("{} · {}", if is_stdio { "command" } else { "url" }, used_by_text(&used));
        let footer = self.added_server_footer(&server, note, open, is_stdio, cx);
        let mut body = server_card(cx)
            .child(title_block(name.clone(), sub, state, state_color, cx))
            .child(key_value_line("tools", tools_text, cx))
            .child(key_value_line("target", server_target(&server), cx))
            .child(div().flex_1())
            .child(footer);
        if open {
            body = body.child(self.added_server_tools_panel(&server, cached, is_stdio, cx));
        }
        body.into_any_element()
    }

    fn added_server_footer(&self, server: &agent::mcp_router::ServerEntry, note: &str, open: bool, is_stdio: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let name = server.name.clone();
        let switch_name = name.clone();
        let switch = Switch::new(SharedString::from(format!("mcp-{name}"))).checked(!server.disabled).on_click(cx.listener(move |this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            cx.stop_propagation();
            agent::mcp_router::ensure_config_file();
            if let Err(error) = agent::mcp_router::set_disabled(&switch_name, !on) {
                this.hub.read().notice.replace(format!("could not change {switch_name}: {error}"));
            }
            cx.notify();
        }));
        let (tools_name, edit_server, remove_name, restart_name) = (name.clone(), server.clone(), name.clone(), name.clone());
        let restart = is_stdio.then(|| {
            Button::new(SharedString::from(format!("mcp-restart-{name}"))).outline().h(CONTROL_HEIGHT).label("Restart").on_click(cx.listener(move |this, _, _, cx| {
                let message = match agent::mcp_router::restart(&restart_name) {
                    Ok(()) => format!("{restart_name} restarted: the next call starts it fresh"),
                    Err(error) => format!("could not restart {restart_name}: {error}"),
                };
                this.hub.read().notice.replace(message);
                cx.notify();
            }))
        });
        spread_row()
            .flex_wrap()
            .child(mono(note.to_string(), theme.muted_foreground, cx).truncate())
            .child(div().flex_1())
            .child(switch)
            .child(Button::new(SharedString::from(format!("mcp-tools-{name}"))).outline().h(CONTROL_HEIGHT).label(if open { "Hide tools" } else { "Tools" }).on_click(cx.listener(move |this, _, _, cx| this.toggle_mcp_row(&tools_name, cx))))
            .children(restart)
            .child(Button::new(SharedString::from(format!("mcp-edit-{name}"))).outline().h(CONTROL_HEIGHT).label("Edit").on_click(cx.listener(move |this, _, window, cx| this.open_mcp_sheet(Some(edit_server.clone()), window, cx))))
            .child(
                Button::new(SharedString::from(format!("mcp-remove-{name}")))
                    .ghost()
                    .with_size(CONTROL_HEIGHT)
                    .icon(ui::mirai_icon("trash"))
                    .tooltip("Remove this server")
                    .on_click(cx.listener(move |this, _, window, cx| this.confirm_remove_mcp(remove_name.clone(), window, cx))),
            )
    }

    fn added_server_tools_panel(&self, server: &agent::mcp_router::ServerEntry, cached: Option<Vec<(String, String)>>, is_stdio: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let name = server.name.clone();
        let panel = v_flex().w_full().gap_3().pt_3().border_t_1().border_color(theme.border);
        match cached {
            Some(tools) => {
                let mut chips = h_flex().flex_1().min_w_0().flex_wrap().gap_1p5();
                for (tool, description) in tools {
                    let blocked = server.blocked_tools.contains(&tool);
                    let (server_name, tool_name) = (name.clone(), tool.clone());
                    chips = chips.child(tool_chip(SharedString::from(format!("tool-{name}-{tool}")), tool, description, blocked, cx).cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = agent::mcp_router::set_tool_blocked(&server_name, &tool_name, !blocked) {
                            this.hub.read().notice.replace(format!("could not change {tool_name}: {error}"));
                        }
                        cx.notify();
                    })));
                }
                panel.child(group_row("Tools", chips, cx)).child(mono("Click a tool to hide it from agents (red = hidden).", theme.muted_foreground, cx))
            }
            None if is_stdio => panel.child(
                h_flex().gap_3().items_center().child(div().flex_1().child(mono("Mirai has not seen this server's tools yet.", theme.muted_foreground, cx))).child(
                    Button::new(SharedString::from(format!("mcp-list-{name}"))).outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon("refresh")).label("Start and list tools").on_click(cx.listener(move |this, _, _, cx| {
                        this.list_mcp_tools(name.clone(), cx);
                    })),
                ),
            ),
            None => panel.child(mono("A remote server: agents reach it directly, so Mirai does not see its tools.", theme.muted_foreground, cx)),
        }
    }
}
