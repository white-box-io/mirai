//! The working steps of a reply, as in the "Thread chat, shared" design: each step on one line along a thin
//! rail (a dot per step, red when it failed, the bloom while it runs), and the boxes a step opens into: the diff
//! of an edit, a command's terminal block, a call's input and output. The main window's chat and multi work
//! mode both draw their steps with these, so the two look the same.

use agent::changes::{DiffLineKind, FileChange};
use agent::thread::ToolDetails;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::kit::tokens;
use crate::synara;

/// Width of the marker column; the rail runs down its middle.
pub const STEP_MARK_WIDTH: Pixels = px(22.);
/// Height of one step's line.
pub const STEP_LINE_HEIGHT: Pixels = px(28.);
const DOT_SIZE: f32 = 7.;
/// Lines an opened box shows before "N more lines".
pub const OPEN_LINES: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    Running,
    Failed,
}

impl StepState {
    pub fn from_status(status: &str) -> Self {
        match status {
            "completed" => Self::Done,
            "failed" => Self::Failed,
            _ => Self::Running,
        }
    }
}

/// The change an edit step made, found by the path in its input or title.
pub fn change_for_tool<'a>(changes: &'a [FileChange], details: &ToolDetails, title: &str) -> Option<&'a FileChange> {
    let named = details.input.trim().replace('\\', "/");
    let title = title.replace('\\', "/");
    changes.iter().find(|change| {
        let path = change.path.replace('\\', "/");
        !path.is_empty() && ((!named.is_empty() && (path.ends_with(&named) || named.ends_with(&path) || named.contains(&path))) || title.contains(&path) || title.ends_with(path.rsplit('/').next().unwrap_or(&path)))
    })
}

/// A folder shortened to its last two parts: "…/src/thread".
pub fn short_folder(folder: &str) -> String {
    let parts: Vec<&str> = folder.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    if parts.len() <= 2 { parts.join("/") } else { format!("…/{}", parts[parts.len() - 2..].join("/")) }
}

/// The steps stacked on the rail: a 1 px line behind the markers, from the first to the last.
pub fn step_rail(steps: Vec<AnyElement>, cx: &App) -> Div {
    let line = theme::palette(cx).line_strong;
    let rail = div().absolute().top(px(12.)).bottom(px(12.)).left(STEP_MARK_WIDTH / 2. - px(0.5)).w(px(1.)).bg(line);
    v_flex().relative().w_full().min_w_0().child(rail).children(steps)
}

/// The marker on the rail: a dot (red when the step failed), or the bloom while it runs.
pub fn step_marker(state: StepState, cx: &App) -> Div {
    let palette = theme::palette(cx);
    let mark = match state {
        StepState::Running => crate::working_animation::bloom_loader(palette.accent).into_any_element(),
        StepState::Done | StepState::Failed => {
            let color = if state == StepState::Failed { palette.red } else { palette.text_muted };
            // A ring in the panel colour lifts the dot off the rail.
            div().size(px(DOT_SIZE + 4.)).rounded_full().bg(palette.panel).flex().items_center().justify_center().child(div().size(px(DOT_SIZE)).rounded_full().bg(color)).into_any_element()
        }
    };
    div().w(STEP_MARK_WIDTH).h(STEP_LINE_HEIGHT).flex_none().flex().items_center().justify_center().child(mark)
}

/// One step's line: marker, the verb in grey, the thing in ink, then what came of it on the right.
/// `body` (a diff, a terminal block) sits under the words, right of the rail.
pub struct StepLine {
    pub state: StepState,
    pub verb: SharedString,
    pub object: SharedString,
    /// A quieter note after the object, like a file's folder.
    pub detail: Option<SharedString>,
    /// Small text on the right: "4 files", "9s".
    pub meta: Option<AnyElement>,
    /// A short label for a failure, like "Exit 1".
    pub tag: Option<SharedString>,
    /// A click on the object itself, like opening the file a step read.
    pub on_object: Option<OnStepClick>,
}

