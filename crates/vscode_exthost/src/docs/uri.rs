//! A document's `UriComponents`, written as the host reads them.

use std::io::Write;

use super::json::write_string;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct DocUri {
    pub scheme: String,
    pub authority: String,
    /// The path as a URI has it: `/c:/proj/a.js`.
    pub path: String,
}

impl DocUri {
    pub fn file(path: &str) -> Self {
        DocUri { scheme: "file".into(), authority: String::new(), path: path.into() }
    }

    /// Names the document in every map and call.
    pub fn key(&self) -> String {
        format!("{}://{}{}", self.scheme, self.authority, self.path)
    }

    pub fn write_json(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"{\"$mid\":1,\"scheme\":");
        write_string(out, &self.scheme);
        out.extend_from_slice(b",\"authority\":");
        write_string(out, &self.authority);
        out.extend_from_slice(b",\"path\":");
        write_string(out, &self.path);
        let _ = out.write_all(b",\"query\":\"\",\"fragment\":\"\"}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_uri_components() {
        let mut out = Vec::new();
        DocUri::file("/a b.js").write_json(&mut out);
        assert_eq!(String::from_utf8(out).unwrap(), r#"{"$mid":1,"scheme":"file","authority":"","path":"/a b.js","query":"","fragment":""}"#);
        assert_eq!(DocUri::file("/a.js").key(), "file:///a.js");
    }
}
