//! A reply's working steps: one line each, in columns (what it did, to what, how much). A step with details opens
//! into its IN/OUT or its diff. While the turn runs only the newest steps show; a finished turn's steps open from
//! the line under its answer.

use agent::changes::FileChange;
use agent::thread::{ChatItem, ToolDetails};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::rows::{markdown, note_line};
use ui::chat::steps::{OnStepClick, STEP_MARK_WIDTH, StepLine, StepState, step_body, step_line as shared_step_line, step_rail};
use crate::MmwmWindow;
use crate::kit::{Sound, play, plural};
use crate::look;
use crate::window::regions::Region;

/// Steps a running turn shows until you ask for all.
const NEWEST_STEPS: usize = 6;

/// One step, copied out of the hub.
pub enum StepData {
    Tool { id: String, kind: String, verb: String, target: String, status: String, details: ToolDetails, change: Option<FileChange> },
    Thought(String),
    Text(usize, String),
    Note(String),
}

pub struct GroupData {
    pub key: usize,
    pub steps: Vec<StepData>,
    pub running: bool,
    /// An answer follows; the group opens from the line under it.
    pub answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    None,
    Newest,
    All,
}

/// "Read", "Edited", "Ran"... from the tool's kind.
fn verb(kind: &str, title: &str) -> String {
    let word = match kind {
        "read" => "Read",
        "edit" => "Edited",
        "delete" => "Deleted",
        "move" => "Moved",
        "execute" => "Ran",
        "search" => "Searched",
        "fetch" => "Fetched",
        "think" => "Thought",
        _ if ui::chat::mcp_tool_name(title).is_some() => "Used",
        _ => title.split_whitespace().next().unwrap_or("Used"),
    };
    word.to_string()
}

/// What the step acted on: the one-line input, else the title without its first word.
fn target(kind: &str, title: &str, details: &ToolDetails) -> String {
    if let Some((tool, server)) = ui::chat::mcp_tool_name(title) {
        return format!("{tool} · {server}");
    }
    if kind == "execute" && !details.input.trim().is_empty() {
        return ui::chat::clean_command(details.input.lines().next().unwrap_or_default());
    }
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
fn split_path(target: &str) -> (String, Option<String>) {
    let clean = target.replace('\\', "/");
    match clean.rsplit_once('/') {
        Some((folder, name)) if !name.is_empty() && !clean.contains(' ') => (name.to_string(), Some(folder.to_string())),
        _ => (clean, None),
    }
}

/// The change an edit tool made: the file whose path the call names.
fn change_for_tool<'a>(changes: &'a [FileChange], details: &ToolDetails, title: &str) -> Option<&'a FileChange> {
    let named = details.input.trim().replace('\\', "/");
    let title = title.replace('\\', "/");
    changes.iter().find(|change| {
        let path = change.path.replace('\\', "/");
        (!named.is_empty() && (path.ends_with(&named) || named.ends_with(&path))) || title.contains(&path)
    })
}

pub fn step_of(item: &ChatItem, index: usize, changes: &[FileChange]) -> Option<StepData> {
    Some(match item {
        ChatItem::Tool { id, title, kind, status, details } => {
            let edits = matches!(kind.as_str(), "edit" | "delete" | "move");
            let change = edits.then(|| change_for_tool(changes, details, title).cloned()).flatten();
            StepData::Tool { id: id.clone(), kind: kind.clone(), verb: verb(kind, title), target: target(kind, title, details), status: status.clone(), details: details.clone(), change }
        }
        ChatItem::Thought(text) => StepData::Thought(text.clone()),
        ChatItem::Agent(text) => StepData::Text(index, text.clone()),
        ChatItem::Note(text) => StepData::Note(text.clone()),
        _ => return None,
    })
}

/// "140 lines" of output for a read, nothing for a call without output.
fn output_size(verb: &str, details: &ToolDetails) -> Option<String> {
    let lines = details.output.trim().lines().count();
    (lines > 1 && matches!(verb, "Read" | "Searched" | "Fetched")).then(|| plural(lines, "line"))
}

