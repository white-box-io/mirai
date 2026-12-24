//! Thread groups in the sidebar: a coloured heading per group inside its project, the group's threads under it,
//! a right-click menu on the heading (rename, colour, delete) and the "Group" part of a thread's menu.

use super::*;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputState};
use hub::{GroupColor, ThreadGroup};
use ui::kit::sidebar::{SidebarRowSize, sidebar_row};

/// One group with the threads in it, as drawn.
#[derive(Clone)]
pub(super) struct GroupBlock {
    pub group: ThreadGroup,
    pub threads: Vec<ThreadRow>,
}

pub(super) const GROUP_COLORS: [(GroupColor, &str); 6] =
    [(GroupColor::Ink, "Ink"), (GroupColor::Gray, "Gray"), (GroupColor::Green, "Green"), (GroupColor::Amber, "Amber"), (GroupColor::Red, "Red"), (GroupColor::Purple, "Purple")];

/// Splits a project's threads into its groups (in the groups' order, empty groups kept) and the ungrouped rest.
/// Grouped threads are drawn one step deeper than the rest.
pub(super) fn split_into_groups(threads: Vec<ThreadRow>, groups: &[ThreadGroup]) -> (Vec<GroupBlock>, Vec<ThreadRow>) {
    let mut blocks: Vec<GroupBlock> = groups.iter().map(|group| GroupBlock { group: group.clone(), threads: Vec::new() }).collect();
    let mut rest = Vec::new();
    for mut thread in threads {
        match thread.group_id.as_deref().and_then(|group_id| blocks.iter_mut().find(|block| block.group.id == group_id)) {
            Some(block) => {
                thread.depth += 1;
                block.threads.push(thread);
            }
            None => rest.push(thread),
        }
    }
    (blocks, rest)
}

pub(super) fn group_color(color: GroupColor, theme: &gpui_kit::component::theme::Theme) -> Hsla {
    match color.shown() {
        GroupColor::Ink => theme.foreground,
        GroupColor::Green => theme.success,
        GroupColor::Amber => theme.warning,
        GroupColor::Red => theme.danger,
        GroupColor::Purple => hsla(0.75, 0.42, 0.6, 1.),
        GroupColor::Gray | GroupColor::Unknown => theme.muted_foreground,
    }
}

impl MiraiWindow {
    pub(super) fn is_group_folded(&self, group_id: &str) -> bool {
        self.folded_groups.iter().any(|folded| folded == group_id)
    }

    fn toggle_group_folded(&mut self, group_id: &str, cx: &mut Context<Self>) {
        match self.folded_groups.iter().position(|folded| folded == group_id) {
            Some(position) => {
                self.folded_groups.remove(position);
            }
            None => self.folded_groups.push(group_id.to_string()),
        }
        agent::sounds::play(agent::sounds::Sound::Toggle);
        cx.notify();
    }

    pub(super) fn render_group_heading(&self, block: &GroupBlock, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let folded = self.is_group_folded(&block.group.id);
        let group_id = block.group.id.clone();
        let menu_view = cx.entity();
        let menu_group = block.group.clone();
        let indent = if self.show_all_projects { SIDEBAR_THREAD_INDENT - px(12.) } else { px(0.) };
        sidebar_row(SharedString::from(format!("sidebar-group-{}", block.group.id)), SidebarRowSize::Small, false, window, cx)
            .pl(indent + px(8.))
            .child(div().size(px(8.)).flex_none().rounded_full().bg(group_color(block.group.color, &theme)))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(block.group.name.clone()))
            .child(div().flex_none().text_color(theme.muted_foreground).child(block.threads.len().to_string()))
            .child(ui::mirai_icon(if folded { "chevron-right" } else { "chevron-down" }).xsmall().text_color(theme.muted_foreground))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_group_folded(&group_id, cx)))
            .context_menu(move |menu, _, cx| group_menu(menu, &menu_view, &menu_group, cx))
            .into_any_element()
    }

    /// Asks for a name; creates the group in `project` and, when given, moves the thread into it.
    pub(crate) fn new_group_dialog(&mut self, project: String, thread_id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Group name"));
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let (input_for_ok, hub, project, thread_id) = (input.clone(), hub.clone(), project.clone(), thread_id.clone());
            dialog.title("New group").child(Input::new(&input)).footer(crate::dialogs::footer("Create")).on_ok(move |_, _, cx| {
                let name = input_for_ok.read(cx).value().trim().to_string();
                if name.is_empty() {
                    return false;
                }
                agent::sounds::play(agent::sounds::Sound::Confirm);
                let (hub, project, thread_id) = (hub.clone(), project.clone(), thread_id.clone());
                cx.spawn(async move |_| {
                    let Ok(answer) = hub.call(HubCall::GroupCreate { project, name, color: GroupColor::Gray }).await else { return };
                    let group_id = answer.get("group").and_then(|group| group.get("id")).and_then(|id| id.as_str()).map(String::from);
                    if let (Some(group_id), Some(thread_id)) = (group_id, thread_id) {
                        hub.send(HubCall::ThreadSetGroup { thread_id, group_id: Some(group_id) });
                    }
                })
                .detach();
                true
            })
        });
    }

    fn rename_group_dialog(&mut self, group: ThreadGroup, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(group.name.clone()));
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let (input_for_ok, hub, group_id) = (input.clone(), hub.clone(), group.id.clone());
            dialog.title("Rename group").child(Input::new(&input)).footer(crate::dialogs::footer("Rename")).on_ok(move |_, _, cx| {
                agent::sounds::play(agent::sounds::Sound::Confirm);
                hub.send(HubCall::GroupRename { group_id: group_id.clone(), name: input_for_ok.read(cx).value().to_string() });
                true
            })
        });
    }
}

