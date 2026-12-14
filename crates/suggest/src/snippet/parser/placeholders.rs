use super::*;

impl SnippetParser {
    pub(super) fn parse_complex_placeholder(&mut self, parent: usize, snippet: &mut TextmateSnippet) -> bool {
        let token = self.token;
        if !self.accept(Some(TokenType::Dollar)) {
            return self.back_to(token);
        }
        if !self.accept(Some(TokenType::CurlyOpen)) {
            return self.back_to(token);
        }
        let Some(index) = self.accept_value(TokenType::Int) else {
            return self.back_to(token);
        };

        let placeholder = snippet.nodes.len();
        let mut node = Node::new(Kind::Placeholder);
        node.index = index.parse().unwrap_or(0);
        snippet.nodes.push(node);

        if self.accept(Some(TokenType::Colon)) {
            loop {
                if self.accept(Some(TokenType::CurlyClose)) {
                    snippet.append_child(parent, placeholder);
                    return true;
                }
                if self.parse_one(placeholder, snippet) {
                    continue;
                }
                let mut fallback = Node::new(Kind::Text);
                fallback.text = format!("${{{index}:") + &self.scanner.value[self.token.pos..].chars().take(1).collect::<String>();
                self.token = self.scanner.next();
                let fallback = self.add_node(fallback, parent, snippet);
                snippet.append_child(parent, fallback);
                for child in snippet.children(placeholder).to_vec() {
                    snippet.append_child(parent, child);
                }
                return true;
            }
        }

        if snippet.node(placeholder).index > 0 && self.accept(Some(TokenType::Pipe)) {
            loop {
                let mut values = Vec::new();
                let mut valid = true;
                loop {
                    if self.token.kind == TokenType::Comma || self.token.kind == TokenType::Pipe || self.token.kind == TokenType::Eof {
                        break;
                    }
                    let value = if let Some(value) = self.accept_value(TokenType::Backslash) {
                        self.accept_value(TokenType::Comma)
                            .or_else(|| self.accept_value(TokenType::Pipe))
                            .or_else(|| self.accept_value(TokenType::Backslash))
                            .unwrap_or(value)
                    } else {
                        match self.accept_any_value() {
                            Some(text) => text,
                            None => {
                                valid = false;
                                break;
                            }
                        }
                    };
                    values.push(value);
                }
                if !valid || values.is_empty() {
                    return self.back_to(token);
                }
                snippet.append_choice(placeholder, &values.concat());
                if self.accept(Some(TokenType::Comma)) {
                    continue;
                }
                if self.accept(Some(TokenType::Pipe)) && self.accept(Some(TokenType::CurlyClose)) {
                        snippet.append_child(parent, placeholder);
                        return true;
                }
                return self.back_to(token);
            }
        }

        if self.accept(Some(TokenType::Forwardslash)) {
            if self.parse_transform(placeholder, snippet) {
                snippet.append_child(parent, placeholder);
                return true;
            }
            return self.back_to(token);
        }

        if self.accept(Some(TokenType::CurlyClose)) {
            snippet.append_child(parent, placeholder);
            return true;
        }

        self.back_to(token)
    }

    pub(super) fn parse_complex_variable(&mut self, parent: usize, snippet: &mut TextmateSnippet) -> bool {
        let token = self.token;
        if !self.accept(Some(TokenType::Dollar)) {
            return self.back_to(token);
        }
        if !self.accept(Some(TokenType::CurlyOpen)) {
            return self.back_to(token);
        }
        let Some(name) = self.accept_value(TokenType::VariableName) else {
            return self.back_to(token);
        };

        let variable = snippet.nodes.len();
        let mut node = Node::new(Kind::Variable);
        node.name = name.clone();
        snippet.nodes.push(node);

        if self.accept(Some(TokenType::Colon)) {
            loop {
                if self.accept(Some(TokenType::CurlyClose)) {
                    snippet.append_child(parent, variable);
                    return true;
                }
                if self.parse_one(variable, snippet) {
                    continue;
                }
                let mut fallback = Node::new(Kind::Text);
                fallback.text = format!("${{{name}:") + &self.scanner.value[self.token.pos..].chars().take(1).collect::<String>();
                self.token = self.scanner.next();
                let fallback = self.add_node(fallback, parent, snippet);
                snippet.append_child(parent, fallback);
                for child in snippet.children(variable).to_vec() {
                    snippet.append_child(parent, child);
                }
                return true;
            }
        }

        if !snippet.children(variable).is_empty() {
            // `${var:<default>}` was parsed above; a transform after default text is not supported.
            return self.back_to(token);
        }

        if self.accept(Some(TokenType::Forwardslash)) {
            if self.parse_transform(variable, snippet) {
                snippet.append_child(parent, variable);
                return true;
            }
            return self.back_to(token);
        }

        if self.accept(Some(TokenType::CurlyClose)) {
            snippet.append_child(parent, variable);
            return true;
        }

        self.back_to(token)
    }
}
