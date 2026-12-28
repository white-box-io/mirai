//! Project ⋯ menu → MCP servers: a right drawer that picks which library servers (`~/.mirai/mcp.json`)
//! this project's workers and leaders get. Each click saves at once; new sessions pick it up.

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::mcp_router::ServerEntry;
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{MiraiWindow, NoticeExt as _, short_folder_name};

const SHEET_WIDTH: Pixels = px(380.);

fn pick_row(id: impl Into<ElementId>, label: String, detail: String, chosen: bool, cx: &App, on_pick: impl Fn(&mut App) + 'static) -> Stateful<Div> {
    let theme = cx.theme();
    let hover_fill = ::theme::palette(cx).menu_hover;
    h_flex()
        .id(id)
        .min_h(theme::sizes::ROW_HEIGHT)
        .px_2()
        .gap_2()
        .items_center()
        .rounded(ui::kit::tokens::radius_md())
        .cursor_pointer()
        .text_size(ui::kit::tokens::text_ui(cx))
        .hover(move |style| style.bg(hover_fill))
        .child(div().size_4().flex_none().when(chosen, |slot| slot.child(ui::mirai_icon("check"))))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(detail))
        .on_click(move |_, window, cx| {
            on_pick(cx);
            window.refresh();
        })
}

fn kind_label(entry: &ServerEntry) -> String {
    match entry.kind {
        agent::mcp_router::ServerKind::Http { .. } => "http".into(),
        agent::mcp_router::ServerKind::Stdio { .. } => "local".into(),
    }
}

/// Turns `name` on or off for `folder`. A project on defaults starts from the default list.
pub(crate) fn toggle_server(folder: &str, name: &str) -> anyhow::Result<()> {
    let mut names: Vec<String> = agent::project_mcp::servers_for(folder).into_iter().map(|entry| entry.name).collect();
    match names.iter().position(|existing| existing == name) {
        Some(index) => {
            names.remove(index);
        }
        None => names.push(name.to_string()),
    }
    agent::project_mcp::set_assigned(folder, &names)
}

impl MiraiWindow {
    pub(crate) fn open_project_mcp_sheet(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| fill_sheet(sheet, &folder, &view, cx));
    }

    pub(crate) fn report_mcp_error(&mut self, error: anyhow::Error, cx: &mut Context<Self>) {
        self.hub.read_notice(format!("Could not save MCP servers: {error:#}"));
        cx.notify();
    }
}

fn fill_sheet(sheet: Sheet, folder: &str, view: &Entity<MiraiWindow>, cx: &App) -> Sheet {
    let library = agent::mcp_router::load();
    let on_defaults = agent::project_mcp::assigned(folder).is_none();
    let effective: Vec<String> = agent::project_mcp::servers_for(folder).into_iter().map(|entry| entry.name).collect();
    let theme = cx.theme();

    let defaults_folder = folder.to_string();
    let defaults_view = view.clone();
    let mut body = v_flex()
        .gap_0p5()
        .child(div().pb_2().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Workers and leaders in this project get exactly these. Mirai's own tools always come with the leader. New sessions pick changes up."))
        .child(pick_row("project-mcp-defaults", "Use defaults".into(), "servers switched on".into(), on_defaults, cx, move |cx| {
            if let Err(error) = agent::project_mcp::clear_assigned(&defaults_folder) {
                defaults_view.update(cx, |this, cx| this.report_mcp_error(error, cx));
            }
        }))
        .child(div().pt_3().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child("Servers"));
    if library.is_empty() {
        body = body.child(div().px_2().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("No servers in ~/.mirai/mcp.json yet (Settings → MCP servers)."));
    }
    for (index, entry) in library.iter().enumerate() {
        let folder = folder.to_string();
        let name = entry.name.clone();
        let view = view.clone();
        let chosen = effective.contains(&entry.name);
        body = body.child(pick_row(("project-mcp-server", index), entry.name.clone(), kind_label(entry), chosen, cx, move |cx| {
            if let Err(error) = toggle_server(&folder, &name) {
                view.update(cx, |this, cx| this.report_mcp_error(error, cx));
            }
        }));
    }
    body = body
        .child(div().pt_4().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child("Mirai tools for workers"))
        .child(div().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Scoped to this project. Workers never get upload or Mirai settings."));
    let groups_on = agent::worker_mirai_tools::groups_for(folder);
    for (index, group) in agent::worker_mirai_tools::GROUPS.iter().enumerate() {
        let folder = folder.to_string();
        let view = view.clone();
        let on = groups_on.iter().any(|id| id == group.id);
        let group_id = group.id;
        body = body.child(pick_row(("worker-mirai-group", index), group.label.into(), group.detail.into(), on, cx, move |cx| {
            if let Err(error) = agent::worker_mirai_tools::set_group(&folder, group_id, !on) {
                view.update(cx, |this, cx| this.report_mcp_error(error, cx));
            }
        }));
    }
    sheet
        .title(format!("MCP servers · {}", short_folder_name(folder)))
        .size(SHEET_WIDTH)
        .child(div().id("project-mcp-sheet-body").size_full().overflow_y_scrollbar().child(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn kind_label_names_both_kinds() {
        let http = ServerEntry { name: "web".into(), kind: agent::mcp_router::ServerKind::Http { url: "http://x".into(), headers: vec![] }, disabled: false, blocked_tools: vec![] };
        assert_eq!(kind_label(&http), "http");
    }
}