/// What a click on a step's words does (open or close its box).
pub type OnStepClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub fn step_line(id: impl Into<ElementId>, line: StepLine, open: bool, on_click: Option<OnStepClick>, body: Option<AnyElement>, cx: &App) -> Div {
    let opens = on_click.is_some();
    let palette = theme::palette(cx);
    let hover = palette.hover;
    let mono = cx.theme().mono_font_family.clone();
    let (text_size, small) = (synara::ui_size(cx), synara::ui_sm_size(cx));
    let tag = line.tag.map(|tag| {
        div().flex_none().h(px(18.)).px(px(6.)).flex().items_center().rounded(tokens::radius_xs()).bg(palette.red.opacity(0.14)).text_color(palette.red).text_size(synara::ui_xs_size(cx)).font_weight(FontWeight::MEDIUM).child(tag)
    });
    let chevron = opens.then(|| div().flex_none().text_color(palette.text_muted).child(crate::mirai_icon(if open { "chevron-down" } else { "chevron-right" })));
    let words = h_flex()
        .id(id)
        .h(STEP_LINE_HEIGHT)
        .w_full()
        .min_w_0()
        .gap(px(6.))
        .px(px(4.))
        .items_center()
        .rounded(tokens::radius_md())
        .text_size(text_size)
        .when_some(on_click, |words, on_click| words.cursor_pointer().hover(move |style| style.bg(hover)).on_click(move |event, window, cx| on_click(event, window, cx)))
        .child(div().flex_none().text_color(palette.text_muted).child(line.verb))
        .child({
            // A file's name stays whole; its folder gives way first.
            let has_detail = line.detail.is_some();
            let object = div().min_w_0().truncate().when(has_detail, |object| object.flex_none().max_w(relative(0.6))).text_color(palette.text).font_weight(FontWeight::MEDIUM).child(line.object.clone());
            match line.on_object {
                Some(on_object) => object
                    .id(SharedString::from(format!("step-object-{}", line.object)))
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        on_object(event, window, cx)
                    })
                    .into_any_element(),
                None => object.into_any_element(),
            }
        })
        .children(line.detail.map(|detail| div().min_w_0().truncate().font_family(mono.clone()).text_size(small).text_color(palette.text_muted).child(detail)))
        .child(div().flex_1())
        .children(tag)
        .children(line.meta.map(|meta| div().flex_none().font_family(mono.clone()).text_size(small).text_color(palette.text_muted).child(meta)))
        .children(chevron);
    let column = v_flex().flex_1().min_w_0().child(words).children(body.map(|body| div().w_full().pl(px(4.)).pt(px(2.)).pb(px(8.)).child(body)));
    h_flex().w_full().min_w_0().items_start().child(step_marker(line.state, cx)).child(column)
}

/// "+15 −6" in green and red.
pub fn plus_minus(added: usize, removed: usize, cx: &App) -> Div {
    let palette = theme::palette(cx);
    h_flex()
        .gap(px(6.))
        .children((added > 0).then(|| div().text_color(palette.green).child(format!("+{added}"))))
        .children((removed > 0).then(|| div().text_color(palette.red).child(format!("\u{2212}{removed}"))))
}

/// The recessed box code, diffs and terminals share.
pub fn code_well(cx: &App) -> Div {
    let palette = theme::palette(cx);
    v_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .bg(palette.recess)
        .border_1()
        .border_color(palette.line)
        .rounded(tokens::radius_lg())
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(synara::ui_sm_size(cx))
        .line_height(px(20.))
        .text_color(palette.text_soft)
}

fn more_lines(more: usize, cx: &App) -> Option<Div> {
    (more > 0).then(|| {
        let muted = theme::palette(cx).text_muted;
        h_flex().px(px(10.)).py(px(4.)).gap(px(4.)).items_center().font_family(cx.theme().font_family.clone()).text_color(muted).child(format!("{more} more lines"))
    })
}

/// The first `count` lines and how many more there are.
pub fn first_lines(text: &str, count: usize) -> (String, usize) {
    let mut lines = text.trim_end().lines();
    let shown = lines.by_ref().take(count).collect::<Vec<_>>().join("\n");
    (shown, lines.count())
}

