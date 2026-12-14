use super::*;

pub struct SnippetParser {
    scanner: Scanner,
    token: Token,
}

impl SnippetParser {
    pub fn new() -> Self {
        Self { scanner: Scanner::new(), token: Token { kind: TokenType::Eof, pos: 0, len: 0 } }
    }

    /// Escapes `$`, `}` and `\` so the value can be embedded in a snippet.
    pub fn escape(value: &str) -> String {
        escape(value)
    }

    /// The text a snippet inserts, without placeholders, tab stops or variables.
    pub fn as_insert_text(value: &str) -> String {
        Self::new().parse(value, false, false).to_plain_text()
    }

    pub fn guess_needs_clipboard(template: &str) -> bool {
        template.contains("${CLIPBOARD") || template.contains("$CLIPBOARD")
    }

    pub fn parse(&mut self, value: &str, insert_final_tabstop: bool, enforce_final_tabstop: bool) -> TextmateSnippet {
        let mut snippet = TextmateSnippet::new();
        self.parse_fragment(value, &mut snippet);
        if (enforce_final_tabstop || insert_final_tabstop)
            && snippet.placeholders().iter().all(|&id| snippet.node(id).index != 0)
        {
                let final_tabstop = snippet.nodes.len();
                snippet.nodes.push(Node::new(Kind::Placeholder));
                snippet.append_child(snippet.root, final_tabstop);
        }
        snippet
    }

    fn parse_fragment(&mut self, value: &str, snippet: &mut TextmateSnippet) {
        let offset = snippet.children(snippet.root).len();
        self.scanner.text(value);
        self.token = self.scanner.next();
        while self.parse_one(snippet.root, snippet) {}

        let mut defaults: Vec<(usize, Option<Vec<usize>>)> = Vec::new();
        let mut incomplete = Vec::new();
        snippet.walk(|id| {
            let node = snippet.node(id);
            if node.kind == Kind::Placeholder {
                if node.is_final_tabstop() {
                    set_default(&mut defaults, 0, None);
                } else if find_default(&defaults, node.index).is_none() && !node.children.is_empty() {
                    set_default(&mut defaults, node.index, Some(node.children.clone()));
                } else {
                    incomplete.push(id);
                }
            }
            true
        });

        let mut stack = Vec::new();
        for placeholder in incomplete {
            fill_in_incomplete(snippet, placeholder, &defaults, &mut stack);
        }
        let _ = offset;
    }

    fn accept(&mut self, kind: Option<TokenType>) -> bool {
        if kind.is_none() || Some(self.token.kind) == kind {
            self.token = self.scanner.next();
            return true;
        }
        false
    }

    fn accept_value(&mut self, kind: TokenType) -> Option<String> {
        if self.token.kind == kind {
            let text = self.scanner.token_text(self.token).to_string();
            self.token = self.scanner.next();
            return Some(text);
        }
        None
    }

    fn accept_any_value(&mut self) -> Option<String> {
        if self.token.kind != TokenType::Eof {
            let text = self.scanner.token_text(self.token).to_string();
            self.token = self.scanner.next();
            return Some(text);
        }
        None
    }

    fn back_to(&mut self, token: Token) -> bool {
        self.scanner.pos = token.pos + token.len;
        self.token = token;
        false
    }

    fn until(&mut self, kind: TokenType) -> Option<String> {
        let start = self.token;
        while self.token.kind != kind {
            if self.token.kind == TokenType::Eof {
                return None;
            }
            if self.token.kind == TokenType::Backslash {
                let next_kind = self.scanner.next().kind;
                if next_kind != TokenType::Dollar && next_kind != TokenType::CurlyClose && next_kind != TokenType::Backslash {
                    return None;
                }
            }
            self.token = self.scanner.next();
        }
        let value = unescape(&self.scanner.value[start.pos..self.token.pos]);
        self.token = self.scanner.next();
        Some(value)
    }

    fn push_text(&self, parent: usize, text: String, snippet: &mut TextmateSnippet) {
        let id = snippet.nodes.len();
        let mut node = Node::new(Kind::Text);
        node.text = text;
        snippet.nodes.push(node);
        snippet.append_child(parent, id);
    }

    fn parse_one(&mut self, parent: usize, snippet: &mut TextmateSnippet) -> bool {
        if self.parse_escaped(parent, snippet) {
            return true;
        }
        if self.parse_tabstop_or_variable_name(parent, snippet) {
            return true;
        }
        if self.parse_complex_placeholder(parent, snippet) {
            return true;
        }
        if self.parse_complex_variable(parent, snippet) {
            return true;
        }
        self.parse_anything(parent, snippet)
    }

    fn parse_escaped(&mut self, parent: usize, snippet: &mut TextmateSnippet) -> bool {
        let Some(value) = self.accept_value(TokenType::Backslash) else {
            return false;
        };
        let escaped = self
            .accept_value(TokenType::Dollar)
            .or_else(|| self.accept_value(TokenType::CurlyClose))
            .or_else(|| self.accept_value(TokenType::Backslash))
            .unwrap_or(value);
        self.push_text(parent, escaped, snippet);
        true
    }

    fn parse_tabstop_or_variable_name(&mut self, parent: usize, snippet: &mut TextmateSnippet) -> bool {
        let token = self.token;
        let matched = self.accept(Some(TokenType::Dollar))
            && {
                let variable = self.accept_value(TokenType::VariableName);
                let value = match variable {
                    Some(value) => Some(value),
                    None => self.accept_value(TokenType::Int),
                };
                match value {
                    Some(text) => {
                        let is_tabstop = !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
                        let id = snippet.nodes.len();
                        let mut node = Node::new(if is_tabstop { Kind::Placeholder } else { Kind::Variable });
                        node.index = if is_tabstop { text.parse().unwrap_or(0) } else { 0 };
                        node.name = if is_tabstop { String::new() } else { text };
                        snippet.nodes.push(node);
                        snippet.append_child(parent, id);
                        true
                    }
                    None => false,
                }
            };
        if !matched {
            return self.back_to(token);
        }
        true
    }

}

mod placeholders;
mod format_parsing;
impl Default for SnippetParser {
    fn default() -> Self {
        Self::new()
    }
}
