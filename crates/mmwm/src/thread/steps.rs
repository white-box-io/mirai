//! A reply's working steps as one group, like Antigravity's: a header ("Worked for 2m · 9 steps", or the latest
//! step while it runs) that opens a list of one-line steps. "Analyzed main.rs", "Edited cache.rs +138 −0",
//! "Ran cargo test". A step with details opens in place into its IN/OUT or its diff.

use agent::changes::FileChange;
use agent::thread::{ChatItem, ToolDetails};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rows::{change_for_tool, diff_box, io_box, markdown};
use crate::MmwmWindow;
use crate::look;

/// One step, copied out of the hub.
pub enum StepData {
    Tool { id: String, verb: String, target: String, detail: Option<String>, status: String, details: ToolDetails, change: Option<FileChange> },
    Thought(String),
    Text(usize, String),
    Note(String),
}

/// A whole group, copied out of the hub.
pub struct GroupData {
    pub key: usize,
    pub steps: Vec<StepData>,
    pub summary: String,
    pub running: bool,
    /// "2m 14s" for the last finished reply; the working time while it runs.
    pub took: Option<String>,
}

/// "Analyzed", "Edited", "Ran"... from the tool's kind.
pub fn verb(kind: &str, title: &str) -> String {
    match kind {
        "read" => "Analyzed".into(),
        "edit" => "Edited".into(),
        "delete" => "Deleted".into(),
        "move" => "Moved".into(),
        "execute" => "Ran".into(),
        "search" => "Searched".into(),
        "fetch" => "Fetched".into(),
        "think" => "Thought".into(),
        _ => title.split_whitespace().next().unwrap_or("Tool").to_string(),
    }
}

/// What the step acted on: the one-line input, else the title without its first word.
pub fn target(title: &str, details: &ToolDetails) -> String {
    let input = details.input.trim();
    if !input.is_empty() && !input.contains('\n') && input.len() < 200 {
        return input.to_string();
    }
    match title.split_once(char::is_whitespace) {
        Some((_, rest)) if !rest.trim().is_empty() => rest.trim().to_string(),
        _ => title.to_string(),
    }
}

/// A path's file name, and its folder (forward slashes) as a quieter note.
pub fn split_path(target: &str) -> (String, Option<String>) {
    let clean = target.replace('\\', "/");
    match clean.rsplit_once('/') {
        Some((folder, name)) if !name.is_empty() && !clean.contains(' ') => (name.to_string(), Some(folder.to_string())),
        _ => (clean, None),
    }
}

/// "45s", "2m 14s", "1h 3m".
pub fn duration_label(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
    }
}

pub fn step_of(item: &ChatItem, index: usize, changes: &[FileChange]) -> Option<StepData> {
    Some(match item {
        ChatItem::Tool { id, title, kind, status, details } => {
            let verb = verb(kind, title);
            let change = matches!(kind.as_str(), "edit" | "delete" | "move").then(|| change_for_tool(changes, details, title).cloned()).flatten();
            let target = target(title, details);
            StepData::Tool { id: id.clone(), verb, target, detail: change.as_ref().map(|change| format!("+{} −{}", change.added, change.removed)), status: status.clone(), details: details.clone(), change }
        }
        ChatItem::Thought(text) => StepData::Thought(text.clone()),
        ChatItem::Agent(text) => StepData::Text(index, text.clone()),
        ChatItem::Note(text) => StepData::Note(text.clone()),
        _ => return None,
    })
}

impl MmwmWindow {
    fn group_key(&self, key: usize) -> String {
        format!("{}:{key}", self.page().thread_id().unwrap_or_default())
    }

    /// Open while it runs, closed once done, unless you opened or closed it.
    fn group_open(&self, key: usize, running: bool) -> bool {
        self.open_groups.get(&self.group_key(key)).copied().unwrap_or(running)
    }