/// How many steps are left out at the start.
fn left_out(shown: Shown, count: usize) -> usize {
    match shown {
        Shown::None => count,
        Shown::Newest => count.saturating_sub(NEWEST_STEPS),
        Shown::All => 0,
    }
}

/// Text between the steps (a note, a few words of the agent), right of the rail.
fn beside_rail(content: impl IntoElement) -> AnyElement {
    h_flex().w_full().min_w_0().items_start().child(div().w(STEP_MARK_WIDTH).flex_none()).child(div().flex_1().min_w_0().px(px(4.)).child(content)).into_any_element()
}

impl MmwmWindow {
    fn shown_steps(&self, thread_id: &str, key: usize, running: bool) -> Shown {
        match self.open_groups.get(&format!("{thread_id}:{key}")) {
            Some(true) => Shown::All,
            Some(false) => Shown::None,
            None if running => Shown::Newest,
            None => Shown::None,
        }
    }

    pub(super) fn steps_open(&self, thread_id: &str, key: usize) -> bool {
        self.shown_steps(thread_id, key, false) != Shown::None
    }

    pub(super) fn open_steps_of(&mut self, thread_id: &str, key: usize, open: bool, row: usize, cx: &mut Context<Self>) {
        play(Sound::Toggle);
        self.open_groups.insert(format!("{thread_id}:{key}"), open);
        self.timeline.remeasure(row);
        self.redraw(Region::Page, cx);
    }

    fn toggle_step(&mut self, step_id: &str, row: usize, cx: &mut Context<Self>) {
        play(Sound::Toggle);
        if !self.open_steps.remove(step_id) {
            self.open_steps.insert(step_id.to_string());
        }
        self.timeline.remeasure(row);
        self.redraw(Region::Page, cx);
    }

    pub(super) fn render_group(&self, thread_id: &str, row: usize, group: GroupData, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown_steps(thread_id, group.key, group.running);
        if group.answered && shown == Shown::None {
            return div().into_any_element();
        }
        let skipped = left_out(shown, group.steps.len());
        let head = (!group.answered && (skipped > 0 || !group.running || shown == Shown::All)).then(|| self.group_head(thread_id, row, &group, shown, skipped, cx));
        let key = group.key;
        let steps: Vec<AnyElement> = group.steps.into_iter().enumerate().skip(skipped).map(|(position, step)| self.render_step(thread_id, row, key, position, step, cx)).collect();
        // The same rail as the main window's chat.
        let list = step_rail(steps, cx);
        let list = match group.running {
            true => list.into_any_element(),
            false => ui::motion::pop_enter(list, SharedString::from(format!("mmwm-steps-{thread_id}-{key}"))),
        };
        v_flex().pb(px(10.)).children(head).child(list).into_any_element()
    }

