use super::*;

#[test]
pub(super) fn parser_tm_text() {
    let snippet = parser().parse("foo${1:bar\\}${2:foo}}", false, false);
    let placeholder = snippet.nodes[snippet.root()].children[1];
    assert_eq!(snippet.nodes[placeholder].index, 1);
    let children = snippet.nodes[placeholder].children.clone();
    assert_eq!(snippet.nodes[children[0]].kind, Kind::Text);
    assert_eq!(snippet.nodes[children[0]].text, "bar}");
    assert_eq!(snippet.nodes[children[1]].kind, Kind::Placeholder);
    assert_eq!(node_text(&snippet, children[1]), "foo");
}

#[test]
pub(super) fn parser_real_world() {
    let snippet = parser().parse("console.warn(${1: $TM_SELECTED_TEXT })", false, false);
    let markers = snippet.nodes[snippet.root()].children.clone();
    assert_eq!(snippet.nodes[markers[0]].text, "console.warn(");
    assert_eq!(snippet.nodes[markers[1]].kind, Kind::Placeholder);
    assert_eq!(snippet.nodes[markers[2]].text, ")");

    let placeholder = &snippet.nodes[markers[1]];
    assert_eq!(placeholder.index, 1);
    assert_eq!(placeholder.children.len(), 3);
    let children = placeholder.children.clone();
    assert_eq!(snippet.nodes[children[0]].kind, Kind::Text);
    assert_eq!(snippet.nodes[children[1]].kind, Kind::Variable);
    assert_eq!(snippet.nodes[children[2]].kind, Kind::Text);
    assert_eq!(snippet.nodes[children[0]].text, " ");
    assert_eq!(node_text(&snippet, children[1]), "");
    assert_eq!(snippet.nodes[children[2]].text, " ");
    assert_eq!(snippet.nodes[children[1]].name, "TM_SELECTED_TEXT");
    assert!(snippet.nodes[children[1]].children.is_empty());

    let snippet = parser().parse("$TM_SELECTED_TEXT", false, false);
    assert_eq!(kinds(&snippet), vec![Kind::Variable]);
}

#[test]
pub(super) fn parser_choice_marker() {
    let snippet = parser().parse("${1|one,two,three|}", false, false);
    let placeholders = snippet.placeholders();
    assert_eq!(placeholders.len(), 1);
    let placeholder = &snippet.nodes[placeholders[0]];
    assert_eq!(placeholder.options, vec!["one", "two", "three"]);
    assert_eq!(placeholder.children.len(), 1);
    let choice = &snippet.nodes[placeholder.children[0]];
    assert_eq!(choice.kind, Kind::Choice);
    assert_eq!(choice.options, vec!["one", "two", "three"]);

    let mut walked = Vec::new();
    snippet.walk(|id| {
        walked.push(snippet.nodes[id].kind);
        true
    });
    assert_eq!(walked, vec![Kind::Placeholder, Kind::Choice]);
}

#[test]
pub(super) fn backslash_escape_in_choice_tabstop_58494() {
    let snippet = parser().parse("${1|\\,,},$,\\|,\\\\|}", false, false);
    let placeholders = snippet.placeholders();
    assert_eq!(placeholders.len(), 1);
    assert_eq!(snippet.nodes[placeholders[0]].options, vec![",", "}", "$", "|", "\\"]);
}

#[test]
pub(super) fn parser_transform_example() {
    let snippet = parser().parse("${1:name} : ${2:type}${3/\\s:=(.*)/${1:+ :=}${1}/};\n$0", false, false);
    let children = snippet.nodes[snippet.root()].children.clone();
    // Without a resolver the trailing `$0` stays a sibling placeholder, like VS Code.
    assert_eq!(children.len(), 6);

    assert_eq!(snippet.nodes[children[0]].kind, Kind::Placeholder);
    assert_eq!(snippet.nodes[children[0]].children.len(), 1);
    assert_eq!(node_text(&snippet, snippet.nodes[children[0]].children[0]), "name");
    assert!(snippet.nodes[children[0]].transform.is_none());

    assert_eq!(snippet.nodes[children[1]].kind, Kind::Text);
    assert_eq!(snippet.nodes[children[1]].text, " : ");

    assert_eq!(snippet.nodes[children[2]].kind, Kind::Placeholder);
    assert_eq!(node_text(&snippet, snippet.nodes[children[2]].children[0]), "type");

    assert_eq!(snippet.nodes[children[3]].kind, Kind::Placeholder);
    assert!(snippet.nodes[children[3]].children.is_empty());
    let transform = snippet.nodes[children[3]].transform.as_ref().unwrap();
    assert_eq!(transform.regexp.as_ref().unwrap().source, "\\s:=(.*)");
    let pieces = &snippet.nodes[children[3]].pieces;
    assert_eq!(pieces.len(), 2);
    assert!(matches!(&pieces[0], Piece::FormatString { index: 1, if_value: Some(value), .. } if value == " :="));
    assert!(matches!(&pieces[1], Piece::FormatString { index: 1, if_value: None, .. }));

    assert_eq!(snippet.nodes[children[4]].kind, Kind::Text);
    assert_eq!(snippet.nodes[children[4]].text, ";\n");
    assert_eq!(snippet.nodes[children[5]].kind, Kind::Placeholder);
    assert_eq!(snippet.nodes[children[5]].index, 0);
}

