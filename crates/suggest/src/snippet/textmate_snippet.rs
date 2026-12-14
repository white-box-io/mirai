use super::*;

pub struct TextmateSnippet {
    pub nodes: Vec<Node>,
    pub(super) root: usize,
}

impl Clone for TextmateSnippet {
    fn clone(&self) -> Self {
        let mut clone = Self { nodes: Vec::with_capacity(self.nodes.len()), root: 0 };
        clone.root = clone.import(self, self.root);
        clone
    }
}

impl TextmateSnippet {
    pub fn new() -> Self {
        let root = Node::new(Kind::Snippet);
        Self { nodes: vec![root], root: 0 }
    }

    pub(super) fn node(&self, id: usize) -> &Node {
        &self.nodes[id]
    }

    pub(super) fn children(&self, id: usize) -> &[usize] {
        &self.nodes[id].children
    }

    pub(super) fn append_child(&mut self, parent: usize, child: usize) {
        self.nodes[child].parent = Some(parent);
        let previous = self.nodes[parent].children.last().copied();
        if self.nodes[child].kind == Kind::Text && previous.is_some_and(|last| self.nodes[last].kind == Kind::Text) {
            let text = self.nodes[child].text.clone();
            self.nodes[previous.unwrap()].text.push_str(&text);
            return;
        }
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
        self.fix_descendants(child);
    }

    pub(super) fn append_choice(&mut self, placeholder: usize, option: &str) {
        self.nodes[placeholder].options.push(option.to_string());
        let existing = self.nodes[placeholder].children.first().copied();
        if let Some(existing) = existing.filter(|&id| self.nodes[id].kind == Kind::Choice) {
            self.nodes[existing].options.push(option.to_string());
            return;
        }
        let choice = self.nodes.len();
        self.nodes.push(Node::new(Kind::Choice));
        self.nodes[choice].options.push(option.to_string());
        self.append_child(placeholder, choice);
    }

    fn fix_descendants(&mut self, id: usize) {
        let children = self.nodes[id].children.clone();
        for child in children {
            self.nodes[child].parent = Some(id);
            self.fix_descendants(child);
        }
    }

    pub fn import(&mut self, other: &TextmateSnippet, node: usize) -> usize {
        let imported = self.nodes.len();
        self.nodes.push(other.nodes[node].clone());
        self.nodes[imported].children.clear();
        let children = other.nodes[node].children.clone();
        for child in children {
            let imported_child = self.import(other, child);
            self.nodes[imported_child].parent = Some(imported);
            self.nodes[imported].children.push(imported_child);
        }
        imported
    }

    pub fn replace(&mut self, child: usize, replacements: Vec<usize>) {
        let Some(parent) = self.nodes[child].parent else {
            return;
        };
        for replacement in &replacements {
            self.nodes[*replacement].parent = Some(parent);
        }
        let position = self.nodes[parent].children.iter().position(|candidate| *candidate == child).unwrap();
        let count = replacements.len();
        self.nodes[parent].children.splice(position..position + 1, replacements);
        let added: Vec<usize> = self.nodes[parent].children.iter().skip(position).take(count).copied().collect();
        for replacement in added {
            self.fix_descendants(replacement);
        }
    }

    pub fn root(&self) -> usize {
        self.root
    }