    /// Over the steps of a turn without an answer: how many are hidden, or how many there are.
    fn group_head(&self, thread_id: &str, row: usize, group: &GroupData, shown: Shown, skipped: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = if shown == Shown::Newest { format!("{skipped} earlier") } else { plural(group.steps.len(), "step") };
        let chevron = if shown == Shown::All { "chevron-down" } else { "chevron-right" };
        let (thread_id, key, open) = (thread_id.to_string(), group.key, shown != Shown::All);
        h_flex()
            .id(SharedString::from(format!("mmwm-group-{key}")))
            .h(look::ROW_HEIGHT)
            .gap(px(4.))
            .items_center()
            .cursor_pointer()
            .child(look::number(label, look::muted(cx), cx))
            .child(ui::mirai_icon(chevron).text_color(look::muted(cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.open_steps_of(&thread_id, key, open, row, cx)))
    }

    fn render_step(&self, thread_id: &str, row: usize, key: usize, position: usize, step: StepData, cx: &mut Context<Self>) -> AnyElement {
        let line_id = format!("mmwm-step-{key}-{position}");
        match step {
            StepData::Tool { id, kind, verb, target, status, details, change } => {
                let opens = change.is_some() || !details.is_empty();
                let open = opens && self.open_steps.contains(&id);
                let failed = status == "failed";
                let body = if open { step_body(&kind, "", &details, change.as_ref(), failed, cx) } else { None };
                let on_click: Option<OnStepClick> = opens.then(|| -> OnStepClick { Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_step(&id, row, cx))) });
                tool_line(line_id, &verb, &target, &status, &details, change.as_ref(), open, on_click, body, cx).into_any_element()
            }
            StepData::Thought(text) => {
                let id = format!("thought-{thread_id}-{key}-{position}");
                let first = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("Thinking").to_string();
                let open = self.open_steps.contains(&id);
                let body = open.then(|| div().text_color(look::muted(cx)).child(markdown(format!("mmwm-{id}"), &text, look::TEXT_UI)).into_any_element());
                let line = StepLine { state: StepState::Done, verb: "Thought".into(), object: first.into(), detail: None, meta: None, tag: None, on_object: None };
                let on_click: OnStepClick = Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_step(&id, row, cx)));
                shared_step_line(SharedString::from(line_id), line, open, Some(on_click), body, cx).into_any_element()
            }
            StepData::Text(index, text) => beside_rail(div().py(px(4.)).child(markdown(format!("mmwm-{thread_id}-{index}"), &text, look::TEXT_UI))),
            StepData::Note(text) => beside_rail(note_line(&text, cx)),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tool_line(line_id: String, verb: &str, target: &str, status: &str, details: &ToolDetails, change: Option<&FileChange>, open: bool, on_click: Option<OnStepClick>, body: Option<AnyElement>, cx: &App) -> Div {
    let (name, folder) = split_path(target);
    let is_path = folder.is_some() && !matches!(verb, "Ran" | "Searched" | "Fetched");
    let (name, folder) = if is_path { (name, folder) } else { (target.to_string(), None) };
    let state = StepState::from_status(status);
    // An edit shows "+15 −6"; a read or search how much came back.
    let meta = match change {
        Some(change) => Some(ui::chat::steps::plus_minus(change.added, change.removed, cx).into_any_element()),
        None if state == StepState::Done => output_size(verb, details).map(|size| div().child(size).into_any_element()),
        None => None,
    };
    let on_object: Option<OnStepClick> = is_path.then(|| -> OnStepClick {
        let path = target.to_string();
        Box::new(move |_, window, cx| ui::open_in_mirai(&path, window, cx))
    });
    let line = StepLine {
        state,
        verb: verb.to_string().into(),
        object: name.into(),
        detail: folder.map(|folder| SharedString::from(ui::chat::steps::short_folder(&folder))),
        meta,
        tag: (state == StepState::Failed).then(|| SharedString::from("Failed")),
        on_object,
    };
    shared_step_line(SharedString::from(line_id), line, open, on_click, body, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn steps_name_what_they_did() {
        assert_eq!(verb("read", "Read file"), "Read");
        assert_eq!(verb("execute", "Run cargo"), "Ran");
        assert_eq!(verb("other", "Task strip"), "Task");
        let details = ToolDetails { input: "crates/mmwm/src/cache.rs".into(), output: String::new() };
        assert_eq!(target("read", "Read file", &details), "crates/mmwm/src/cache.rs");
        assert_eq!(split_path("crates\\mmwm\\src\\cache.rs"), ("cache.rs".to_string(), Some("crates/mmwm/src".to_string())));
        assert_eq!(split_path("cargo test -p mmwm"), ("cargo test -p mmwm".to_string(), None));
    }

    #[::core::prelude::v1::test]
    fn a_running_turn_shows_its_newest_steps() {
        assert_eq!(left_out(Shown::Newest, 9), 3);
        assert_eq!(left_out(Shown::Newest, 2), 0);
        assert_eq!(left_out(Shown::All, 9), 0);
        assert_eq!(left_out(Shown::None, 9), 9);
    }
}
