use lsp_types::{InlayHint, InlayHintLabel};

/// The text shown for one hint, with the padding the server asked for.
pub fn hint_text(hint: &InlayHint) -> String {
    let label = match &hint.label {
        InlayHintLabel::String(text) => text.clone(),
        InlayHintLabel::LabelParts(parts) => parts.iter().map(|part| part.value.as_str()).collect(),
    };
    let left = if hint.padding_left == Some(true) { " " } else { "" };
    let right = if hint.padding_right == Some(true) { " " } else { "" };
    format!("{left}{label}{right}")
}

#[::core::prelude::v1::test]
fn plain_label_is_shown_as_is() {
    let hint = InlayHint {
        position: lsp_types::Position::new(0, 0),
        label: InlayHintLabel::String(": i32".to_string()),
        kind: None,
        text_edits: None,
        tooltip: None,
        padding_left: None,
        padding_right: None,
        data: None,
    };
    assert_eq!(hint_text(&hint), ": i32");
}

#[::core::prelude::v1::test]
fn label_parts_are_joined() {
    let part = |value: &str| lsp_types::InlayHintLabelPart { value: value.to_string(), tooltip: None, location: None, command: None };
    let hint = InlayHint {
        position: lsp_types::Position::new(0, 0),
        label: InlayHintLabel::LabelParts(vec![part("Vec"), part("<u8>")]),
        kind: None,
        text_edits: None,
        tooltip: None,
        padding_left: None,
        padding_right: None,
        data: None,
    };
    assert_eq!(hint_text(&hint), "Vec<u8>");
}

#[::core::prelude::v1::test]
fn padding_adds_spaces_on_requested_sides() {
    let hint = InlayHint {
        position: lsp_types::Position::new(0, 0),
        label: InlayHintLabel::String("n".to_string()),
        kind: None,
        text_edits: None,
        tooltip: None,
        padding_left: Some(true),
        padding_right: Some(true),
        data: None,
    };
    assert_eq!(hint_text(&hint), " n ");
    let left_only = InlayHint { padding_right: Some(false), ..hint };
    assert_eq!(hint_text(&left_only), " n");
}
