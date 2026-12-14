use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::provider::ChatMessage;

#[derive(Debug, Serialize, Deserialize)]
enum Record {
    Meta { cwd: String },
    Message(ChatMessage),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedSession {
    pub cwd: String,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredSessionInfo {
    pub session_id: String,
    pub title: String,
    pub cwd: String,
    pub updated_at: String,
}

pub fn default_dir() -> PathBuf {
    paths::mirai_dir().join("agent_sessions")
}

pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    pub fn new(dir: &Path, session_id: &str) -> Self {
        Self { path: dir.join(format!("{session_id}.jsonl")) }
    }

    pub fn create(&self, cwd: &str) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.path, "")?;
        self.append_records(&[Record::Meta { cwd: cwd.to_string() }])
    }

    pub fn append(&self, messages: &[ChatMessage]) -> std::io::Result<()> {
        let records: Vec<Record> = messages.iter().cloned().map(Record::Message).collect();
        self.append_records(&records)
    }

    pub fn load(&self) -> std::io::Result<LoadedSession> {
        let text = fs::read_to_string(&self.path)?;
        Ok(parse_session(&text))
    }

    fn append_records(&self, records: &[Record]) -> std::io::Result<()> {
        let mut lines = String::new();
        for record in records {
            lines.push_str(&serde_json::to_string(record)?);
            lines.push('\n');
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&self.path)?;
        file.write_all(lines.as_bytes())
    }
}

fn parse_session(text: &str) -> LoadedSession {
    let mut session = LoadedSession { cwd: String::new(), messages: Vec::new() };
    for record in text.lines().filter_map(|line| serde_json::from_str::<Record>(line).ok()) {
        match record {
            Record::Meta { cwd } => session.cwd = cwd,
            Record::Message(message) => session.messages.push(message),
        }
    }
    session
}

pub fn list_sessions(dir: &Path, cwd: &str) -> Vec<StoredSessionInfo> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<(u64, StoredSessionInfo)> = entries.filter_map(Result::ok).filter_map(|entry| describe(&entry.path(), cwd)).collect();
    found.sort_by(|left, right| right.0.cmp(&left.0));
    found.into_iter().map(|(_, info)| info).collect()
}

fn describe(path: &Path, cwd: &str) -> Option<(u64, StoredSessionInfo)> {
    if path.extension()?.to_str()? != "jsonl" {
        return None;
    }
    let loaded = parse_session(&fs::read_to_string(path).ok()?);
    if !cwd.is_empty() && loaded.cwd != cwd {
        return None;
    }
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let seconds = modified.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let info = StoredSessionInfo {
        session_id: path.file_stem()?.to_str()?.to_string(),
        title: first_user_text(&loaded.messages),
        cwd: loaded.cwd,
        updated_at: seconds.to_string(),
    };
    Some((seconds, info))
}

fn first_user_text(messages: &[ChatMessage]) -> String {
    let text = messages.iter().find_map(|message| match message {
        ChatMessage::User { content } => Some(content.as_str()),
        _ => None,
    });
    text.unwrap_or_default().chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ToolCall;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mirai-agent-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_messages() -> Vec<ChatMessage> {
        vec![
            ChatMessage::System { content: "system".into() },
            ChatMessage::User { content: "hello".into() },
            ChatMessage::Assistant {
                content: None,
                tool_calls: vec![ToolCall { id: "c1".into(), name: "read".into(), arguments: "{}".into() }],
            },
            ChatMessage::Tool { tool_call_id: "c1".into(), content: "ok".into() },
        ]
    }

    #[::core::prelude::v1::test]
    fn written_session_loads_back_equal() {
        let dir = temp_dir("reload");
        let store = SessionStore::new(&dir, "s1");
        store.create("C:/work").unwrap();
        store.append(&sample_messages()[..2]).unwrap();
        store.append(&sample_messages()[2..]).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded, LoadedSession { cwd: "C:/work".into(), messages: sample_messages() });
        let _ = fs::remove_dir_all(dir);
    }

    #[::core::prelude::v1::test]
    fn torn_last_line_is_skipped() {
        let dir = temp_dir("torn");
        let store = SessionStore::new(&dir, "s2");
        store.create("C:/work").unwrap();
        store.append(&sample_messages()[..2]).unwrap();
        let mut file = OpenOptions::new().append(true).open(dir.join("s2.jsonl")).unwrap();
        file.write_all(b"{\"Message\":{\"User\":{\"conte").unwrap();
        assert_eq!(store.load().unwrap().messages.len(), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[::core::prelude::v1::test]
    fn list_filters_by_cwd_and_gives_title() {
        let dir = temp_dir("list");
        let first = SessionStore::new(&dir, "a");
        first.create("C:/one").unwrap();
        first.append(&sample_messages()).unwrap();
        SessionStore::new(&dir, "b").create("C:/two").unwrap();
        let listed = list_sessions(&dir, "C:/one");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].session_id, "a");
        assert_eq!(listed[0].title, "hello");
        let _ = fs::remove_dir_all(dir);
    }
}
