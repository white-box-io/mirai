use super::*;

#[test]
pub(super) fn literal_fixtures() {
    for fixture in FIXTURES {
        match fixture.kind {
            "text" => assert_eq!(SnippetParser::as_insert_text(fixture.input), fixture.expected, "{:?}", fixture.input),
            "escaped" => assert_eq!(SnippetParser::escape(fixture.input), fixture.expected, "{:?}", fixture.input),
            "toTextmate" => assert_eq!(
                parser().parse(fixture.input, false, false).to_textmate_string(),
                fixture.expected,
                "{:?}",
                fixture.input
            ),
            "textAndMarker" => {
                assert_eq!(SnippetParser::as_insert_text(fixture.input), fixture.expected, "{:?}", fixture.input);
                assert_kinds(fixture.input, &fixture.markers.iter().map(|name| kind_by_name(name)).collect::<Vec<_>>());
            }
            // VS Code's assertIdent: parse, print, parse again; both trees match (so printing is stable).
            "ident" => {
                let printed = parser().parse(fixture.input, false, false).to_textmate_string();
                assert_eq!(parser().parse(&printed, false, false).to_textmate_string(), printed, "{:?}", fixture.input);
            }
            _ => unreachable!("unknown fixture kind"),
        }
    }
}

#[test]
pub(super) fn to_textmate_string_identity() {
    fn check_same_tree(first: &TextmateSnippet, a: usize, second: &TextmateSnippet, b: usize) {
        assert_eq!(first.nodes[a].kind, second.nodes[b].kind);
        assert_eq!(first.nodes[a].children.len(), second.nodes[b].children.len());
        assert_eq!(node_text(first, a), node_text(second, b));
        for (left, right) in first.nodes[a].children.iter().zip(&second.nodes[b].children) {
            check_same_tree(first, *left, second, *right);
        }
    }
    for input in [
        "$1",
        "\\$1",
        "this is text",
        "this ${1:is ${2:nested with $var}}",
        "this ${1:is ${2:nested with $var}}}",
        "this ${1:is ${2:nested with $var}} and repeating $1",
    ] {
        let snippet = parser().parse(input, false, false);
        let second = parser().parse(&snippet.to_textmate_string(), false, false);
        check_same_tree(&snippet, snippet.root(), &second, second.root());
    }
}
