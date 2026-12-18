//! Minimal XML tag scanner for PHPUnit list-tests XML and JUnit logs (no XML dependency).

#[derive(Clone, Debug)]
pub(crate) struct XmlTag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub closing: bool,
    pub self_closing: bool,
    pub start: usize,
    pub end: usize,
}

impl XmlTag {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// Find the next tag at or after `from`, skipping comments, declarations and doctypes.
pub(crate) fn next_tag(xml: &str, from: usize) -> Option<XmlTag> {
    let bytes = xml.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if xml[i..].starts_with("<!--") {
            if let Some(end) = xml[i + 4..].find("-->") {
                i = i + 4 + end + 3;
                continue;
            }
            return None;
        }
        if xml[i..].starts_with("<?") {
            if let Some(end) = xml[i + 2..].find("?>") {
                i = i + 2 + end + 2;
                continue;
            }
            return None;
        }
        if xml[i..].starts_with("<!") {
            if let Some(end) = xml[i..].find('>') {
                i += end + 1;
                continue;
            }
            return None;
        }
        if let Some(tag) = parse_tag(xml, i) {
            return Some(tag);
        }
        i += 1;
    }
    None
}

fn parse_tag(xml: &str, start: usize) -> Option<XmlTag> {
    let bytes = xml.as_bytes();
    let mut i = start + 1;
    if i >= bytes.len() {
        return None;
    }
    let closing = bytes[i] == b'/';
    if closing {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let name_start = i;
    while i < bytes.len() && is_name_byte(bytes[i]) {
        i += 1;
    }
    if i == name_start {
        return None;
    }
    let name = xml[name_start..i].to_string();
    let mut attrs = Vec::new();
    let mut self_closing = false;
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        if bytes[i] == b'>' {
            i += 1;
            break;
        }
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'>' {
            self_closing = true;
            i += 2;
            break;
        }
        let key_start = i;
        while i < bytes.len() && is_attr_name_byte(bytes[i]) {
            i += 1;
        }
        if i == key_start {
            i += 1;
            continue;
        }
        let key = xml[key_start..i].to_string();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = decode_entities(&xml[value_start..i]);
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let value_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
                    i += 1;
                }
                value = decode_entities(&xml[value_start..i]);
            }
        }
        if !closing {
            attrs.push((key, value));
        }
    }
    Some(XmlTag {
        name,
        attrs,
        closing,
        self_closing,
        start,
        end: i,
    })
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':' | b'.')
}

fn is_attr_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':' | b'.')
}

pub(crate) fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let decoded = tail.find(';').and_then(|semi| {
            let entity = &tail[1..semi];
            let ch = match entity {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            ch.map(|ch| (ch, semi))
        });
        if let Some((ch, semi)) = decoded {
            out.push(ch);
            rest = &tail[semi + 1..];
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tags_and_entities() {
        let xml = r#"<?xml version="1.0"?><tests><testsuite name="A&amp;B"><testcase name="x &quot;y&quot;" file="F:\a.php" line="7"/></testsuite></tests>"#;
        let tag = next_tag(xml, 0).unwrap();
        assert_eq!(tag.name, "tests");
        let tag = next_tag(xml, tag.end).unwrap();
        assert_eq!(tag.name, "testsuite");
        assert_eq!(tag.attr("name"), Some("A&B"));
        let tag = next_tag(xml, tag.end).unwrap();
        assert_eq!(tag.name, "testcase");
        assert_eq!(tag.attr("name"), Some("x \"y\""));
        assert_eq!(tag.attr("file"), Some("F:\\a.php"));
        assert_eq!(tag.attr("line"), Some("7"));
        assert!(tag.self_closing);
    }
}
