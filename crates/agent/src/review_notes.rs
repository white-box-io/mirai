use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewNote {
    pub id: String,
    pub path: String,
    pub side: NoteSide,
    pub start_line: usize,
    pub end_line: usize,
    pub excerpt: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteSide { Old, New }

pub fn notes_prompt(notes: &[ReviewNote]) -> String {
    let mut ordered: Vec<_> = notes.iter().collect();
    ordered.sort_by(|a, b| a.path.cmp(&b.path).then(a.start_line.cmp(&b.start_line)));
    let mut output = String::from("Review notes on your changes. Fix each one:");
    let mut previous = "";
    for note in ordered {
        if note.path != previous { output.push_str(&format!("\n\n{}", note.path)); previous = &note.path; }
        let language = Path::new(&note.path).extension().and_then(|ext| ext.to_str()).unwrap_or("");
        output.push_str(&format!("\n\n{}:{}-{}\n```{}\n{}\n```\n{}", note.path, note.start_line, note.end_line, language, note.excerpt, note.text));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt_groups_and_sorts_notes() {
        let note = |path: &str, text: &str| ReviewNote { id: text.into(), path: path.into(), side: NoteSide::New, start_line: 2, end_line: 3, excerpt: "x".into(), text: text.into() };
        let prompt = notes_prompt(&[note("z.rs", "last"), note("a.rs", "first")]);
        assert!(prompt.starts_with("Review notes on your changes. Fix each one:"));
        assert!(prompt.find("a.rs:2-3").unwrap() < prompt.find("z.rs:2-3").unwrap());
        assert!(prompt.contains("```rs\nx\n```\nfirst"));
    }
}