#[test]
pub(super) fn parser_default_placeholder_values() {
    assert_kinds("errorContext: `${1:err}`, error: $1", &[Kind::Text, Kind::Placeholder, Kind::Text, Kind::Placeholder]);
    let snippet = parser().parse("errorContext: `${1:err}`, error:$1", false, false);
    let children = snippet.nodes[snippet.root()].children.clone();
    for index in [1, 3] {
        let placeholder = &snippet.nodes[children[index]];
        assert_eq!(placeholder.index, 1);
        assert_eq!(placeholder.children.len(), 1);
        assert_eq!(snippet.nodes[placeholder.children[0]].text, "err");
    }
}

#[test]
pub(super) fn parser_default_placeholder_values_one_transform() {
    assert_kinds("errorContext: `${1:err}`, error: ${1/err/ok/}", &[Kind::Text, Kind::Placeholder, Kind::Text, Kind::Placeholder]);
    let snippet = parser().parse("errorContext: `${1:err}`, error:${1/err/ok/}", false, false);
    let children = snippet.nodes[snippet.root()].children.clone();
    for index in [1, 3] {
        let placeholder = &snippet.nodes[children[index]];
        assert_eq!(placeholder.index, 1);
        assert_eq!(placeholder.children.len(), 1);
        assert_eq!(snippet.nodes[placeholder.children[0]].text, "err");
    }
    assert!(snippet.nodes[children[1]].transform.is_none());
    assert!(snippet.nodes[children[3]].transform.is_some());
}

#[test]
pub(super) fn backspace_escape_in_tm_only_16212() {
    assert_eq!(SnippetParser::as_insert_text("Foo \\\\${abc}bar"), "Foo \\bar");
}

#[test]
pub(super) fn colon_as_variable_value_16717() {
    assert_eq!(SnippetParser::as_insert_text("${TM_SELECTED_TEXT:foo:bar}"), "foo:bar");
    assert_eq!(SnippetParser::as_insert_text("${1:foo:bar}"), "foo:bar");
}

#[test]
pub(super) fn marker_len() {
    fn check(template: &str, lengths: &[usize]) {
        let snippet = parser().parse(template, true, false);
        let mut seen = Vec::new();
        snippet.walk(|id| {
            seen.push(snippet.nodes[id].len());
            true
        });
        assert_eq!(seen, lengths, "{template:?}");
    }
    check("text$0", &[4, 0]);
    check("$1text$0", &[0, 4, 0]);
    check("te$1xt$0", &[2, 0, 2, 0]);
    check("errorContext: `${1:err}`, error: $0", &[15, 0, 3, 10, 0]);
    check("errorContext: `${1:err}`, error: $1$0", &[15, 0, 3, 10, 0, 3, 0]);
    check("$TM_SELECTED_TEXT$0", &[0, 0]);
    check("${TM_SELECTED_TEXT:def}$0", &[0, 3, 0]);
}

#[test]
pub(super) fn parser_parent_node() {
    let snippet = parser().parse("This ${1:is ${2:nested}}$0", true, false);
    let placeholders = snippet.placeholders();
    assert_eq!(placeholders.len(), 3);
    let first = placeholders[0];
    let second = placeholders[1];
    assert_eq!(snippet.nodes[first].index, 1);
    assert_eq!(snippet.nodes[second].index, 2);
    assert_eq!(snippet.nodes[second].parent, Some(first));
    assert_eq!(snippet.nodes[first].parent, Some(snippet.root()));

    let snippet = parser().parse("${VAR:default${1:value}}$0", true, false);
    let placeholders = snippet.placeholders();
    assert_eq!(placeholders.len(), 2);
    assert_eq!(snippet.nodes[placeholders[0]].index, 1);
    let variable = snippet.nodes[snippet.root()].children[0];
    assert_eq!(snippet.nodes[variable].kind, Kind::Variable);
    assert_eq!(snippet.nodes[placeholders[0]].parent, Some(variable));
}
