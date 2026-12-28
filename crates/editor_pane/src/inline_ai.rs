//! Ctrl+I on a selection: a small prompt box under the selection. The request goes to the workspace,
//! which asks the model and shows the result as a diff; Accept comes back here as `apply_ai_edit`.

use crate::{EditorPane, Overlay};
use gpui_component::input::{EditorState, Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use std::ops::Range;
use std::path::PathBuf;

const CONTEXT_LINES: usize = 40;

#[derive(Debug, Clone)]
pub struct AiEditRequest {
    pub path: PathBuf,
    pub language: &'static str,
    pub instruction: String,
    pub range: Range<usize>,
    pub selection: String,
    pub before: String,
    pub after: String,
}

pub struct AiPromptBox {
    input: Entity<InputState>,
    editor: Entity<EditorState>,
    request: AiEditRequest,
    _events: Subscription,
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

fn first_lines(text: &str, count: usize) -> String {
    text.lines().take(count).collect::<Vec<_>>().join("\n")
}

pub(crate) fn render_ai_prompt(prompt: &AiPromptBox, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let end = prompt.request.range.end;
    let anchor = prompt.editor.read(cx).range_to_bounds(&(end..end));
    let card = v_flex()
        .w(px(360.))
        .max_w_full()
        .p_2()
        .gap_1()
        .occlude()
        .rounded(ui::kit::tokens::radius_2xl())
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_md()
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Edit selection with AI: Enter to run, Esc to cancel"))
        .child(Input::new(&prompt.input));
    match anchor {
        Some(bounds) => deferred(anchored().anchor(Anchor::TopLeft).position(point(bounds.left(), bounds.bottom() + px(4.))).child(card)).into_any_element(),
        None => div().absolute().top_2().right_16().child(card).into_any_element(),
    }
}

impl EditorPane {
    /// Opens the prompt box for the selection. False = nothing selected or the tab is read-only.
    pub fn start_ai_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only && !file.large_readonly) else { return false };
        let state = file.editor.read(cx);
        let selected = state.selected_range();
        let text = state.value().to_string();
        let (start, end) = (selected.start.min(selected.end).min(text.len()), selected.start.max(selected.end).min(text.len()));
        if start == end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            return false;
        }
        let request = AiEditRequest {
            path: file.path.clone(),
            language: crate::language::name_for(&file.path),
            instruction: String::new(),
            range: start..end,
            selection: text[start..end].to_string(),
            before: last_lines(&text[..start], CONTEXT_LINES),
            after: first_lines(&text[end..], CONTEXT_LINES),
        };
        let editor = file.editor.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("What should change?"));
        let focus_input = input.clone();
        window.defer(cx, move |window, cx| focus_input.read(cx).focus_handle(cx).focus(window, cx));
        let events = cx.subscribe_in(&input, window, |pane, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => pane.finish_ai_prompt(window, cx),
            InputEvent::Blur => {
                pane.overlay = None;
                cx.notify();
            }
            _ => {}
        });
        self.overlay = Some(Overlay::AiPrompt(AiPromptBox { input, editor, request, _events: events }));
        cx.notify();
        true
    }

    fn finish_ai_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::AiPrompt(prompt)) = self.overlay.take() else { return };
        let instruction = prompt.input.read(cx).value().trim().to_string();
        prompt.editor.update(cx, |editor, cx| editor.focus(window, cx));
        if !instruction.is_empty() {
            self.ai_request = Some(AiEditRequest { instruction, ..prompt.request });
        }
        cx.notify();
    }

    pub fn take_ai_request(&mut self) -> Option<AiEditRequest> {
        self.ai_request.take()
    }

    /// Replaces `range` with `new_text` when the buffer still holds `expected` there; the tab turns unsaved.
    pub fn apply_ai_edit(&mut self, path: &std::path::Path, range: Range<usize>, expected: &str, new_text: String, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(index) = self.files.iter().position(|file| file.path == path && !file.read_only) else { return Err("The file is no longer open".to_string()) };
        let editor = self.files[index].editor.clone();
        let current = editor.read(cx).value().to_string();
        if current.get(range.clone()) != Some(expected) {
            return Err("The selection changed while the AI was working. Select the code again.".to_string());
        }
        self.set_active(index, window, cx);
        editor.update(cx, |state, cx| {
            state.set_selected_range(range.clone(), cx);
            state.replace(new_text, window, cx);
        });
        Ok(())
    }
}
