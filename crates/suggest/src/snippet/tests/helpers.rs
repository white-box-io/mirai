use super::*;

pub(super) fn parser() -> SnippetParser {
    SnippetParser::new()
}

pub(super) fn kinds(snippet: &TextmateSnippet) -> Vec<Kind> {
    snippet.nodes[snippet.root()].children.iter().map(|id| snippet.nodes[*id].kind).collect()
}

/// `assertMarker` with the TypeScript hierarchy: a placeholder is also a marker, text is only text.
pub(super) fn assert_kinds(value: &str, expected: &[Kind]) {
    let snippet = parser().parse(value, false, false);
    let actual = kinds(&snippet);
    assert_eq!(actual.len(), expected.len(), "children of {value:?}: {actual:?}");
    for (node, want) in actual.iter().zip(expected) {
        assert_eq!(*node, *want, "children of {value:?}");
    }
}

pub(super) struct Fixture {
    pub(super) kind: &'static str,
    pub(super) input: &'static str,
    pub(super) expected: &'static str,
    pub(super) markers: &'static [&'static str],
}

pub(super) fn kind_by_name(name: &str) -> Kind {
    match name {
        "Text" => Kind::Text,
        "Placeholder" => Kind::Placeholder,
        "Variable" => Kind::Variable,
        other => panic!("unknown kind {other}"),
    }
}
