//! A small `when` clause evaluator for contributed views, containers and menus: `key`, `!key`, `a && b`, `a || b`,
//! `key == value`, `key != value`, parentheses. Unknown keys are false, as in VS Code.

use std::collections::HashMap;

use serde_json::Value;

/// Whether `clause` holds with `context`. An empty clause always holds.
pub fn holds(clause: &str, context: &HashMap<String, Value>) -> bool {
    let clause = clause.trim();
    if clause.is_empty() {
        return true;
    }
    let tokens = tokenize(clause);
    let mut parser = Parser { tokens: &tokens, at: 0, context };
    parser.or()
}

/// Adds the platform keys (`isWindows`, ...), which no extension sets.
pub fn add_platform_keys(context: &mut HashMap<String, Value>) {
    context.insert("isWindows".into(), Value::Bool(cfg!(target_os = "windows")));
    context.insert("isMac".into(), Value::Bool(cfg!(target_os = "macos")));
    context.insert("isLinux".into(), Value::Bool(cfg!(target_os = "linux")));
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    And,
    Or,
    Not,
    Eq,
    NotEq,
    Open,
    Close,
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        let next = chars.get(index + 1).copied();
        match (c, next) {
            (' ' | '\t', _) => index += 1,
            ('&', Some('&')) => {
                tokens.push(Token::And);
                index += 2;
            }
            ('|', Some('|')) => {
                tokens.push(Token::Or);
                index += 2;
            }
            ('=', Some('=')) => {
                tokens.push(Token::Eq);
                index += if chars.get(index + 2) == Some(&'=') { 3 } else { 2 };
            }
            ('!', Some('=')) => {
                tokens.push(Token::NotEq);
                index += if chars.get(index + 2) == Some(&'=') { 3 } else { 2 };
            }
            ('!', _) => {
                tokens.push(Token::Not);
                index += 1;
            }
            ('(', _) => {
                tokens.push(Token::Open);
                index += 1;
            }
            (')', _) => {
                tokens.push(Token::Close);
                index += 1;
            }
            ('\'' | '"', _) => {
                let quote = c;
                let start = index + 1;
                let mut end = start;
                while end < chars.len() && chars[end] != quote {
                    end += 1;
                }
                tokens.push(Token::Word(chars[start..end.min(chars.len())].iter().collect()));
                index = end + 1;
            }
            _ => {
                let start = index;
                while index < chars.len() && !matches!(chars[index], ' ' | '\t' | '&' | '|' | '=' | '!' | '(' | ')') {
                    index += 1;
                }
                // A lone `&`, `|` or `=` (as in `=~ /regex/`, which this evaluator does not know) is a word of its
                // own, so the loop always moves on.
                if index == start {
                    index += 1;
                }
                tokens.push(Token::Word(chars[start..index].iter().collect()));
            }
        }
    }
    tokens
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    context: &'a HashMap<String, Value>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn or(&mut self) -> bool {
        let mut value = self.and();
        while self.peek() == Some(&Token::Or) {
            self.at += 1;
            let right = self.and();
            value = value || right;
        }
        value
    }

    fn and(&mut self) -> bool {
        let mut value = self.unary();
        while self.peek() == Some(&Token::And) {
            self.at += 1;
            let right = self.unary();
            value = value && right;
        }
        value
    }

    fn unary(&mut self) -> bool {
        match self.peek() {
            Some(Token::Not) => {
                self.at += 1;
                !self.unary()
            }
            Some(Token::Open) => {
                self.at += 1;
                let value = self.or();
                if self.peek() == Some(&Token::Close) {
                    self.at += 1;
                }
                value
            }
            _ => self.comparison(),
        }
    }

    fn comparison(&mut self) -> bool {
        let Some(Token::Word(key)) = self.peek().cloned() else {
            self.at += 1;
            return false;
        };
        self.at += 1;
        let value = self.context.get(&key);
        match self.peek() {
            Some(Token::Eq | Token::NotEq) => {
                let negate = self.peek() == Some(&Token::NotEq);
                self.at += 1;
                let Some(Token::Word(expected)) = self.peek().cloned() else { return false };
                self.at += 1;
                let equal = value.is_some_and(|value| text_of(value) == expected);
                equal != negate
            }
            _ => match key.as_str() {
                "true" => true,
                "false" => false,
                _ => value.is_some_and(truthy),
            },
        }
    }
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context() -> HashMap<String, Value> {
        HashMap::from([("a".to_string(), json!(true)), ("view".to_string(), json!("claude")), ("zero".to_string(), json!(0))])
    }

    #[test]
    fn clauses() {
        let context = context();
        assert!(holds("", &context));
        assert!(holds("a", &context));
        assert!(!holds("b", &context));
        assert!(holds("!b", &context));
        assert!(holds("a && !b", &context));
        assert!(holds("b || a", &context));
        assert!(holds("view == claude", &context));
        assert!(holds("view == 'claude'", &context));
        assert!(holds("view != other", &context));
        assert!(!holds("zero", &context));
        assert!(holds("!(b && a)", &context));
        assert!(holds("!claude-code:doesNotSupportSecondarySidebar", &context));
    }

    /// Keybindings use operators this evaluator does not know; they must end, not loop.
    #[test]
    fn unknown_operators_end() {
        let context = context();
        assert!(!holds("resourceFilename =~ /\\.php$/", &context));
        assert!(!holds("b & a", &context));
        assert!(!holds("b | b", &context));
        assert!(!holds("b = c", &context));
        assert_eq!(tokenize("a =~ /x/").len(), 4);
    }
}
