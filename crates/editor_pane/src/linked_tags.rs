//! Linked tag editing for HTML-like files: renaming `<div>` renames its `</div>`, like VS Code.
//! Plain text scanning, no language server: comments, `<!...>`, `<?php ... ?>`, quoted
//! attributes, self-closing tags, void elements and script/style bodies are skipped.

use std::ops::Range;

const VOID: [&str; 14] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

fn is_name_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.')
}

/// The tag name the cursor touches: its byte range and whether it is a closing tag.
/// An empty range is returned right after `<` or `</` (a name the user just deleted).
pub fn tag_name_at(text: &str, cursor: usize) -> Option<(Range<usize>, bool)> {
    let bytes = text.as_bytes();
    if cursor > bytes.len() {
        return None;
    }
    let mut start = cursor;
    while start > 0 && is_name_char(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = cursor;
    while end < bytes.len() && is_name_char(bytes[end]) {
        end += 1;
    }
    if start == 0 {
        return None;
    }
    let closing = match bytes[start - 1] {
        b'<' => false,
        b'/' if start >= 2 && bytes[start - 2] == b'<' => true,
        _ => return None,
    };
    if start < end && !bytes[start].is_ascii_alphabetic() {
        return None;
    }
    Some((start..end, closing))
}

struct Tag {
    name: Range<usize>,
    closing: bool,
}

/// Every open or close tag in the text that can have a partner, in order.
fn tags(text: &str) -> Vec<Tag> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(offset) = text[at..].find('<') {
        let open = at + offset;
        let rest = &text[open..];
        if rest.starts_with("<!--") {
            at = rest.find("-->").map_or(bytes.len(), |end| open + end + 3);
            continue;
        }
        if rest.starts_with("<?") {
            at = rest.find("?>").map_or(bytes.len(), |end| open + end + 2);
            continue;
        }
        if rest.starts_with("<!") {
            at = rest.find('>').map_or(bytes.len(), |end| open + end + 1);
            continue;
        }
        let closing = rest.starts_with("</");
        let name_start = open + if closing { 2 } else { 1 };
        if name_start >= bytes.len() || !bytes[name_start].is_ascii_alphabetic() {
            at = open + 1;
            continue;
        }
        let mut name_end = name_start;
        while name_end < bytes.len() && is_name_char(bytes[name_end]) {
            name_end += 1;
        }
        // Find the tag's `>`, skipping quoted attribute values.
        let mut end = name_end;
        let mut quote = None;
        while end < bytes.len() {
            let byte = bytes[end];
            match quote {
                Some(q) if byte == q => quote = None,
                Some(_) => {}
                None if byte == b'"' || byte == b'\'' => quote = Some(byte),
                None if byte == b'>' || byte == b'<' => break,
                None => {}
            }
            end += 1;
        }
        let self_closing = end > 0 && end < bytes.len() && bytes[end] == b'>' && bytes[end - 1] == b'/';
        let name = &text[name_start..name_end];
        let lower = name.to_ascii_lowercase();
        let tag_end = if end < bytes.len() && bytes[end] == b'>' { end + 1 } else { end };
        if !self_closing && !(VOID.contains(&lower.as_str()) && !closing) {
            found.push(Tag { name: name_start..name_end, closing });
        }
        at = tag_end.max(open + 1);
        // Script and style bodies are not markup: jump to their closing tag.
        if !closing && !self_closing && (lower == "script" || lower == "style") {
            let needle = format!("</{lower}");
            let body = &text[at..];
            match body.to_ascii_lowercase().find(&needle) {
                Some(position) => at += position,
                None => at = bytes.len(),
            }
        }
    }
    found
}

/// The name range of the tag that pairs with the one whose name sits at `name`.
pub fn partner_tag(text: &str, name: Range<usize>) -> Option<Range<usize>> {
    if name.is_empty() {
        return None;
    }
    let tags = tags(text);
    let index = tags.iter().position(|tag| tag.name == name)?;
    let wanted = &text[name.clone()];
    let same = |tag: &Tag| text[tag.name.clone()].eq_ignore_ascii_case(wanted);
    let mut depth = 0usize;
    if tags[index].closing {
        for tag in tags[..index].iter().rev().filter(|tag| same(tag)) {
            if tag.closing {
                depth += 1;
            } else if depth == 0 {
                return Some(tag.name.clone());
            } else {
                depth -= 1;
            }
        }
    } else {
        for tag in tags[index + 1..].iter().filter(|tag| same(tag)) {
            if !tag.closing {
                depth += 1;
            } else if depth == 0 {
                return Some(tag.name.clone());
            } else {
                depth -= 1;
            }
        }
    }
    None
}

