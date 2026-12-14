//! Merge conflict files: split into plain text and conflict hunks, and put the chosen results back.

use std::path::Path;

use crate::git_cli::run;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub ours: String,
    pub theirs: String,
    /// The block exactly as it stood in the file, markers included.
    pub raw: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    Conflict(Hunk),
}

fn is_marker(line: &str, marker: char) -> bool {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let run_length = trimmed.chars().take_while(|letter| *letter == marker).count();
    run_length == 7 && trimmed[run_length..].chars().next().is_none_or(|next| next == ' ')
}

enum Side {
    Ours,
    Base,
    Theirs,
}

pub fn parse(text: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut plain = String::new();
    let mut open: Option<(Hunk, Side)> = None;
    for line in text.split_inclusive('\n') {
        match open.take() {
            None if is_marker(line, '<') => open = Some((Hunk { ours: String::new(), theirs: String::new(), raw: line.to_string() }, Side::Ours)),
            None => plain.push_str(line),
            Some((mut hunk, side)) => {
                hunk.raw.push_str(line);
                let next_side = match side {
                    Side::Ours if is_marker(line, '|') => Some(Side::Base),
                    Side::Ours | Side::Base if is_marker(line, '=') => Some(Side::Theirs),
                    Side::Theirs if is_marker(line, '>') => None,
                    _ => {
                        match side {
                            Side::Ours => hunk.ours.push_str(line),
                            Side::Theirs => hunk.theirs.push_str(line),
                            Side::Base => {}
                        }
                        open = Some((hunk, side));
                        continue;
                    }
                };
                match next_side {
                    Some(next) => open = Some((hunk, next)),
                    None => {
                        if !plain.is_empty() {
                            segments.push(Segment::Text(std::mem::take(&mut plain)));
                        }
                        segments.push(Segment::Conflict(hunk));
                    }
                }
            }
        }
    }
    if let Some((hunk, _)) = open {
        plain.push_str(&hunk.raw);
    }
    if !plain.is_empty() {
        segments.push(Segment::Text(plain));
    }
    segments
}

pub fn hunk_count(segments: &[Segment]) -> usize {
    segments.iter().filter(|segment| matches!(segment, Segment::Conflict(_))).count()
}

/// The file text again. `resolutions[n]` replaces the n-th hunk; None keeps its markers.
pub fn assemble(segments: &[Segment], resolutions: &[Option<String>]) -> String {
    let mut text = String::new();
    let mut hunk_index = 0;
    for segment in segments {
        match segment {
            Segment::Text(plain) => text.push_str(plain),
            Segment::Conflict(hunk) => {
                match resolutions.get(hunk_index).and_then(Option::as_ref) {
                    Some(resolved) => text.push_str(resolved),
                    None => text.push_str(&hunk.raw),
                }
                hunk_index += 1;
            }
        }
    }
    text
}

pub fn has_markers(text: &str) -> bool {
    parse(text).iter().any(|segment| matches!(segment, Segment::Conflict(_)))
}

/// Keeps a line break between joined sides when the first one lacks it.
pub fn both_sides(ours: &str, theirs: &str) -> String {
    if ours.is_empty() || ours.ends_with('\n') {
        format!("{ours}{theirs}")
    } else {
        format!("{ours}\n{theirs}")
    }
}

pub fn read_file(top: &Path, path: &str) -> Result<String, String> {
    let bytes = std::fs::read(top.join(path)).map_err(|error| format!("could not read {path}: {error}"))?;
    String::from_utf8(bytes).map_err(|_| format!("{path} is not UTF-8 text"))
}

/// Writes the file; when no markers remain, stages it. Ok(true) = staged.
pub fn save_file(top: &Path, path: &str, text: &str) -> Result<bool, String> {
    crate::atomic_write::write_atomic(&top.join(path), text.as_bytes()).map_err(|error| format!("could not write {path}: {error}"))?;
    if has_markers(text) {
        return Ok(false);
    }
    run(top, ["add", "--", path])?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "top\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature\nbottom\n";

    #[::core::prelude::v1::test]
    fn parse_splits_text_and_hunk() {
        let segments = parse(SAMPLE);
        assert_eq!(segments.len(), 3);
        let Segment::Conflict(hunk) = &segments[1] else { panic!("no hunk") };
        assert_eq!((hunk.ours.as_str(), hunk.theirs.as_str()), ("ours\n", "theirs\n"));
    }

    #[::core::prelude::v1::test]
    fn unresolved_round_trips() {
        assert_eq!(assemble(&parse(SAMPLE), &[None]), SAMPLE);
    }

    #[::core::prelude::v1::test]
    fn resolved_has_no_markers() {
        let text = assemble(&parse(SAMPLE), &[Some("ours\ntheirs\n".into())]);
        assert_eq!(text, "top\nours\ntheirs\nbottom\n");
        assert!(!has_markers(&text));
    }

    #[::core::prelude::v1::test]
    fn base_section_is_skipped() {
        let diff3 = "<<<<<<< a\nx\n||||||| base\nold\n=======\ny\n>>>>>>> b\n";
        let Segment::Conflict(hunk) = &parse(diff3)[0] else { panic!("no hunk") };
        assert_eq!((hunk.ours.as_str(), hunk.theirs.as_str()), ("x\n", "y\n"));
    }
}
