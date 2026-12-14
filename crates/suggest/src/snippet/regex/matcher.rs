use super::*;

pub(super) fn find_at(nodes: &[RegexNode], chars: &[char], from: usize) -> Option<RegexMatch> {
    let mut start = from;
    while start <= chars.len() {
        let mut groups: Vec<Option<(usize, usize)>> = vec![None; count_groups(nodes) + 1];
        if let Some(end) = match_sequence(nodes, chars, start, &mut groups) {
            if let Some(first) = groups.first_mut() {
                *first = Some((start, end));
            }
            return Some(RegexMatch { start, end, groups });
        }
        start += 1;
    }
    None
}

/// Makes literal characters and plain ranges case-insensitive; `.` matches everything like `/s`.
pub(super) fn lower_nodes(nodes: &[RegexNode]) -> Vec<RegexNode> {
    nodes
        .iter()
        .map(|node| match node {
            RegexNode::Literal(character) => RegexNode::CharClass(CharacterClass::Char(*character), true),
            RegexNode::Any => RegexNode::CharClass(CharacterClass::Any, false),
            RegexNode::Class { ranges, negated } => RegexNode::Class {
                ranges: ranges
                    .iter()
                    .map(|(low, high)| match (low, high) {
                        (CharacterClass::Char(low), CharacterClass::Char(high)) => (CharacterClass::Char(*low), CharacterClass::Char(*high)),
                        _ => (*low, *high),
                    })
                    .collect(),
                negated: *negated,
            },
            RegexNode::Capture { index, nodes } => RegexNode::Capture { index: *index, nodes: lower_nodes(nodes) },
            RegexNode::NonCapture { nodes } => RegexNode::NonCapture { nodes: lower_nodes(nodes) },
            RegexNode::Alternate(options) => RegexNode::Alternate(options.iter().map(|option| lower_nodes(option)).collect()),
            RegexNode::Repeat { node, min, max, greedy } => RegexNode::Repeat { node: Box::new(lower_nodes(std::slice::from_ref(node.as_ref()))[0].clone()), min: *min, max: *max, greedy: *greedy },
            other => other.clone(),
        })
        .collect()
}

pub(super) fn match_sequence(nodes: &[RegexNode], chars: &[char], position: usize, groups: &mut Vec<Option<(usize, usize)>>) -> Option<usize> {
    let Some(node) = nodes.first() else {
        return Some(position);
    };
    for end in match_node(node, chars, position, groups) {
        if let Some(result) = match_sequence(&nodes[1..], chars, end, groups) {
            return Some(result);
        }
    }
    None
}

pub(super) fn match_node(node: &RegexNode, chars: &[char], position: usize, groups: &mut Vec<Option<(usize, usize)>>) -> Vec<usize> {
    match node {
        RegexNode::Literal(expected) => match chars.get(position) {
            Some(character) if character == expected => vec![position + 1],
            _ => Vec::new(),
        },
        RegexNode::Any => match chars.get(position) {
            Some(character) if is_match_char(*character) => vec![position + 1],
            _ => Vec::new(),
        },
        RegexNode::Class { ranges, negated } => match chars.get(position) {
            Some(character) => {
                let inside = ranges.iter().any(|(low, high)| class_range_contains(*low, *high, *character));
                if inside != *negated { vec![position + 1] } else { Vec::new() }
            }
            None => Vec::new(),
        },
        RegexNode::CharClass(class, _) => match chars.get(position) {
            Some(character) if class.contains(*character) => vec![position + 1],
            _ => Vec::new(),
        },
        RegexNode::Alternate(options) => match_alternation(options, chars, position, groups),
        RegexNode::Capture { index, nodes } => match_capture(*index, nodes, chars, position, groups),
        RegexNode::NonCapture { nodes } => match_group(nodes, chars, position, groups),
        RegexNode::Repeat { node, min, max, greedy } => repeat_ends(node, chars, position, *min, *max, *greedy, groups),
        RegexNode::Start => if position == 0 { vec![position] } else { Vec::new() },
        RegexNode::End => {
            if chars.get(position).is_none() || is_line_break(chars.get(position).copied()) {
                vec![position]
            } else {
                Vec::new()
            }
        }
        RegexNode::WordBoundary(wanted) => {
            let before = position > 0 && is_word_character(chars[position - 1]);
            let after = chars.get(position).is_some_and(|character| is_word_character(*character));
            if (before != after) == *wanted { vec![position] } else { Vec::new() }
        }
    }
}

