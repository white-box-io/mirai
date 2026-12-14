use super::*;

#[test]
pub(super) fn textmate_snippet_enclosing_placeholders() {
    let snippet = parser().parse("This ${1:is ${2:nested}}$0", true, false);
    let placeholders = snippet.placeholders();
    assert!(snippet.enclosing_placeholders(placeholders[0]).is_empty());
    assert_eq!(snippet.enclosing_placeholders(placeholders[1]), vec![placeholders[0]]);
}

#[test]
pub(super) fn textmate_snippet_offset() {
    let snippet = parser().parse("te$1xt", true, false);
    let children = snippet.nodes[snippet.root()].children.clone();
    assert_eq!(snippet.offset(children[0]), Some(0));
    assert_eq!(snippet.offset(children[1]), Some(2));
    assert_eq!(snippet.offset(children[2]), Some(2));

    let snippet = parser().parse("${TM_SELECTED_TEXT:def}", true, false);
    let variable = snippet.nodes[snippet.root()].children[0];
    assert_eq!(snippet.offset(variable), Some(0));
    assert_eq!(snippet.offset(snippet.nodes[variable].children[0]), Some(0));

    // foreign marker
    assert_eq!(snippet.offset(snippet.nodes.len() + 10), None);
}

#[test]
pub(super) fn textmate_snippet_placeholders() {
    assert_eq!(parser().parse("te$1xt$0", true, false).placeholders().len(), 2);
    assert_eq!(parser().parse("te$1xt$1$0", true, false).placeholders().len(), 3);
    assert_eq!(parser().parse("te$1xt$2$0", true, false).placeholders().len(), 3);
    assert_eq!(parser().parse("${1:bar${2:foo}bar}$0", true, false).placeholders().len(), 3);
}

#[test]
pub(super) fn textmate_snippet_replace_1_of_2() {
    let mut snippet = parser().parse("aaa${1:bbb${2:ccc}}$0", true, false);
    let placeholders = snippet.placeholders();
    assert_eq!(placeholders.len(), 3);
    let second = placeholders[1];
    assert_eq!(snippet.nodes[second].index, 2);
    let enclosing = snippet.enclosing_placeholders(second);
    assert_eq!(enclosing.len(), 1);
    assert_eq!(snippet.nodes[enclosing[0]].index, 1);

    let nested = parser().parse("ddd$1eee$0", true, false);
    let replacements = nested
        .nodes[nested.root()]
        .children
        .iter()
        .map(|child| snippet.import(&nested, *child))
        .collect();
    snippet.replace(second, replacements);

    assert_eq!(snippet.to_plain_text(), "aaabbbdddeee");
    let placeholders = snippet.placeholders();
    assert_eq!(placeholders.len(), 4);
    for (placeholder, index) in placeholders.iter().zip([1, 1, 0, 0]) {
        assert_eq!(snippet.nodes[*placeholder].index, index);
    }
    assert_eq!(snippet.enclosing_placeholders(placeholders[1]), vec![placeholders[0]]);
}

#[test]
pub(super) fn textmate_snippet_replace_2_of_2() {
    let mut snippet = parser().parse("aaa${1:bbb${2:ccc}}$0", true, false);
    let second = snippet.placeholders()[1];
    let nested = parser().parse("dddeee$0", true, false);
    let replacements = nested
        .nodes[nested.root()]
        .children
        .iter()
        .map(|child| snippet.import(&nested, *child))
        .collect();
    snippet.replace(second, replacements);
    assert_eq!(snippet.to_plain_text(), "aaabbbdddeee");
    assert_eq!(snippet.placeholders().len(), 3);
}

#[test]
pub(super) fn snippet_order_for_placeholders_28185() {
    let ten = Node { index: 10, ..Node::new(Kind::Placeholder) };
    let two = Node { index: 2, ..Node::new(Kind::Placeholder) };
    assert_eq!(ten.compare_by_index(&two), std::cmp::Ordering::Greater);
}

#[test]
pub(super) fn maximum_call_stack_28983() {
    parser().parse("${1:${foo:${1}}}", false, false);
}

#[test]
pub(super) fn snippet_can_freeze_editor_30407() {
    for input in [
        "class ${1:${TM_FILENAME/(?:\\A|_)([A-Za-z0-9]+)(?:\\.rb)?/(?2::\\u$1)/g}} < ${2:Application}Controller\n  $3\nend",
        "${1:${FOO:abc$1def}}",
    ] {
        let snippet = parser().parse(input, false, false);
        let mut seen = Vec::new();
        snippet.walk(|id| {
            assert!(!seen.contains(&id), "visited twice in {input:?}");
            seen.push(id);
            true
        });
    }
}
