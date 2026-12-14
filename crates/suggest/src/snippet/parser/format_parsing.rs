use super::*;

impl SnippetParser {
    pub(super) fn add_node(&self, mut node: Node, parent: usize, snippet: &mut TextmateSnippet) -> usize {
        node.parent = Some(parent);
        let id = snippet.nodes.len();
        snippet.nodes.push(node);
        id
    }

    pub(super) fn parse_transform(&mut self, owner: usize, snippet: &mut TextmateSnippet) -> bool {
        let mut regex_value = String::new();
        let mut regex_options = String::new();
        let mut pieces = Vec::new();

        loop {
            if self.accept(Some(TokenType::Forwardslash)) {
                break;
            }
            if let Some(escaped) = self.accept_value(TokenType::Backslash) {
                let escaped = self.accept_value(TokenType::Forwardslash).unwrap_or(escaped);
                regex_value.push_str(&escaped);
                continue;
            }
            if self.token.kind != TokenType::Eof {
                regex_value.push_str(&self.accept_any_value().unwrap_or_default());
                continue;
            }
            return false;
        }

        loop {
            if self.accept(Some(TokenType::Forwardslash)) {
                break;
            }
            if let Some(escaped) = self.accept_value(TokenType::Backslash) {
                let escaped = self
                    .accept_value(TokenType::Backslash)
                    .or_else(|| self.accept_value(TokenType::Forwardslash))
                    .unwrap_or(escaped);
                pieces.push(Piece::Escape(escaped));
                continue;
            }
            if self.parse_format_string(&mut pieces) {
                continue;
            }
            if self.parse_anything_piece(&mut pieces) {
                continue;
            }
            return false;
        }

        loop {
            if self.accept(Some(TokenType::CurlyClose)) {
                break;
            }
            if self.token.kind != TokenType::Eof {
                regex_options.push_str(&self.accept_any_value().unwrap_or_default());
                continue;
            }
            return false;
        }

        let Some(flags) = Flags::parse(&regex_options) else {
            return false;
        };
        // VS Code: `new RegExp` throws on a bad pattern and the whole transform is not a transform.
        let Some(nodes) = parse_regex(&regex_value) else {
            return false;
        };
        let regexp = Regex { source: regex_value, nodes };
        let transform = Transform { regexp: Some(regexp), flags };
        snippet.nodes[owner].transform = Some(transform);
        snippet.nodes[owner].pieces = pieces;
        true
    }

    pub(super) fn parse_format_string(&mut self, pieces: &mut Vec<Piece>) -> bool {
        let token = self.token;
        if !self.accept(Some(TokenType::Dollar)) {
            return false;
        }
        let complex = self.accept(Some(TokenType::CurlyOpen));
        let Some(index) = self.accept_value(TokenType::Int) else {
            return self.back_to(token);
        };
        let index: usize = index.parse().unwrap_or(0);

        if !complex {
            pieces.push(Piece::FormatString { index, shorthand_name: None, if_value: None, else_value: None });
            return true;
        }
        if self.accept(Some(TokenType::CurlyClose)) {
            pieces.push(Piece::FormatString { index, shorthand_name: None, if_value: None, else_value: None });
            return true;
        }
        if !self.accept(Some(TokenType::Colon)) {
            return self.back_to(token);
        }

        if self.accept(Some(TokenType::Forwardslash)) {
            let shorthand = self.accept_value(TokenType::VariableName);
            let Some(shorthand) = shorthand else {
                return self.back_to(token);
            };
            if !self.accept(Some(TokenType::CurlyClose)) {
                return self.back_to(token);
            }
            pieces.push(Piece::FormatString { index, shorthand_name: Some(shorthand), if_value: None, else_value: None });
            return true;
        }

        if self.accept(Some(TokenType::Plus)) {
            if let Some(if_value) = self.until(TokenType::CurlyClose) {
                pieces.push(Piece::FormatString { index, shorthand_name: None, if_value: Some(if_value), else_value: None });
                return true;
            }
        } else if self.accept(Some(TokenType::Dash)) {
            if let Some(else_value) = self.until(TokenType::CurlyClose) {
                pieces.push(Piece::FormatString { index, shorthand_name: None, if_value: None, else_value: Some(else_value) });
                return true;
            }
        } else if self.accept(Some(TokenType::QuestionMark)) {
            if let Some(if_value) = self.until(TokenType::Colon)
                && let Some(else_value) = self.until(TokenType::CurlyClose)
            {
                    pieces.push(Piece::FormatString {
                        index,
                        shorthand_name: None,
                        if_value: Some(if_value),
                        else_value: Some(else_value),
                    });
                    return true;
            }
        } else if let Some(else_value) = self.until(TokenType::CurlyClose) {
            pieces.push(Piece::FormatString { index, shorthand_name: None, if_value: None, else_value: Some(else_value) });
            return true;
        }

        self.back_to(token)
    }

    pub(super) fn parse_anything_piece(&mut self, pieces: &mut Vec<Piece>) -> bool {
        match self.accept_any_value() {
            Some(text) => {
                pieces.push(Piece::Literal(text));
                true
            }
            None => false,
        }
    }

    pub(super) fn parse_anything(&mut self, parent: usize, snippet: &mut TextmateSnippet) -> bool {
        if self.token.kind == TokenType::Eof {
            return false;
        }
        let text = self.scanner.token_text(self.token).to_string();
        self.push_text(parent, text, snippet);
        self.accept(None);
        true
    }
}