    pub(super) fn render_group(&self, row: usize, group: GroupData, cx: &mut Context<Self>) -> AnyElement {
        let open = self.group_open(group.key, group.running);
        let key = group.key;
        let hover = look::hover_fill(cx);
        let header = h_flex()
            .id(SharedString::from(format!("mmwm-group-{key}")))
            .gap(px(8.))
            .py(px(4.))
            .items_center()
            .cursor_pointer()
            .text_size(px(12.5))
            .text_color(look::muted(cx))
            .hover(move |style| style.bg(hover))
            .when(group.running, |row| row.child(ui::spinner(look::muted(cx))))
            .child(div().min_w_0().truncate().child(group.summary.clone()))
            .children(group.took.clone().map(|took| look::mono_text(took, 11., look::faint(cx), cx).flex_none()))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).size(px(12.)).text_color(look::faint(cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                let group_key = this.group_key(key);
                let now_open = !this.group_open(key, group.running);
                this.open_groups.insert(group_key, now_open);
                this.timeline.remeasure(row);
                cx.notify();
            }));
        let thread_id = self.page().thread_id().unwrap_or_default().to_string();
        let steps = open.then(|| {
            let list = v_flex().pl(px(14.)).pb(px(4.)).gap(px(1.)).children(group.steps.into_iter().enumerate().map(|(position, step)| self.render_step(row, key, position, step, cx)));
            ui::motion::enter(list, SharedString::from(format!("mmwm-steps-{thread_id}-{key}")), ui::motion::POP_ENTER, ui::motion::Easing::EaseOutCubic, ui::motion::Start::Below(3.))
        });
        v_flex().pb(px(6.)).child(header).children(steps).into_any_element()
    }

    fn render_step(&self, row: usize, key: usize, position: usize, step: StepData, cx: &mut Context<Self>) -> AnyElement {
        match step {
            StepData::Tool { id, verb, target, detail, status, details, change } => {
                let open = self.open_steps.contains(&id);
                let opens = change.is_some() || !details.is_empty();
                let (name, folder) = split_path(&target);
                let is_path = folder.is_some() && !matches!(verb.as_str(), "Ran" | "Searched" | "Fetched");
                let failed = status == "failed";
                let working = !matches!(status.as_str(), "completed" | "failed");
                let hover = look::hover_fill(cx);
                let line = h_flex()
                    .id(SharedString::from(format!("mmwm-step-{key}-{position}")))
                    .gap(px(6.))
                    .py(px(3.))
                    .items_center()
                    .text_size(px(12.5))
                    .when(opens, |line| line.cursor_pointer().hover(move |style| style.bg(hover)))
                    .child(div().flex_none().text_color(look::muted(cx)).child(verb))
                    .when(is_path, |line| {
                        line.child(div().flex_none().max_w(px(260.)).truncate().font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(name.clone()))
                            .children(folder.clone().map(|folder| div().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(11.)).text_color(look::faint(cx)).child(folder)))
                    })
                    .when(!is_path, |line| line.child(div().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(11.5)).text_color(look::ink(cx)).child(target.clone())))
                    .children(detail.map(|detail| look::mono_text(detail, 11., look::muted(cx), cx).flex_none()))
                    .when(failed, |line| line.child(look::mono_text("failed", 11., look::red(cx), cx).flex_none()))
                    .when(working, |line| line.child(ui::spinner(look::faint(cx))))
                    .when(opens, |line| line.child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).size(px(11.)).text_color(look::faint(cx))))
                    .when(opens, |line| {
                        let id = id.clone();
                        line.on_click(cx.listener(move |this, _, _, cx| {
                            if !this.open_steps.remove(&id) {
                                this.open_steps.insert(id.clone());
                            }
                            this.timeline.remeasure(row);
                            cx.notify();
                        }))
                    });
                let body = open.then(|| match &change {
                    Some(change) => diff_box(change, cx).into_any_element(),
                    None => io_box(&details, cx).into_any_element(),
                });
                v_flex().child(line).children(body.map(|body| div().pt(px(2.)).pb(px(6.)).child(body))).into_any_element()
            }
            StepData::Thought(text) => {
                let id = format!("thought-{key}-{position}");
                let open = self.open_steps.contains(&id);
                let first = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("Thinking").to_string();
                let hover = look::hover_fill(cx);
                let line = h_flex()
                    .id(SharedString::from(format!("mmwm-step-{key}-{position}")))
                    .gap(px(6.))
                    .py(px(3.))
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(look::muted(cx))
                    .hover(move |style| style.bg(hover))
                    .child(div().flex_none().child("Thought"))
                    .child(div().min_w_0().truncate().text_color(look::faint(cx)).child(first))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| {
                            if !this.open_steps.remove(&id) {
                                this.open_steps.insert(id.clone());
                            }
                            this.timeline.remeasure(row);
                            cx.notify();
                        }
                    }));
                let thread_id = self.page().thread_id().unwrap_or_default().to_string();
                v_flex().child(line).children(open.then(|| div().pl(px(10.)).pb(px(6.)).text_color(look::muted(cx)).child(markdown(&thread_id, 100_000 + key * 100 + position, &text, 12.)))).into_any_element()
            }
            StepData::Text(index, text) => {
                let thread_id = self.page().thread_id().unwrap_or_default().to_string();
                div().py(px(3.)).text_color(look::muted(cx)).child(markdown(&thread_id, index, &text, 12.5)).into_any_element()
            }
            StepData::Note(text) => div().py(px(2.)).text_size(px(12.)).text_color(look::faint(cx)).child(text).into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn steps_read_like_antigravity() {
        assert_eq!(verb("read", "Read file"), "Analyzed");
        assert_eq!(verb("execute", "Run cargo"), "Ran");
        assert_eq!(verb("other", "Task strip"), "Task");
        let details = ToolDetails { input: "crates/mmwm/src/cache.rs".into(), output: String::new() };
        assert_eq!(target("Read file", &details), "crates/mmwm/src/cache.rs");
        assert_eq!(split_path("crates\\mmwm\\src\\cache.rs"), ("cache.rs".to_string(), Some("crates/mmwm/src".to_string())));
        assert_eq!(split_path("cargo test -p mmwm"), ("cargo test -p mmwm".to_string(), None));
    }

    #[::core::prelude::v1::test]
    fn durations_are_short() {
        assert_eq!(duration_label(45), "45s");
        assert_eq!(duration_label(134), "2m 14s");
        assert_eq!(duration_label(3780), "1h 3m");
    }
}
