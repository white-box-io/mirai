//! Cheap token estimate. Words cost about one token per four letters, every symbol costs one, whitespace is free.

pub fn estimate(text: &str) -> usize {
    let mut tokens = 0;
    let mut word_length = 0;
    for character in text.chars() {
        if character.is_alphanumeric() && character.is_ascii() {
            word_length += 1;
            continue;
        }
        tokens += word_tokens(word_length);
        word_length = 0;
        if !character.is_whitespace() {
            tokens += 1;
        }
    }
    tokens + word_tokens(word_length)
}

fn word_tokens(word_length: usize) -> usize {
    if word_length == 0 { 0 } else { ((word_length + 2) / 4).max(1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_costs_nothing() {
        assert_eq!(estimate(""), 0);
        assert_eq!(estimate("  \n\t "), 0);
    }

    #[test]
    fn short_word_is_one_token() {
        assert_eq!(estimate("hello"), 1);
    }

    #[test]
    fn long_word_costs_more() {
        assert_eq!(estimate("internationalization"), 5);
    }

    #[test]
    fn symbols_cost_one_each() {
        assert_eq!(estimate("a(b);"), 5);
    }

    #[test]
    fn code_costs_more_than_plain_length_over_four() {
        let code = "if (x == 1) { return foo($bar); }";
        assert!(estimate(code) > code.len() / 4);
    }
}
