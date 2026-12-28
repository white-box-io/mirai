//! Emmet "Wrap with Abbreviation" (VS Code's `editor.emmet.action.wrapWithAbbreviation`): a small box asks for an
//! abbreviation like `div.card>div.card-body` or `ul>li*`, and the selected lines (or the caret's line) go inside it.

use crate::{EditorPane, Overlay};
use gpui_component::input::{EditorState, Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use std::ops::Range;

actions!(editor_pane, [WrapWithAbbreviation]);

pub struct WrapBox {
    input: Entity<InputState>,
    editor: Entity<EditorState>,
    /// The text that goes inside, as bytes of the file.
    range: Range<usize>,
    _events: Subscription,
}

/// What gets wrapped: the selection, or the caret's whole line without its indent when nothing is selected.
pub(crate) fn wrap_target(text: &str, selection: Range<usize>) -> Range<usize> {
    if !selection.is_empty() {
        return selection;
    }
    let start = text[..selection.start].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let end = text[start..].find('\n').map(|at| start + at).unwrap_or(text.len());
    let indent = text[start..end].len() - text[start..end].trim_start().len();
    start + indent..end
}

/// The wrapped text, every new line keeping the indent of the line the target starts on.
pub(crate) fn wrapped(text: &str, target: &Range<usize>, abbreviation: &str) -> Option<String> {
    let line_start = text[..target.start].rfind('\n').map(|at| at + 1).unwrap_or(0);
    let line = &text[line_start..target.start];
    let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let inner = &text[target.clone()];
    let output = crate::emmet_abbreviation::wrap(abbreviation.trim(), inner, "\t")?;
    Some(output.replace(crate::emmet::CURSOR, "").replace('\n', &format!("\n{indent}")))
}

pub(crate) fn render_wrap_box(prompt: &WrapBox, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let anchor = prompt.editor.read(cx).range_to_bounds(&(prompt.range.start..prompt.range.start));
    let card = v_flex()
        .w(px(320.))
        .max_w_full()
        .p_2()
        .gap_1()
        .occlude()
        .rounded(ui::kit::tokens::radius_2xl())
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_md()
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Wrap with abbreviation: Enter to wrap, Esc to cancel"))
        .child(Input::new(&prompt.input));
    match anchor {
        Some(bounds) => deferred(anchored().anchor(Anchor::BottomLeft).position(point(bounds.left(), bounds.top() - px(4.))).child(card)).into_any_element(),
        None => div().absolute().top_2().right_16().child(card).into_any_element(),
    }
}

impl EditorPane {
    pub(crate) fn start_wrap_with_abbreviation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only && !file.large_readonly) else { return };
        let state = file.editor.read(cx);
        let selection = state.selected_range();
        let text = state.value();
        let range = wrap_target(&text, selection.start.min(selection.end)..selection.start.max(selection.end));
        if range.is_empty() {
            return;
        }
        let editor = file.editor.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("div.card>div.card-body"));
        let focus_input = input.clone();
        window.defer(cx, move |window, cx| focus_input.read(cx).focus_handle(cx).focus(window, cx));
        let events = cx.subscribe_in(&input, window, |pane, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => pane.finish_wrap(window, cx),
            InputEvent::Blur => {
                pane.overlay = None;
                cx.notify();
            }
            _ => {}
        });
        self.overlay = Some(Overlay::Wrap(WrapBox { input, editor, range, _events: events }));
        cx.notify();
    }

    fn finish_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Wrap(prompt)) = self.overlay.take() else { return };
        let abbreviation = prompt.input.read(cx).value().to_string();
        prompt.editor.update(cx, |state, cx| {
            state.focus(window, cx);
            let text = state.value();
            if text.get(prompt.range.clone()).is_none() {
                return;
            }
            let Some(output) = wrapped(&text, &prompt.range, &abbreviation) else { return };
            state.set_selected_range(prompt.range.clone(), cx);
            state.replace(output, window, cx);
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn wraps_the_line_and_keeps_its_indent() {
        let text = "<body>\n    <p>Hi</p>\n</body>";
        let caret = text.find("Hi").unwrap();
        let target = wrap_target(text, caret..caret);
        assert_eq!(&text[target.clone()], "<p>Hi</p>");
        let output = wrapped(text, &target, "div.card").unwrap();
        assert_eq!(output, "<div class=\"card\"><p>Hi</p></div>");
        assert!(wrapped(text, &target, "").is_none());
    }
}
