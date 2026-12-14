use super::*;

pub(super) fn node_text(snippet: &TextmateSnippet, id: usize) -> String {
    let mut out = String::new();
    append_node_text(snippet, id, &mut out);
    out
}

pub(super) fn append_node_text(snippet: &TextmateSnippet, id: usize, out: &mut String) {
    let node = &snippet.nodes[id];
    match node.kind {
        Kind::Text => out.push_str(&node.text),
        Kind::Choice => out.push_str(node.options.first().map_or("", |option| option.as_str())),
        _ => {
            for child in &node.children {
                append_node_text(snippet, *child, out);
            }
        }
    }
}