/// `[a-z]`-style ranges compare code points; single members (`x`, `\d`, `\w`) test the class itself.
pub(super) fn class_range_contains(low: CharacterClass, high: CharacterClass, character: char) -> bool {
    match (low, high) {
        (CharacterClass::Char(first), CharacterClass::Char(last)) if first != last => first <= character && character <= last,
        _ => low.contains(character),
    }
}

pub(super) fn match_alternation(options: &[Vec<RegexNode>], chars: &[char], position: usize, groups: &mut Vec<Option<(usize, usize)>>) -> Vec<usize> {
    let mut ends = Vec::new();
    for option in options {
        let mut trial = groups.clone();
        if let Some(end) = match_sequence(option, chars, position, &mut trial) {
            groups.clone_from(&trial);
            ends.push(end);
        }
    }
    ends
}

pub(super) fn match_group(nodes: &[RegexNode], chars: &[char], position: usize, groups: &mut Vec<Option<(usize, usize)>>) -> Vec<usize> {
    match_sequence(nodes, chars, position, groups).map_or_else(Vec::new, |end| vec![end])
}

pub(super) fn match_capture(index: usize, nodes: &[RegexNode], chars: &[char], position: usize, groups: &mut Vec<Option<(usize, usize)>>) -> Vec<usize> {
    let Some(end) = match_group(nodes, chars, position, groups).first().copied() else {
        return Vec::new();
    };
    if let Some(slot) = groups.get_mut(index) {
        *slot = Some((position, end));
    }
    vec![end]
}

pub(super) type CaptureGroups = Vec<Option<(usize, usize)>>;
pub(super) type RepeatLevel = Vec<(CaptureGroups, usize)>;

pub(super) fn repeat_ends(
    node: &RegexNode,
    chars: &[char],
    position: usize,
    min: usize,
    max: Option<usize>,
    greedy: bool,
    groups: &mut CaptureGroups,
) -> Vec<usize> {
    let mut levels: Vec<RepeatLevel> = vec![vec![(groups.clone(), position)]];
    for _ in 0..max.unwrap_or(chars.len() + 1) {
        let mut next = Vec::new();
        for (snapshot, end) in levels.last().unwrap() {
            let mut trial = snapshot.clone();
            for candidate in match_node(node, chars, *end, &mut trial) {
                if candidate != *end && !next.iter().any(|(_, seen)| *seen == candidate) {
                    next.push((trial.clone(), candidate));
                }
            }
        }
        if next.is_empty() {
            break;
        }
        levels.push(next);
    }
    let maximum = levels.len() - 1;
    let counts: Vec<usize> = if greedy { (min..=maximum).rev().collect() } else { (min..=maximum).collect() };
    let mut ends = Vec::new();
    for count in counts {
        for (snapshot, end) in &levels[count] {
            groups.clone_from(snapshot);
            ends.push(*end);
        }
    }
    ends
}

pub(super) fn count_groups(nodes: &[RegexNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            RegexNode::Capture { index, nodes } => (*index).max(count_groups(nodes)),
            RegexNode::NonCapture { nodes } => count_groups(nodes),
            RegexNode::Alternate(options) => options.iter().map(|option| count_groups(option)).max().unwrap_or(0),
            RegexNode::Repeat { node, .. } => count_groups(std::slice::from_ref(node)),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}