/// An edit's changed lines: a sign column, red removed and green added rows.
pub fn diff_well(change: &FileChange, cx: &App) -> Div {
    let palette = theme::palette(cx);
    let changed: Vec<&(DiffLineKind, String)> = change.lines.iter().filter(|(kind, _)| matches!(kind, DiffLineKind::Added | DiffLineKind::Removed)).collect();
    let more = changed.len().saturating_sub(OPEN_LINES);
    let row = |(kind, text): &&(DiffLineKind, String)| {
        let (sign, color, fill) = if *kind == DiffLineKind::Added { ("+", palette.green, palette.green.opacity(0.10)) } else { ("\u{2212}", palette.red, palette.red.opacity(0.10)) };
        h_flex().w_full().min_w_0().bg(fill).child(div().w(px(24.)).flex_none().text_center().text_color(color).child(sign)).child(div().min_w_0().pr(px(10.)).truncate().child(text.trim_end().to_string()))
    };
    code_well(cx).py(px(4.)).children(changed.iter().take(OPEN_LINES).map(row)).children(more_lines(more, cx))
}

/// A command: the folder and the command on a prompt line, then its output (red when it failed).
pub fn terminal_well(folder: &str, command: &str, output: &str, failed: bool, cx: &App) -> Div {
    let palette = theme::palette(cx);
    let (shown, more) = first_lines(output, OPEN_LINES);
    let prompt = h_flex()
        .w_full()
        .min_w_0()
        .gap(px(8.))
        .px(px(10.))
        .py(px(6.))
        .when(!shown.is_empty(), |prompt| prompt.border_b_1().border_color(palette.line))
        .children((!folder.is_empty()).then(|| div().flex_none().text_color(palette.text_muted).child(folder.to_string())))
        .child(div().flex_none().text_color(palette.accent).child("$"))
        .child(div().min_w_0().text_color(palette.text).child(command.trim().to_string()));
    let out = (!shown.is_empty()).then(|| div().px(px(10.)).py(px(6.)).whitespace_normal().text_color(if failed { palette.red } else { palette.text_soft }).child(shown));
    code_well(cx).child(prompt).children(out).children(more_lines(more, cx))
}

/// Any other call: its input, a hairline, its output.
pub fn io_well(details: &ToolDetails, cx: &App) -> Div {
    let palette = theme::palette(cx);
    let section = |label: &'static str, text: &str| {
        let (shown, more) = first_lines(text, OPEN_LINES);
        v_flex().child(h_flex().items_start().gap(px(12.)).px(px(10.)).py(px(6.)).child(div().w(px(28.)).flex_none().text_color(palette.text_muted).child(label)).child(div().flex_1().min_w_0().whitespace_normal().child(shown))).children(more_lines(more, cx))
    };
    let (input, output) = (details.input.trim(), details.output.trim());
    code_well(cx)
        .when(!input.is_empty(), |well| well.child(section("IN", input)))
        .when(!input.is_empty() && !output.is_empty(), |well| well.child(div().h(px(1.)).bg(palette.line)))
        .when(!output.is_empty(), |well| well.child(section("OUT", output)))
}

/// What a step opens into: an edit's diff, a command's terminal block, else its input and output.
pub fn step_body(kind: &str, folder: &str, details: &ToolDetails, change: Option<&FileChange>, failed: bool, cx: &App) -> Option<AnyElement> {
    if let Some(change) = change.filter(|change| !change.lines.is_empty()) {
        return Some(diff_well(change, cx).into_any_element());
    }
    if details.is_empty() {
        return None;
    }
    // An edit with no diff to show: its output is only the file's path again, which the line already says.
    if matches!(kind, "edit" | "delete" | "move") && !failed && details.output.trim().lines().count() <= 1 {
        return None;
    }
    if kind == "execute" && !details.input.trim().is_empty() {
        let command = super::tool_row::clean_command(&details.input);
        return Some(terminal_well(folder, &command, &details.output, failed, cx).into_any_element());
    }
    Some(io_well(details, cx).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn long_text_is_cut_and_counted() {
        assert_eq!(first_lines("a\nb\nc\nd", 3), ("a\nb\nc".to_string(), 1));
        assert_eq!(first_lines("a", 3), ("a".to_string(), 0));
    }

    #[::core::prelude::v1::test]
    fn status_maps_to_state() {
        assert_eq!(StepState::from_status("completed"), StepState::Done);
        assert_eq!(StepState::from_status("failed"), StepState::Failed);
        assert_eq!(StepState::from_status("in_progress"), StepState::Running);
    }
}