fn group_menu(menu: gpui_kit::component::menu::PopupMenu, view: &Entity<MiraiWindow>, group: &ThreadGroup, cx: &App) -> gpui_kit::component::menu::PopupMenu {
    agent::sounds::play(agent::sounds::Sound::MenuOpen);
    let hub = view.read(cx).hub.clone();
    let (rename_view, rename_group) = (view.clone(), group.clone());
    let mut menu = menu.item(PopupMenuItem::new("Rename…").on_click(move |_, window, cx| rename_view.update(cx, |this, cx| this.rename_group_dialog(rename_group.clone(), window, cx)))).separator().label("Colour");
    for (color, label) in GROUP_COLORS {
        let (hub, group_id) = (hub.clone(), group.id.clone());
        menu = menu.item(PopupMenuItem::new(label).checked(group.color.shown() == color).on_click(move |_, _, _| hub.send(HubCall::GroupSetColor { group_id: group_id.clone(), color })));
    }
    let (hub, group_id) = (hub.clone(), group.id.clone());
    ui::picker_menu(menu.separator().item(PopupMenuItem::new("Delete group (threads stay)").on_click(move |_, _, _| hub.send(HubCall::GroupDelete { group_id: group_id.clone() }))))
}

/// The "Group" part of a single thread's menu: its project's groups, New group…, and No group when it is in one.
pub(super) fn thread_group_items(menu: gpui_kit::component::menu::PopupMenu, view: &Entity<MiraiWindow>, thread_id: &str, cx: &App) -> gpui_kit::component::menu::PopupMenu {
    let hub = view.read(cx).hub.clone();
    let (project, current, groups) = {
        let hub = hub.read();
        let Some(thread) = hub.thread(thread_id) else { return menu };
        (thread.cwd.clone(), thread.group_id.clone(), hub.groups_for(&thread.cwd))
    };
    let mut menu = menu.label("Group");
    for group in groups {
        let (hub, thread_id, group_id) = (hub.clone(), thread_id.to_string(), group.id.clone());
        let checked = current.as_deref() == Some(group.id.as_str());
        menu = menu.item(PopupMenuItem::new(group.name.clone()).checked(checked).on_click(move |_, _, _| hub.send(HubCall::ThreadSetGroup { thread_id: thread_id.clone(), group_id: Some(group_id.clone()) })));
    }
    let (new_view, new_project, new_thread) = (view.clone(), project.clone(), thread_id.to_string());
    menu = menu.item(PopupMenuItem::new("New group…").on_click(move |_, window, cx| new_view.update(cx, |this, cx| this.new_group_dialog(new_project.clone(), Some(new_thread.clone()), window, cx))));
    if current.is_some() {
        let (hub, thread_id) = (hub.clone(), thread_id.to_string());
        menu = menu.item(PopupMenuItem::new("No group").on_click(move |_, _, _| hub.send(HubCall::ThreadSetGroup { thread_id: thread_id.clone(), group_id: None })));
    }
    menu.separator()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str) -> ThreadGroup {
        ThreadGroup { id: id.into(), project: "p".into(), name: id.into(), color: GroupColor::Gray }
    }

    fn row(id: &str, group_id: Option<&str>) -> ThreadRow {
        let mut row = super::super::tests::row(id, None);
        row.group_id = group_id.map(String::from);
        row
    }

    #[::core::prelude::v1::test]
    fn threads_go_to_their_group_and_the_rest_stays() {
        let (blocks, rest) = split_into_groups(vec![row("a", Some("g1")), row("b", None), row("c", Some("missing")), row("d", Some("g2"))], &[group("g1"), group("g2"), group("g3")]);
        assert_eq!(blocks.iter().map(|block| block.threads.len()).collect::<Vec<_>>(), vec![1, 1, 0]);
        assert_eq!(blocks[0].threads[0].depth, 1);
        assert_eq!(rest.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), vec!["b", "c"]);
    }
}