/// A tag pair the cursor is renaming: the name being typed and its partner.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkedSession {
    pub edited: Range<usize>,
    pub partner: Range<usize>,
    pub name: String,
    /// Text length when the session was last in sync; a different length means an edit to handle.
    pub length: usize,
}

/// Start a session when the cursor sits in a tag name that has a partner.
pub fn start_session(text: &str, cursor: usize) -> Option<LinkedSession> {
    let (edited, _) = tag_name_at(text, cursor)?;
    let partner = partner_tag(text, edited.clone())?;
    Some(LinkedSession { name: text[edited.clone()].to_string(), edited, partner, length: text.len() })
}

/// After an edit, work out the change to mirror: the partner range to replace and the new name.
/// None ends the session (the edit left the name, or the partner no longer holds the old name).
pub fn mirror_edit(session: &LinkedSession, text: &str, cursor: usize) -> Option<(Range<usize>, String)> {
    let (edited, _) = tag_name_at(text, cursor)?;
    if edited.start != session.edited.start {
        return None;
    }
    let delta = text.len() as isize - session.length as isize;
    let expected = edited.len() as isize - session.edited.len() as isize;
    if delta != expected {
        return None;
    }
    let partner = if session.partner.start > session.edited.start {
        (session.partner.start as isize + delta) as usize..(session.partner.end as isize + delta) as usize
    } else {
        session.partner.clone()
    };
    if text.get(partner.clone())? != session.name {
        return None;
    }
    let name = text[edited].to_string();
    if !name.chars().all(|c| c.is_ascii() && is_name_char(c as u8)) {
        return None;
    }
    Some((partner, name))
}

/// The session after the mirror edit was applied.
/// `partner_before_replace` is the range that was replaced; the new name now starts at the same place.
pub fn after_mirror(text_after: &str, cursor_after: usize, partner_before_replace: Range<usize>, new_name: &str) -> Option<LinkedSession> {
    let (edited, _) = tag_name_at(text_after, cursor_after)?;
    let partner = partner_before_replace.start..partner_before_replace.start + new_name.len();
    Some(LinkedSession { edited, partner, name: new_name.to_string(), length: text_after.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_finds_name_and_partner() {
        let text = "<div class=\"a>b\"><p>hi</p><br><img src=x /></div>";
        let (name, closing) = tag_name_at(text, 2).unwrap();
        assert_eq!((name.clone(), closing), (1..4, false));
        let partner = partner_tag(text, name).unwrap();
        assert_eq!(&text[partner.clone()], "div");
        assert_eq!(partner.start, text.rfind("div").unwrap());
        let (closing_name, closing) = tag_name_at(text, partner.start + 1).unwrap();
        assert!(closing);
        assert_eq!(partner_tag(text, closing_name).unwrap(), 1..4);
    }

    #[test]
    fn linked_skips_nesting_comments_php_and_script() {
        let text = "<div><!-- <div> --><?php echo '<div>'; ?><script>if (a<div) {}</script><div></div></div>";
        let partner = partner_tag(text, 1..4).unwrap();
        assert_eq!(partner.end, text.len() - 1);
    }

    #[test]
    fn linked_mirrors_typing_and_deleting() {
        let text = "<div>x</div>";
        let session = start_session(text, 4).unwrap();
        let typed = "<divs>x</div>";
        let (partner, name) = mirror_edit(&session, typed, 5).unwrap();
        assert_eq!((partner.clone(), name.as_str()), (9..12, "divs"));
        let mut after = typed.to_string();
        after.replace_range(partner.clone(), &name);
        assert_eq!(after, "<divs>x</divs>");
        let session = after_mirror(&after, 5, partner, &name).unwrap();
        assert_eq!(session.partner, 9..13);
        let deleted = "<>x</divs>";
        let session_empty = LinkedSession { length: after.len(), ..session };
        let (partner, name) = mirror_edit(&session_empty, deleted, 1).unwrap();
        assert_eq!((partner, name.as_str()), (5..9, ""));
    }

    #[test]
    fn linked_ignores_edits_outside_the_name() {
        let text = "<div>x</div>";
        let session = start_session(text, 2).unwrap();
        assert!(mirror_edit(&session, "<div>xy</div>", 7).is_none());
        assert!(start_session("a < b", 3).is_none());
        assert!(start_session("<br>", 2).is_none());
    }
}