    pub(super) fn walk(&self, mut visitor: impl FnMut(usize) -> bool) {
        let mut stack: Vec<usize> = self.nodes[self.root].children.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            if !visitor(id) {
                break;
            }
            for child in self.nodes[id].children.iter().rev() {
                stack.push(*child);
            }
        }
    }

    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for id in &self.nodes[self.root].children {
            self.append_plain_text(*id, &mut out);
        }
        out
    }

    fn append_plain_text(&self, id: usize, out: &mut String) {
        let node = self.node(id);
        match node.kind {
            Kind::Text => out.push_str(&node.text),
            Kind::Choice => out.push_str(node.options.first().map_or("", |option| option.as_str())),
            Kind::Transform => {}
            _ => {
                for child in &node.children {
                    self.append_plain_text(*child, out);
                }
            }
        }
    }

    /// Byte offset of the node in `to_plain_text`; `None` for a node that is not part of this snippet.
    pub fn offset(&self, target: usize) -> Option<usize> {
        let mut position = 0;
        let mut found = false;
        self.walk(|id| {
            if id == target {
                found = true;
                return false;
            }
            position += self.node(id).len();
            true
        });
        found.then_some(position)
    }

    pub fn placeholders(&self) -> Vec<usize> {
        let mut all = Vec::new();
        let mut last: Option<usize> = None;
        self.walk(|id| {
            let node = self.node(id);
            if node.kind == Kind::Placeholder {
                all.push(id);
                last = match last {
                    None => Some(id),
                    Some(current) if self.node(current).index < node.index => Some(id),
                    Some(current) => Some(current),
                };
            }
            true
        });
        all
    }

    pub fn last_placeholder(&self) -> Option<usize> {
        let mut last: Option<usize> = None;
        self.walk(|id| {
            let node = self.node(id);
            if node.kind == Kind::Placeholder {
                last = match last {
                    None => Some(id),
                    Some(current) if self.node(current).index < node.index => Some(id),
                    Some(current) => Some(current),
                };
            }
            true
        });
        last
    }

    pub fn enclosing_placeholders(&self, placeholder: usize) -> Vec<usize> {
        let mut enclosing = Vec::new();
        let mut current = self.node(placeholder).parent;
        while let Some(id) = current {
            if self.node(id).kind == Kind::Placeholder {
                enclosing.push(id);
            }
            current = self.node(id).parent;
        }
        enclosing
    }

    /// Wraps every placeholder the way VS Code's snippet session does to build tab stops.
    pub fn tab_stops(&self) -> Vec<Vec<Range<usize>>> {
        let mut placeholders = self.placeholders();
        placeholders.sort_by(|&a, &b| self.node(a).compare_by_index(self.node(b)));
        let mut stops: Vec<(usize, Vec<Range<usize>>)> = Vec::new();
        for placeholder in placeholders {
            let node = self.node(placeholder);
            if !node.is_final_tabstop() && node.transform.is_some() {
                continue;
            }
            match stops.last_mut() {
                Some((index, ranges)) if *index == node.index => ranges.push(self.placeholder_range(placeholder)),
                _ => stops.push((node.index, vec![self.placeholder_range(placeholder)])),
            }
        }
        stops.into_iter().map(|(_, ranges)| ranges).collect()
    }

    fn placeholder_range(&self, placeholder: usize) -> Range<usize> {
        let start = self.offset(placeholder).unwrap_or(0);
        start..start + self.full_len(placeholder)
    }

    fn full_len(&self, id: usize) -> usize {
        let node = self.node(id);
        let mut length = node.len();
        for child in &node.children {
            length += self.full_len(*child);
        }
        if node.kind == Kind::Placeholder
            && let Some(transform) = &node.transform
        {
                return ResolvedTransform { regexp: transform.regexp.clone(), flags: transform.flags, pieces: &node.pieces }
                    .resolve(&self.to_plain_text()[self.offset(id).unwrap_or(0)..][..length])
                    .chars()
                    .count();
        }
        length
    }

    pub fn to_textmate_string(&self) -> String {
        let mut out = String::new();
        for id in &self.nodes[self.root].children {
            self.append_textmate(*id, &mut out);
        }
        out
    }

    fn append_textmate(&self, id: usize, out: &mut String) {
        let node = self.node(id);
        match node.kind {
            Kind::Text => out.push_str(&escape(&node.text)),
            Kind::Choice => out.push_str(&node.options.iter().map(|option| escape_choice(option)).collect::<Vec<_>>().join(",")),
            Kind::Placeholder => {
                let transform = node.transform.clone().map(|transform| transform_text(transform, self, id)).unwrap_or_default();
                if node.children.is_empty() && node.transform.is_none() {
                    out.push_str(&format!("${}", node.index));
                } else if node.children.is_empty() {
                    out.push_str(&format!("${{{}{}}}", node.index, transform));
                } else if !node.options.is_empty() {
                    out.push_str(&format!("${{{}|{}|{}}}", node.index, node.options.iter().map(|o| escape_choice(o)).collect::<Vec<_>>().join(","), transform));
                } else {
                    out.push_str(&format!("${{{}:", node.index));
                    for child in &node.children {
                        self.append_textmate(*child, out);
                    }
                    out.push_str(&transform);
                    out.push('}');
                }
            }
            Kind::Variable => {
                let transform = node.transform.clone().map(|transform| transform_text(transform, self, id)).unwrap_or_default();
                if node.children.is_empty() {
                    out.push_str(&format!("${{{}{}}}", node.name, transform));
                } else {
                    out.push_str(&format!("${{{}:", node.name));
                    for child in &node.children {
                        self.append_textmate(*child, out);
                    }
                    out.push_str(&transform);
                    out.push('}');
                }
            }
            Kind::Transform => out.push_str(&transform_text(node.transform.clone().unwrap(), self, id)),
            Kind::Snippet => {
                for child in &node.children {
                    self.append_textmate(*child, out);
                }
            }
        }
    }
}

impl Default for TextmateSnippet {
    fn default() -> Self {
        Self::new()
    }
}

pub(super) fn transform_text(transform: Transform, snippet: &TextmateSnippet, owner: usize) -> String {
    let mut format = String::new();
    for piece in &snippet.nodes[owner].pieces {
        push_textmate_piece(piece, &mut format);
    }
    format!("/{}/{}/{}", transform.regexp.map_or(String::new(), |regex| regex.source), format, transform.flags.text())
}

pub(super) fn push_textmate_piece(piece: &Piece, out: &mut String) {
    match piece {
        Piece::Literal(text) => out.push_str(&escape(text)),
        Piece::Escape(text) => out.push_str(&escape(text)),
        Piece::FormatString { index, shorthand_name, if_value, else_value } => {
            out.push_str(&format!("${{{index}"));
            if let Some(name) = shorthand_name {
                out.push_str(&format!(":/{name}"));
            } else if if_value.is_some() && else_value.is_some() {
                out.push_str(&format!(":?{}:{}", if_value.as_deref().unwrap_or(""), else_value.as_deref().unwrap_or("")));
            } else if let Some(value) = if_value {
                out.push_str(&format!(":+{value}"));
            } else if let Some(value) = else_value {
                out.push_str(&format!(":-{value}"));
            }
            out.push('}');
        }
    }
}
