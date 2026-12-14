//! A small HTML tokenizer: start tags with attributes, end tags and text. Enough for bookmark files.

#[derive(Debug, PartialEq)]
pub(super) enum Token {
    Start { name: String, attributes: Vec<(String, String)> },
    End { name: String },
    Text(String),
}

pub(super) fn attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

pub(super) fn tokenize(html: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let (token, remaining) = next_token(rest);
        if let Some(token) = token {
            tokens.push(token);
        }
        rest = remaining;
    }
    tokens
}

fn next_token(input: &str) -> (Option<Token>, &str) {
    if let Some(after) = input.strip_prefix("<!--") {
        return (None, after.split_once("-->").map_or("", |(_, tail)| tail));
    }
    if let Some(after) = input.strip_prefix("<!") {
        return (None, after.split_once('>').map_or("", |(_, tail)| tail));
    }
    if input.starts_with('<') && starts_a_tag(&input[1..]) {
        return read_tag(&input[1..]);
    }
    let skip = usize::from(input.starts_with('<'));
    let end = input[skip..].find('<').map_or(input.len(), |found| found + skip);
    (Some(Token::Text(decode_entities(&input[..end]))), &input[end..])
}

fn starts_a_tag(after_bracket: &str) -> bool {
    let name_start = after_bracket.strip_prefix('/').unwrap_or(after_bracket);
    name_start.chars().next().is_some_and(|first| first.is_ascii_alphabetic())
}

fn read_tag(input: &str) -> (Option<Token>, &str) {
    let (closing, input) = match input.strip_prefix('/') {
        Some(after) => (true, after),
        None => (false, input),
    };
    let name_end = input.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(input.len());
    let name = input[..name_end].to_ascii_lowercase();
    let (attributes, rest) = read_attributes(&input[name_end..]);
    let token = if closing { Token::End { name } } else { Token::Start { name, attributes } };
    (Some(token), rest)
}

fn read_attributes(mut input: &str) -> (Vec<(String, String)>, &str) {
    let mut attributes = Vec::new();
    loop {
        input = input.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if input.is_empty() {
            return (attributes, "");
        }
        if let Some(after) = input.strip_prefix('>') {
            return (attributes, after);
        }
        if let Some(after) = input.strip_prefix('=') {
            input = after;
            continue;
        }
        let name_end = input.find(|c: char| c.is_whitespace() || c == '=' || c == '>' || c == '/').unwrap_or(input.len());
        let name = input[..name_end].to_ascii_lowercase();
        input = input[name_end..].trim_start();
        let value = match input.strip_prefix('=') {
            Some(after) => {
                let (value, rest) = read_value(after.trim_start());
                input = rest;
                value
            }
            None => String::new(),
        };
        attributes.push((name, decode_entities(&value)));
    }
}

fn read_value(input: &str) -> (String, &str) {
    let quote = input.chars().next().filter(|c| *c == '"' || *c == '\'');
    match quote {
        Some(quote) => {
            let body = &input[1..];
            match body.find(quote) {
                Some(end) => (body[..end].to_string(), &body[end + 1..]),
                None => (body.to_string(), ""),
            }
        }
        None => {
            let end = input.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(input.len());
            (input[..end].to_string(), &input[end..])
        }
    }
}

pub(super) fn decode_entities(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        match decode_one_entity(rest) {
            Some((character, length)) => {
                decoded.push(character);
                rest = &rest[length..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

fn decode_one_entity(input: &str) -> Option<(char, usize)> {
    let end = input.find(';').filter(|end| *end <= 10)?;
    let name = &input[1..end];
    let character = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => numeric_entity(name)?,
    };
    Some((character, end + 1))
}

fn numeric_entity(name: &str) -> Option<char> {
    let digits = name.strip_prefix('#')?;
    let code = match digits.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => digits.parse().ok()?,
    };
    char::from_u32(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reads_tags_attributes_and_text() {
        let tokens = tokenize(r#"<DT><A HREF="https://a.com/?x=1&amp;y=2" add_date='1'>A &lt;b&gt;</A>"#);
        assert_eq!(tokens.len(), 4);
        let Token::Start { attributes, .. } = &tokens[1] else { panic!("expected a start tag") };
        assert_eq!(attribute(attributes, "href"), Some("https://a.com/?x=1&y=2"));
        assert_eq!(attribute(attributes, "add_date"), Some("1"));
        assert_eq!(tokens[2], Token::Text("A <b>".into()));
        assert_eq!(tokens[3], Token::End { name: "a".into() });
    }

    #[::core::prelude::v1::test]
    fn comments_doctype_and_stray_brackets() {
        let tokens = tokenize("<!DOCTYPE x><!-- <a href=no> -->1 < 2");
        assert_eq!(tokens, vec![Token::Text("1 ".into()), Token::Text("< 2".into())]);
    }

    #[::core::prelude::v1::test]
    fn numeric_entities_and_unknown_ones() {
        assert_eq!(decode_entities("&#65;&#x42;&bogus; &"), "AB&bogus; &");
    }
}
