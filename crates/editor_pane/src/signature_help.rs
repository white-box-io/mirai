//! Parameter hints like VS Code: typing `(` or `,` in a call asks the language server for the function's
//! signature and shows it above the caret, the current parameter in bold. `)` or Esc closes it.

use std::ops::Range;

use gpui_component::input::RopeExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use lsp_types::{ParameterLabel, SignatureHelp};

use crate::EditorPane;
use crate::text_edits::offset_to_position;

/// What the hint shows: the signature text and the byte range of the parameter being typed.
#[derive(Clone, PartialEq)]
pub struct SignatureView {
    pub label: String,
    pub active: Option<Range<usize>>,
    pub documentation: Option<String>,
}

/// The character just typed decides: `(` and `,` ask, `)` closes, anything else keeps what is shown.
pub fn trigger_before(text: &str, cursor: usize) -> Option<char> {
    text.get(..cursor)?.chars().next_back().filter(|character| matches!(character, '(' | ',' | ')'))
}

pub fn view_of(help: &SignatureHelp) -> Option<SignatureView> {
    let index = help.active_signature.unwrap_or(0) as usize;
    let signature = help.signatures.get(index).or_else(|| help.signatures.first())?;
    let active_parameter = signature.active_parameter.or(help.active_parameter).unwrap_or(0) as usize;
    let active = signature.parameters.as_ref().and_then(|parameters| parameters.get(active_parameter)).and_then(|parameter| match &parameter.label {
        ParameterLabel::Simple(name) => signature.label.find(name.as_str()).map(|start| start..start + name.len()),
        ParameterLabel::LabelOffsets([start, end]) => utf16_range_to_bytes(&signature.label, *start as usize..*end as usize),
    });
    let documentation = signature.documentation.as_ref().map(|documentation| match documentation {
        lsp_types::Documentation::String(text) => text.clone(),
        lsp_types::Documentation::MarkupContent(markup) => markup.value.clone(),
    });
    Some(SignatureView { label: signature.label.clone(), active, documentation: documentation.map(|text| text.lines().next().unwrap_or_default().to_string()) })
}

fn utf16_range_to_bytes(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let mut units = 0;
    let (mut start, mut end) = (None, None);
    for (byte, character) in text.char_indices() {
        if units == range.start {
            start = Some(byte);
        }
        if units == range.end {
            end = Some(byte);
        }
        units += character.len_utf16();
    }
    if units == range.end {
        end = Some(text.len());
    }
    Some(start?..end?)
}

impl EditorPane {
    /// Called on each edit of the active file.
    pub(crate) fn update_signature_help(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter().find(|file| file.editor.entity_id() == editor_id) else { return };
        let state = file.editor.read(cx);
        let cursor = state.cursor();
        let line_start = state.text().line_start_offset(state.text().offset_to_point(cursor).row);
        let before_cursor = state.text().slice(line_start..cursor).to_string();
        match trigger_before(&before_cursor, before_cursor.len()) {
            Some(')') => {
                if self.signature.take().is_some() {
                    cx.notify();
                }
            }
            Some(trigger) => {
                let client = file.server.as_ref().map(|server| server.client.clone());
                // Extensions (Intelephense, ...) are asked when the server has nothing, or there is no server.
                let host_path = file.host_features.then(|| file.path.clone());
                if client.is_none() && host_path.is_none() {
                    return;
                }
                let path = file.server_path.borrow().clone();
                let text = state.text().clone();
                cx.spawn(async move |this, cx| {
                    let help = cx
                        .background_executor()
                        .spawn(async move {
                            let text = text.to_string();
                            let position = offset_to_position(&text, cursor);
                            let from_server = client.and_then(|client| {
                                client.sync_document(&path, &text);
                                client.signature_help(&path, position, Some(trigger)).ok().flatten()
                            });
                            from_server.or_else(|| host_path.and_then(|host_path| crate::host_actions::host_signature_help(&host_path, position, Some(trigger))))
                        })
                        .await;
                    let view = help.as_ref().and_then(view_of);
                    let _ = this.update(cx, |pane, cx| {
                        pane.signature = view.map(|view| (editor_id, view));
                        cx.notify();
                    });
                })
                .detach();
            }
            None => {}
        }
    }

    pub(crate) fn render_signature_help(&self, cx: &App) -> Option<AnyElement> {
        let (editor_id, view) = self.signature.as_ref()?;
        let file = self.files.get(self.active).filter(|file| file.editor.entity_id() == *editor_id)?;
        let state = file.editor.read(cx);
        let cursor = state.cursor();
        let caret = state.range_to_bounds(&(cursor..cursor))?;
        let theme = cx.theme();
        let mut label = div().flex().flex_wrap().font_family(theme.mono_font_family.clone()).text_size(ui::kit::tokens::text_ui_sm(cx));
        match &view.active {
            Some(active) if view.label.is_char_boundary(active.start) && view.label.is_char_boundary(active.end) => {
                label = label
                    .child(view.label[..active.start].to_string())
                    .child(div().font_weight(FontWeight::BOLD).text_color(theme.ring).child(view.label[active.clone()].to_string()))
                    .child(view.label[active.end..].to_string());
            }
            _ => label = label.child(view.label.clone()),
        }
        let card = div()
            .max_w(px(520.))
            .px_2()
            .py_1()
            .occlude()
            .rounded(ui::kit::tokens::radius_lg())
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .child(label)
            .children(view.documentation.clone().filter(|text| !text.is_empty()).map(|text| div().pt_0p5().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(text)));
        Some(deferred(anchored().anchor(Anchor::BottomLeft).position(point(caret.left(), caret.top() - px(2.))).child(card)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{ParameterInformation, SignatureInformation};

    #[::core::prelude::v1::test]
    fn open_paren_and_comma_ask_close_paren_closes() {
        assert_eq!(trigger_before("foo(", 4), Some('('));
        assert_eq!(trigger_before("foo(a,", 6), Some(','));
        assert_eq!(trigger_before("foo(a)", 6), Some(')'));
        assert_eq!(trigger_before("foo", 3), None);
    }

    #[::core::prelude::v1::test]
    fn active_parameter_is_found_by_name_or_offsets() {
        let signature = |label: ParameterLabel| SignatureHelp {
            signatures: vec![SignatureInformation {
                label: "str_pad(string $string, int $length)".into(),
                documentation: None,
                parameters: Some(vec![ParameterInformation { label: ParameterLabel::Simple("string $string".into()), documentation: None }, ParameterInformation { label, documentation: None }]),
                active_parameter: None,
            }],
            active_signature: Some(0),
            active_parameter: Some(1),
        };
        let by_name = view_of(&signature(ParameterLabel::Simple("int $length".into()))).unwrap();
        assert_eq!(&by_name.label[by_name.active.unwrap()], "int $length");
        let by_offsets = view_of(&signature(ParameterLabel::LabelOffsets([24, 35]))).unwrap();
        assert_eq!(&by_offsets.label[by_offsets.active.unwrap()], "int $length");
    }
}
