use super::select_mode::select_checkbox;
use super::*;
use ui::kit::shell::sidebar_chrome::{ProjectHeadingLook, project_heading, project_heading_actions, project_menu_button, project_new_thread_button, show_more_row, sort_button};
use ui::kit::shell::thread_rows::{ThreadMeta, ThreadRowLook, compact_thread_row, running_spinner};

const GLYPH_SLOT: Pixels = px(12.);
const STATE_DOT: Pixels = px(7.);

/// Right side of a thread row: the agent's logo, then "Needs you", "Running" in detailed rows, else the time.
pub(super) fn thread_meta(thread: &ThreadRow, theme: &gpui_kit::component::theme::Theme, running_label: bool, cx: &mut App) -> AnyElement {
    let meta = if thread.needs_approval {
        ThreadMeta::NeedsYou
    } else if thread.state == ThreadState::Running && running_label {
        ThreadMeta::Running
    } else if thread.state == ThreadState::Running {
        ThreadMeta::Idle("now".into())
    } else {
        ThreadMeta::Idle(relative_time(thread.idle_seconds))
    };
    let meta = ui::kit::shell::thread_rows::thread_meta(meta, &thread.id, running_label, theme, cx);
    h_flex().flex_none().gap(px(6.)).items_center().child(agent_icon(thread, theme)).child(meta).into_any_element()
}

fn agent_icon(thread: &ThreadRow, theme: &gpui_kit::component::theme::Theme) -> AnyElement {
    if crate::terminal_thread_rows::raw_id(&thread.id).is_some() { ui::mirai_icon("terminal").size(px(12.)).text_color(theme.muted_foreground).into_any_element() } else { ui::brand_icon(&thread.provider, px(12.), theme) }
}

/// The state at the left of a row: a spinner while running, else a dot (needs you, failed, unread when done, idle).
fn state_glyph(thread: &ThreadRow, cx: &mut App) -> AnyElement {
    let palette = theme::palette(cx);
    let slot = div().flex_none().size(GLYPH_SLOT).flex().items_center().justify_center();
    if !thread.needs_approval && thread.state == ThreadState::Running {
        return slot.child(running_spinner(&thread.id, palette.text_soft, cx)).into_any_element();
    }
    let color = if thread.needs_approval {
        palette.amber
    } else if thread.state == ThreadState::Failed {
        palette.red
    } else if thread.unread {
        palette.green
    } else {
        palette.line_strong
    };
    slot.child(div().size(STATE_DOT).rounded_full().bg(color)).into_any_element()
}

pub(super) fn thread_row_look(thread: &ThreadRow, selected: bool, indent: Pixels, meta: AnyElement, checkbox: Option<AnyElement>, cx: &mut App) -> ThreadRowLook {
    ThreadRowLook { id: thread.id.clone(), selected, indent, icon: state_glyph(thread, cx), title: thread.title.clone().into(), meta, checkbox }
}

impl MiraiWindow {
    /// The sort and density menu button for the sidebar header, next to +.
    pub(super) fn render_sort_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let (by_name, detailed) = (self.sort_projects_by_name, self.detailed_threads);
        let sort_menu = sort_button(cx).dropdown_menu(move |menu, _, _| {
            let (recent_view, name_view, compact_view, detailed_view) = (view.clone(), view.clone(), view.clone(), view.clone());
            ui::picker_menu(
                menu.item(PopupMenuItem::new("Recent activity").checked(!by_name).on_click(move |_, _, cx| recent_view.update(cx, |this, cx| this.set_sort_by_name(false, cx))))
                    .item(PopupMenuItem::new("Name").checked(by_name).on_click(move |_, _, cx| name_view.update(cx, |this, cx| this.set_sort_by_name(true, cx))))
                    .separator()
                    .item(PopupMenuItem::new("Compact").checked(!detailed).on_click(move |_, _, cx| compact_view.update(cx, |this, cx| this.set_detailed_threads(false, cx))))
                    .item(PopupMenuItem::new("Detailed").checked(detailed).on_click(move |_, _, cx| detailed_view.update(cx, |this, cx| this.set_detailed_threads(true, cx)))),
            )
        });
        sort_menu.into_any_element()
    }

    pub(super) fn render_show_more_row(&self, folder: &str, hidden: usize, expand: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folder = folder.to_string();
        let label = if expand { format!("Show {hidden} more") } else { "Show less".to_string() };
        show_more_row(&folder, label, SIDEBAR_THREAD_INDENT, window, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_thread_list_expanded(&folder, cx)))
    }

    pub(super) fn render_project_heading(&self, project: &ProjectRow, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let folder = project.folder.clone();
        let menu_folder = project.folder.clone();
        let hub = self.hub.clone();
        let view = cx.entity();
        let new_thread_button = project_new_thread_button(&project.folder, &theme).on_click(cx.listener({
            let folder = project.folder.clone();
            move |this, _, _, cx| {
                this.hub.send(HubCall::Project(ProjectCall::Select { folder: folder.clone() }));
                this.new_thread(Some(folder.clone()), cx);
            }
        }));
        let menu_button = project_menu_button(&project.folder, &theme).dropdown_menu(move |menu, _, cx| project_menu(menu, &menu_folder, &hub, &view, cx));
        let look = ProjectHeadingLook { folder: project.folder.clone(), title: project.title.clone().into(), folded: project.folded, is_working_folder: project.is_working_folder, thread_count: project.threads.len() + project.grouped.iter().map(|block| block.threads.len()).sum::<usize>() };
        project_heading(look, project_heading_actions(new_thread_button, menu_button, &theme), window, cx)
            .on_click(cx.listener(move |this, _, _, _| this.hub.send(HubCall::Project(ProjectCall::ToggleFolded { folder: folder.clone() }))))
    }

    pub(super) fn render_thread_row(&self, thread: &ThreadRow, pinned: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.detailed_threads {
            self.render_detailed_thread_row(thread, pinned, window, cx).into_any_element()
        } else {
            self.render_compact_thread_row(thread, pinned, window, cx).into_any_element()
        }
    }

    fn render_compact_thread_row(&self, thread: &ThreadRow, pinned: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = self.is_thread_row_selected(&thread.id);
        let theme = cx.theme().clone();
        let thread_id = thread.id.clone();
        let menu_view = cx.entity();
        let menu_thread = thread.id.clone();
        let meta = thread_meta(thread, &theme, false, cx);
        let terminal_raw_id = crate::terminal_thread_rows::raw_id(&thread.id);
        let has_log_file = terminal_raw_id.is_some_and(|raw| self.terminal_page.log_files.contains_key(raw));
        let base_indent = if pinned || !self.show_all_projects { px(8.) } else { SIDEBAR_THREAD_INDENT };
        let indent = base_indent + px(12.) * if pinned { 0. } else { thread.depth as f32 };
        let checkbox = self.select_mode.then(|| select_checkbox(self.picked_threads.contains(&thread.id), &theme).into_any_element());
        let look = thread_row_look(thread, selected, indent, meta, checkbox, cx);
        compact_thread_row(look, window, cx)
            .probe(format!("thread-{}", thread.id), "row", thread.title.clone())
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| this.click_thread_row(thread_id.clone(), event.modifiers(), cx)))
            .context_menu(move |menu, _, cx| match crate::terminal_thread_rows::raw_id(&menu_thread) {
                Some(_) => crate::terminal_thread_rows::terminal_thread_menu(menu, &menu_view, &menu_thread, has_log_file),
                None => thread_menu(menu, &menu_view, &menu_thread, cx),
            })
    }
}
