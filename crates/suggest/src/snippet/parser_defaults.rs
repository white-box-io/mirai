use super::*;

pub(super) fn find_default(defaults: &[(usize, Option<Vec<usize>>)], index: usize) -> Option<&Option<Vec<usize>>> {
    defaults.iter().find(|(key, _)| *key == index).map(|(_, value)| value)
}

pub(super) fn set_default(defaults: &mut Vec<(usize, Option<Vec<usize>>)>, index: usize, value: Option<Vec<usize>>) {
    match defaults.iter_mut().find(|(key, _)| *key == index) {
        Some(entry) => entry.1 = value,
        None => defaults.push((index, value)),
    }
}

pub(super) fn clone_node(snippet: &mut TextmateSnippet, id: usize) -> usize {
    let mut copy = snippet.nodes[id].clone();
    copy.parent = None;
    copy.children = Vec::new();
    let new_id = snippet.nodes.len();
    snippet.nodes.push(copy);
    for child in snippet.nodes[id].children.clone() {
        let child_copy = clone_node(snippet, child);
        snippet.append_child(new_id, child_copy);
    }
    new_id
}

pub(super) fn fill_in_incomplete(
    snippet: &mut TextmateSnippet,
    placeholder: usize,
    defaults: &[(usize, Option<Vec<usize>>)],
    stack: &mut Vec<usize>,
) {
    let index = snippet.node(placeholder).index;
    let Some(Some(values)) = find_default(defaults, index) else {
        return;
    };
    let mut cloned_values = Vec::new();
    for value in values {
        cloned_values.push(clone_node(snippet, *value));
    }
    let clone = snippet.nodes.len();
    let mut node = Node::new(Kind::Placeholder);
    node.index = index;
    node.transform = snippet.nodes[placeholder].transform.clone();
    snippet.nodes.push(node);
    for new_child in cloned_values {
        snippet.append_child(clone, new_child);
        let new_child_index = snippet.node(new_child).index;
        let is_placeholder = snippet.node(new_child).kind == Kind::Placeholder;
        if is_placeholder && find_default(defaults, new_child_index).is_some() && !stack.contains(&new_child_index) {
            stack.push(new_child_index);
            fill_in_incomplete(snippet, new_child, defaults, stack);
            stack.pop();
        }
    }
    snippet.replace(placeholder, vec![clone]);
}
