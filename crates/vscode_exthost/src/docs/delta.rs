//! `ExtHostDocumentsAndEditors.$acceptDocumentsAndEditorsDelta` for documents opening and closing. The full text
//! goes over once, as `lines`; edits follow as `$acceptModelChanged`.

use super::json::{write_bool, write_number, write_string};
use super::uri::DocUri;

/// Documents bigger than this are not synchronized (the host would copy them, and no formatter handles them well).
pub const MAX_SYNC_BYTES: usize = 20 * 1024 * 1024;

pub struct OpenDocument<'a> {
    pub uri: &'a DocUri,
    pub version_id: u64,
    pub text: &'a str,
    pub language_id: &'a str,
    pub is_dirty: bool,
}

/// `\r\n` when the text has one, else `\n`.
pub fn detect_eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// The argument array of one document opening.
pub fn encode_added(out: &mut Vec<u8>, document: &OpenDocument) {
    let eol = detect_eol(document.text);
    out.extend_from_slice(b"[{\"addedDocuments\":[{\"uri\":");
    document.uri.write_json(out);
    out.extend_from_slice(b",\"versionId\":");
    write_number(out, document.version_id);
    out.extend_from_slice(b",\"lines\":[");
    for (index, line) in document.text.split(eol).enumerate() {
        if index > 0 {
            out.push(b',');
        }
        write_string(out, line);
    }
    out.extend_from_slice(b"],\"EOL\":");
    write_string(out, eol);
    out.extend_from_slice(b",\"languageId\":");
    write_string(out, document.language_id);
    out.extend_from_slice(b",\"isDirty\":");
    write_bool(out, document.is_dirty);
    out.extend_from_slice(b",\"isReadonly\":false,\"encoding\":\"utf8\"}]}]");
}

/// The argument array of one document closing.
pub fn encode_removed(out: &mut Vec<u8>, uri: &DocUri) {
    out.extend_from_slice(b"[{\"removedDocuments\":[");
    uri.write_json(out);
    out.extend_from_slice(b"]}]");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_delta_matches_the_known_json() {
        let uri = DocUri::file("/a.js");
        let document = OpenDocument { uri: &uri, version_id: 1, text: "a\n\"b\"", language_id: "javascript", is_dirty: false };
        let mut out = Vec::new();
        encode_added(&mut out, &document);
        let expected = r#"[{"addedDocuments":[{"uri":{"$mid":1,"scheme":"file","authority":"","path":"/a.js","query":"","fragment":""},"versionId":1,"lines":["a","\"b\""],"EOL":"\n","languageId":"javascript","isDirty":false,"isReadonly":false,"encoding":"utf8"}]}]"#;
        assert_eq!(String::from_utf8(out).unwrap(), expected);
    }

    #[test]
    fn crlf_text_splits_on_crlf() {
        let uri = DocUri::file("/a.js");
        let document = OpenDocument { uri: &uri, version_id: 2, text: "a\r\nb", language_id: "x", is_dirty: true };
        let mut out = Vec::new();
        encode_added(&mut out, &document);
        let json: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(json[0]["addedDocuments"][0]["lines"], serde_json::json!(["a", "b"]));
        assert_eq!(json[0]["addedDocuments"][0]["EOL"], "\r\n");
    }

    #[test]
    fn close_delta_lists_the_uri() {
        let mut out = Vec::new();
        encode_removed(&mut out, &DocUri::file("/a.js"));
        let json: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(json[0]["removedDocuments"][0]["path"], "/a.js");
    }
}
