#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenType {
    Dollar,
    Colon,
    Comma,
    CurlyOpen,
    CurlyClose,
    Backslash,
    Forwardslash,
    Pipe,
    Int,
    VariableName,
    Format,
    Plus,
    Dash,
    QuestionMark,
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenType,
    pub pos: usize,
    pub len: usize,
}

pub struct Scanner {
    pub(super) value: String,
    pub(super) pos: usize,
}

pub(super) fn is_digit_character(c: char) -> bool {
    c.is_ascii_digit()
}

pub(super) fn is_variable_character(c: char) -> bool {
    c == '_' || c.is_ascii_lowercase() || c.is_ascii_uppercase()
}

pub(super) fn static_token_type(c: char) -> Option<TokenType> {
    match c {
        '$' => Some(TokenType::Dollar),
        ':' => Some(TokenType::Colon),
        ',' => Some(TokenType::Comma),
        '{' => Some(TokenType::CurlyOpen),
        '}' => Some(TokenType::CurlyClose),
        '\\' => Some(TokenType::Backslash),
        '/' => Some(TokenType::Forwardslash),
        '|' => Some(TokenType::Pipe),
        '+' => Some(TokenType::Plus),
        '-' => Some(TokenType::Dash),
        '?' => Some(TokenType::QuestionMark),
        _ => None,
    }
}

impl Scanner {
    pub fn new() -> Self {
        Self { value: String::new(), pos: 0 }
    }

    pub fn text(&mut self, value: &str) {
        self.value = value.to_string();
        self.pos = 0;
    }

    pub fn token_text(&self, token: Token) -> &str {
        let end = (token.pos + token.len).min(self.value.len());
        &self.value[token.pos..end]
    }

    fn byte_at(&self, char_index: usize) -> usize {
        self.value.char_indices().nth(char_index).map_or(self.value.len(), |(byte, _)| byte)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Token {
        let start = self.byte_at(self.pos);
        if start >= self.value.len() {
            return Token { kind: TokenType::Eof, pos: start, len: 0 };
        }
        let ch = self.value[start..].chars().next().unwrap();

        if let Some(kind) = static_token_type(ch) {
            self.pos += 1;
            return Token { kind, pos: start, len: ch.len_utf8() };
        }

        if is_digit_character(ch) {
            let mut all: String = String::new();
            for digit in self.value[start..].chars().take_while(|c| is_digit_character(*c)) {
                all.push(digit);
            }
            self.pos += all.chars().count();
            return Token { kind: TokenType::Int, pos: start, len: all.len() };
        }

        if is_variable_character(ch) {
            let mut all: String = String::new();
            for name in self.value[start..]
                .chars()
                .take_while(|c| is_variable_character(*c) || is_digit_character(*c))
            {
                all.push(name);
            }
            self.pos += all.chars().count();
            return Token { kind: TokenType::VariableName, pos: start, len: all.len() };
        }

        let mut all: String = String::new();
        for other in self.value[start..].chars() {
            if static_token_type(other).is_some() || is_digit_character(other) || is_variable_character(other) {
                break;
            }
            all.push(other);
        }
        self.pos += all.chars().count();
        Token { kind: TokenType::Format, pos: start, len: all.len() }
    }
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}
