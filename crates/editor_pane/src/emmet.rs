//! A small Emmet for HTML-like files (html, php, vue, jsx, tsx): Tab expands an abbreviation before the
//! cursor (`!`, `div.card#main`, `ul>li*3`, `a{Home}+a{About}`), and typing `>` after an opening tag adds
//! its closing tag. Anything that is not an abbreviation leaves Tab to indent as usual.

use std::path::Path;

/// Where the cursor goes inside an expansion.
pub const CURSOR: &str = "$0";

const BOILERPLATE: &str = "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n\t<meta charset=\"UTF-8\">\n\t<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n\t<title>Document</title>\n</head>\n<body>\n\t$0\n</body>\n</html>";

use super::emmet_abbreviation::VOID_TAGS;

const KNOWN_TAGS: &[&str] = &[
    "a", "abbr", "article", "aside", "audio", "b", "blockquote", "body", "br", "button", "canvas", "caption", "code", "col", "dd", "details", "div", "dl", "dt", "em", "fieldset",
    "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hr", "html", "i", "iframe", "img", "input", "label", "legend", "li", "link",
    "main", "meta", "nav", "ol", "option", "p", "pre", "section", "select", "small", "source", "span", "strong", "style", "sub", "summary", "sup", "table", "tbody", "td", "template",
    "textarea", "tfoot", "th", "thead", "title", "tr", "u", "ul", "video", "script",
];

pub fn is_markup_file(path: &Path) -> bool {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(extension.as_str(), "html" | "htm" | "php" | "vue" | "jsx" | "tsx" | "svelte")
}

/// The abbreviation right before the cursor: from the last space, tab or `>` that is not part of it.
fn abbreviation_start(line: &str) -> usize {
    let mut depth_braces = 0;
    let mut start = line.len();
    for (index, character) in line.char_indices().rev() {
        match character {
            '}' => depth_braces += 1,
            '{' => depth_braces -= 1,
            ' ' | '\t' | '(' | '"' | '\'' if depth_braces == 0 => break,
            '<' if depth_braces == 0 => break,
            _ => {}
        }
        start = index;
    }
    start
}

/// `Some((bytes to replace before the cursor, expansion with $0))` when the text before the cursor ends
/// in an abbreviation. `indent` is the current line's leading whitespace, added to every new line.
pub fn expand(line_before_cursor: &str, indent: &str) -> Option<(usize, String)> {
    let start = abbreviation_start(line_before_cursor);
    let abbreviation = &line_before_cursor[start..];
    if abbreviation.is_empty() {
        return None;
    }
    let expansion = if abbreviation == "!" { BOILERPLATE.to_string() } else { expand_abbreviation(abbreviation)? };
    let expansion = expansion.replace('\n', &format!("\n{indent}"));
    Some((abbreviation.len(), expansion))
}

fn expand_abbreviation(abbreviation: &str) -> Option<String> {
    let looks_like_emmet = abbreviation.contains(['.', '#', '>', '+', '*', '{', '[', '^', '(']);
    if !looks_like_emmet && !KNOWN_TAGS.contains(&abbreviation) {
        return None;
    }
    let output = super::emmet_abbreviation::expand_abbreviation(abbreviation, "\t", false)?;
    Some(match output.find(CURSOR) {
        Some(first) => format!("{}{CURSOR}{}", &output[..first], output[first + CURSOR.len()..].replace(CURSOR, "")),
        None => format!("{output}{CURSOR}"),
    })
}

/// After `>` was typed: the closing tag for the opening tag that ends at the cursor, if any.
pub fn closing_tag(text_before_cursor: &str) -> Option<String> {
    let before = text_before_cursor.strip_suffix('>')?;
    if before.ends_with('/') || before.ends_with('-') || before.ends_with('?') {
        return None;
    }
    let open = before.rfind('<')?;
    let inside = &before[open + 1..];
    if inside.contains('>') {
        return None;
    }
    let name: String = inside.chars().take_while(|character| character.is_ascii_alphanumeric() || *character == '-' || *character == ':').collect();
    let starts_with_letter = name.chars().next().is_some_and(|character| character.is_ascii_alphabetic());
    if !starts_with_letter || VOID_TAGS.contains(&name.to_lowercase().as_str()) {
        return None;
    }
    Some(format!("</{name}>"))
}

/// Puts the cursor where `$0` was: (text without the marker, cursor byte offset in it).
pub fn place_cursor(expansion: &str) -> (String, usize) {
    match expansion.find(CURSOR) {
        Some(offset) => (expansion.replacen(CURSOR, "", 1), offset),
        None => (expansion.to_string(), expansion.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expanded(line: &str) -> Option<String> {
        expand(line, "").map(|(_, text)| place_cursor(&text).0)
    }

    #[::core::prelude::v1::test]
    fn bang_gives_the_html_boilerplate() {
        assert!(expanded("!").unwrap().starts_with("<!DOCTYPE html>"));
    }

    #[::core::prelude::v1::test]
    fn classes_ids_children_and_counts() {
        assert_eq!(expanded("div.card#main").unwrap(), "<div id=\"main\" class=\"card\"></div>");
        assert_eq!(expanded(".box").unwrap(), "<div class=\"box\"></div>");
        assert_eq!(expanded("ul>li*2").unwrap(), "<ul>\n\t<li></li>\n\t<li></li>\n</ul>");
        assert_eq!(expanded("p{Hi}+br").unwrap(), "<p>Hi</p>\n<br>");
    }

    #[::core::prelude::v1::test]
    fn plain_words_are_left_to_tab() {
        assert_eq!(expanded("hello"), None);
        assert_eq!(expanded("echo $name"), None);
        assert_eq!(expanded("    "), None);
    }

    #[::core::prelude::v1::test]
    fn expansion_keeps_the_line_indent() {
        let (_, text) = expand("    ul>li", "    ").unwrap();
        assert_eq!(place_cursor(&text).0, "<ul>\n    \t<li></li>\n    </ul>");
    }

    #[::core::prelude::v1::test]
    fn closing_tags_only_for_real_open_tags() {
        assert_eq!(closing_tag("<div class=\"a\">").as_deref(), Some("</div>"));
        assert_eq!(closing_tag("<br>"), None);
        assert_eq!(closing_tag("<img src=\"x\"/>"), None);
        assert_eq!(closing_tag("if ($a >"), None);
        assert_eq!(closing_tag("<?php echo 1 ?>"), None);
        assert_eq!(closing_tag("$a->"), None);
    }
}
