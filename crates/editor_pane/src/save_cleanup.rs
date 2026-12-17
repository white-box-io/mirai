//! What a save does to the text first: trim spaces at the end of lines, end the file with one newline.

/// The text a save writes, or None when it needs no change. Line endings (LF or CRLF) stay as they are.
pub(crate) fn cleaned_for_save(text: &str, trim_trailing_whitespace: bool, insert_final_newline: bool) -> Option<String> {
    if !trim_trailing_whitespace && !insert_final_newline {
        return None;
    }
    let line_ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut cleaned = if trim_trailing_whitespace { trim_line_ends(text) } else { text.to_string() };
    if insert_final_newline && !cleaned.is_empty() && !cleaned.ends_with('\n') {
        cleaned.push_str(line_ending);
    }
    (cleaned != text).then_some(cleaned)
}

fn trim_line_ends(text: &str) -> String {
    let mut trimmed = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (content, ending) = split_line_ending(line);
        trimmed.push_str(content.trim_end_matches([' ', '\t']));
        trimmed.push_str(ending);
    }
    trimmed
}

fn split_line_ending(line: &str) -> (&str, &str) {
    if let Some(content) = line.strip_suffix("\r\n") {
        (content, "\r\n")
    } else if let Some(content) = line.strip_suffix('\n') {
        (content, "\n")
    } else {
        (line, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_do_when_both_are_off() {
        assert_eq!(cleaned_for_save("a  \nb", false, false), None);
    }

    #[test]
    fn trailing_spaces_and_tabs_are_removed_per_line() {
        assert_eq!(cleaned_for_save("a  \n\tb\t \n", true, false), Some("a\n\tb\n".to_string()));
    }

    #[test]
    fn crlf_files_keep_crlf() {
        assert_eq!(cleaned_for_save("a \r\nb", true, true), Some("a\r\nb\r\n".to_string()));
    }

    #[test]
    fn a_final_newline_is_added_once() {
        assert_eq!(cleaned_for_save("a\nb", false, true), Some("a\nb\n".to_string()));
        assert_eq!(cleaned_for_save("a\nb\n", false, true), None);
        assert_eq!(cleaned_for_save("", false, true), None);
    }

    #[test]
    fn clean_text_is_left_alone() {
        assert_eq!(cleaned_for_save("a\nb\n", true, true), None);
    }
}
