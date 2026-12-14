//! JSON-RPC messages on a byte stream: `Content-Length: n`, a blank line, then n bytes of JSON.

use serde_json::Value;
use std::io::{self, BufRead};

pub fn encode_message(body: &Value) -> Vec<u8> {
    let text = body.to_string();
    let mut bytes = format!("Content-Length: {}\r\n\r\n", text.len()).into_bytes();
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

/// Reads one message. `Ok(None)` when the stream ended.
pub fn read_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let Some(length) = read_content_length(reader)? else { return Ok(None) };
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body).map(Some).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn read_content_length<R: BufRead>(reader: &mut R) -> io::Result<Option<usize>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
    length.map(Some).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "message without Content-Length"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    #[test]
    fn encodes_the_byte_length_not_the_char_count() {
        let bytes = encode_message(&json!({ "text": "é" }));
        let text = String::from_utf8(bytes).unwrap();
        let (header, body) = text.split_once("\r\n\r\n").unwrap();
        assert_eq!(header, format!("Content-Length: {}", body.len()));
    }

    #[test]
    fn decodes_two_messages_in_a_row() {
        let mut stream = encode_message(&json!({ "id": 1 }));
        stream.extend(encode_message(&json!({ "id": 2 })));
        let mut reader = Cursor::new(stream);
        assert_eq!(read_message(&mut reader).unwrap(), Some(json!({ "id": 1 })));
        assert_eq!(read_message(&mut reader).unwrap(), Some(json!({ "id": 2 })));
        assert_eq!(read_message(&mut reader).unwrap(), None);
    }

    #[test]
    fn ignores_other_headers() {
        let body = r#"{"ok":true}"#;
        let text = format!("Content-Type: application/vscode-jsonrpc\r\ncontent-length: {}\r\n\r\n{body}", body.len());
        assert_eq!(read_message(&mut Cursor::new(text)).unwrap(), Some(json!({ "ok": true })));
    }

    #[test]
    fn a_message_without_length_is_an_error() {
        assert!(read_message(&mut Cursor::new("X: 1\r\n\r\n{}")).is_err());
    }
}
