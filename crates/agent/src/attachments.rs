//! Files attached to a message with `@path` (or `@"path with spaces"`).
//! Images go to the agent as images; text files are embedded as resources.

use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX_TEXT_BYTES: u64 = 200_000;
const MAX_IMAGE_BYTES: u64 = 8_000_000;

#[derive(Debug, Clone)]
pub enum AttachmentKind {
    Image { mime_type: &'static str },
    Text,
}

#[derive(Debug, Clone)]
pub struct Attachment {
    pub path: PathBuf,
    pub kind: AttachmentKind,
}

/// Every `@path` in the message that points at a readable image or text file.
pub fn find_in(message: &str, cwd: &str) -> Vec<Attachment> {
    mentioned_paths(message)
        .into_iter()
        .filter_map(|mentioned| {
            let path = resolve(&mentioned, cwd)?;
            let size = std::fs::metadata(&path).ok().filter(|metadata| metadata.is_file())?.len();
            match image_mime_type(&path) {
                Some(mime_type) if size <= MAX_IMAGE_BYTES => Some(Attachment { path, kind: AttachmentKind::Image { mime_type } }),
                Some(_) => None,
                None if size <= MAX_TEXT_BYTES && looks_like_text(&path) => Some(Attachment { path, kind: AttachmentKind::Text }),
                None => None,
            }
        })
        .collect()
}

pub fn mentioned_paths(message: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut rest = message;
    while let Some(at) = rest.find('@') {
        let preceded_by_word = rest[..at].chars().last().is_some_and(|character| character.is_alphanumeric());
        let after = &rest[at + 1..];
        if preceded_by_word {
            rest = after; // an email address, not a mention
            continue;
        }
        let (path, consumed) = match after.strip_prefix('"') {
            Some(quoted) => match quoted.find('"') {
                Some(end) => (quoted[..end].to_string(), end + 2),
                None => break,
            },
            None => {
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                (after[..end].trim_end_matches([',', '.', ')', ';']).to_string(), end)
            }
        };
        if !path.is_empty() {
            paths.push(path);
        }
        rest = &after[consumed.min(after.len())..];
    }
    paths
}

pub fn resolve(mentioned: &str, cwd: &str) -> Option<PathBuf> {
    let path = Path::new(mentioned);
    let full = if path.is_absolute() { path.to_path_buf() } else { Path::new(cwd).join(path) };
    full.exists().then_some(full)
}

fn image_mime_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn looks_like_text(path: &Path) -> bool {
    std::fs::read(path).map(|bytes| !bytes.iter().take(4096).any(|byte| *byte == 0)).unwrap_or(false)
}

fn file_uri(path: &Path) -> String {
    format!("file:///{}", path.to_string_lossy().replace('\\', "/"))
}

/// ACP prompt blocks for the attachments (after the text block).
pub fn acp_blocks(attachments: &[Attachment]) -> Vec<Value> {
    attachments
        .iter()
        .filter_map(|attachment| match attachment.kind {
            AttachmentKind::Image { mime_type } => {
                let bytes = std::fs::read(&attachment.path).ok()?;
                let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                Some(json!({ "type": "image", "mimeType": mime_type, "data": data, "uri": file_uri(&attachment.path) }))
            }
            AttachmentKind::Text => {
                let text = std::fs::read_to_string(&attachment.path).ok()?;
                Some(json!({ "type": "resource", "resource": { "uri": file_uri(&attachment.path), "mimeType": "text/plain", "text": text } }))
            }
        })
        .collect()
}

/// Codex input items: images as local paths; text files are named so Codex reads them itself.
pub fn codex_inputs(attachments: &[Attachment]) -> Vec<Value> {
    attachments
        .iter()
        .map(|attachment| match attachment.kind {
            AttachmentKind::Image { .. } => json!({ "type": "localImage", "path": attachment.path }),
            AttachmentKind::Text => json!({
                "type": "mention",
                "name": attachment.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
                "path": attachment.path,
            }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_plain_and_quoted_mentions_but_not_emails() {
        let paths = mentioned_paths("look at @src/main.rs and @\"my docs/a b.md\", mail me@x.com");
        assert_eq!(paths, vec!["src/main.rs".to_string(), "my docs/a b.md".to_string()]);
    }
}
