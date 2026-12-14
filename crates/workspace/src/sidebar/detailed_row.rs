use super::rows::{thread_meta, thread_row_look};
use super::select_mode::select_checkbox;
use super::*;
use ui::kit::shell::thread_rows::{DetailLines, detailed_thread_row};

const LAST_REPLY_MAX_CHARS: usize = 140;

pub(super) fn model_label(thread: &agent::thread::Thread) -> String {
    let model_id = thread.model.clone().or_else(|| thread.wanted_model.clone());
    let Some(model_id) = model_id else { return String::new() };
    thread.models.iter().find(|(known_id, _)| *known_id == model_id).map(|(_, name)| name.clone()).unwrap_or(model_id)
}

/// First non-empty line of the newest agent message, cut to a short length.
pub(super) fn last_reply_line(thread: &agent::thread::Thread) -> String {
    let newest_reply = thread.items.iter().rev().find_map(|item| match item {
        agent::thread::ChatItem::Agent(text) if !text.trim().is_empty() => Some(text),
        _ => None,
    });
    let first_line = newest_reply.and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty())).unwrap_or_default();
    first_line.chars().take(LAST_REPLY_MAX_CHARS).collect()
}

fn agent_line(thread: &ThreadRow) -> String {
    if thread.model.is_empty() { thread.provider.clone() } else { format!("{} · {}", thread.provider, thread.model) }
}

impl MiraiWindow {
    pub(super) fn render_detailed_thread_row(&self, thread: &ThreadRow, pinned: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = self.is_thread_row_selected(&thread.id);
        let theme = cx.theme().clone();
        let thread_id = thread.id.clone();
        let menu_view = cx.entity();
        let menu_thread = thread.id.clone();
        let meta = thread_meta(thread, &theme, true, cx);
        let terminal_raw_id = crate::terminal_thread_rows::raw_id(&thread.id);
        let has_log_file = terminal_raw_id.is_some_and(|raw| self.terminal_page.log_files.contains_key(raw));
        let base_indent = if pinned || !self.show_all_projects { px(8.) } else { px(12.) };
        let indent = base_indent + px(12.) * if pinned { 0. } else { thread.depth as f32 };
        let checkbox = self.select_mode.then(|| select_checkbox(self.picked_threads.contains(&thread.id), &theme).into_any_element());
        let look = thread_row_look(thread, terminal_raw_id.is_some(), selected, indent, meta, checkbox, &theme);
        let lines = DetailLines { unread: thread.unread, agent_line: agent_line(thread).into(), last_reply: thread.last_reply.clone().into() };
        detailed_thread_row(look, lines, window, cx)
            .probe(format!("thread-{}", thread.id), "row", thread.title.clone())
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| this.click_thread_row(thread_id.clone(), event.modifiers(), cx)))
            .context_menu(move |menu, _, cx| match crate::terminal_thread_rows::raw_id(&menu_thread) {
                Some(_) => crate::terminal_thread_rows::terminal_thread_menu(menu, &menu_view, &menu_thread, has_log_file),
                None => thread_menu(menu, &menu_view, &menu_thread, cx),
            })
    }
}
