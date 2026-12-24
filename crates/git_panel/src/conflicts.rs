//! Merge conflict files: split into plain text and conflict hunks, and put the chosen results back.

use std::path::Path;

use crate::git_cli::run;

pub use vscode_merge::HunkMerge;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub ours: String,
    pub theirs: String,
    /// The common ancestor's text: from the file's `|||||||` section (diff3 style), or filled in from git's index
    /// by `fill_bases`. None when neither has it.
    pub base: Option<String>,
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
            None if is_marker(line, '<') => open = Some((Hunk { ours: String::new(), theirs: String::new(), base: None, raw: line.to_string() }, Side::Ours)),
            None => plain.push_str(line),
            Some((mut hunk, side)) => {
                hunk.raw.push_str(line);
                let next_side = match side {
                    Side::Ours if is_marker(line, '|') => {
                        hunk.base = Some(String::new());
                        Some(Side::Base)
                    }
                    Side::Ours | Side::Base if is_marker(line, '=') => Some(Side::Theirs),
                    Side::Theirs if is_marker(line, '>') => None,
                    _ => {
                        match side {
                            Side::Ours => hunk.ours.push_str(line),
                            Side::Theirs => hunk.theirs.push_str(line),
                            Side::Base => hunk.base.get_or_insert_with(String::new).push_str(line),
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

/// What the merge model makes of a hunk that has its base text; None without one.
pub fn merge(hunk: &Hunk) -> Option<vscode_merge::HunkMerge> {
    hunk.base.as_deref().map(|base| vscode_merge::merge_hunk(base, &hunk.ours, &hunk.theirs))
}

fn same_text(left: &str, right: &str) -> bool {
    left.replace("\r\n", "\n") == right.replace("\r\n", "\n")
}

/// Gives each hunk that lacks one its base text, read from the copies git keeps of a conflicted file (stage 1 base,
/// 2 ours, 3 theirs). Git re-merges them in memory, in both zdiff3 and diff3 style, and a hunk takes the base of the
/// re-merged hunk with the same ours and theirs. Read only: the file and the index are not touched. Hunks that
/// match nothing, for instance after the file was edited by hand, keep no base.
pub fn fill_bases(top: &Path, path: &str, segments: &mut [Segment]) {
    let mut missing = segments.iter().any(|segment| matches!(segment, Segment::Conflict(hunk) if hunk.base.is_none()));
    if !missing {
        return;
    }
    let Some(stages) = read_stages(top, path) else { return };
    for style in ["--zdiff3", "--diff3"] {
        let Some(merged) = merge_stages(top, &stages, style) else { continue };
        let mut candidates: Vec<Hunk> = parse(&merged)
            .into_iter()
            .filter_map(|segment| match segment {
                Segment::Conflict(hunk) if hunk.base.is_some() => Some(hunk),
                _ => None,
            })
            .collect();
        for segment in segments.iter_mut() {
            let Segment::Conflict(hunk) = segment else { continue };
            if hunk.base.is_some() {
                continue;
            }
            if let Some(found) = candidates.iter().position(|candidate| same_text(&candidate.ours, &hunk.ours) && same_text(&candidate.theirs, &hunk.theirs)) {
                let base = candidates.remove(found).base.unwrap_or_default();
                hunk.base = Some(if hunk.ours.contains("\r\n") || hunk.theirs.contains("\r\n") { base.replace("\r\n", "\n").replace('\n', "\r\n") } else { base });
            }
        }
        missing = segments.iter().any(|segment| matches!(segment, Segment::Conflict(hunk) if hunk.base.is_none()));
        if !missing {
            return;
        }
    }
}

/// Base, ours and theirs as git keeps them for a conflicted path; None when any stage is missing (an add/add
/// conflict has no base) or is not UTF-8 text.
fn read_stages(top: &Path, path: &str) -> Option<[String; 3]> {
    let read = |stage: u8| run(top, ["show".to_string(), format!(":{stage}:{path}")]).ok();
    Some([read(1)?, read(2)?, read(3)?])
}

/// `git merge-file -p` over the three stages, written to a private temp folder; the merged text with markers.
fn merge_stages(_top: &Path, stages: &[String; 3], style: &str) -> Option<String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let folder = std::env::temp_dir().join(format!("mirai-merge-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).ok()?;
    let files = ["base", "ours", "theirs"].map(|name| folder.join(name));
    let written = files.iter().zip([&stages[0], &stages[1], &stages[2]]).all(|(file, text)| std::fs::write(file, text).is_ok());
    let output = written
        .then(|| {
            crate::git_cli::local_command()
                .args(["merge-file", "-p", style, "-L", "ours", "-L", "base", "-L", "theirs"])
                .arg(&files[1])
                .arg(&files[0])
                .arg(&files[2])
                .output()
                .ok()
        })
        .flatten();
    let _ = std::fs::remove_dir_all(&folder);
    let output = output?;
    // merge-file exits with the number of conflicts (capped at 127); higher codes are errors.
    let conflicts_found = output.status.code().is_some_and(|code| (0..=127).contains(&code));
    conflicts_found.then(|| String::from_utf8(output.stdout).ok()).flatten()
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
    fn base_section_is_kept_apart() {
        let diff3 = "<<<<<<< a\nx\n||||||| base\nold\n=======\ny\n>>>>>>> b\n";
        let Segment::Conflict(hunk) = &parse(diff3)[0] else { panic!("no hunk") };
        assert_eq!((hunk.ours.as_str(), hunk.theirs.as_str()), ("x\n", "y\n"));
        assert_eq!(hunk.base.as_deref(), Some("old\n"));
        assert_eq!(assemble(&parse(diff3), &[None]), diff3);
    }

    #[::core::prelude::v1::test]
    fn merge_style_hunks_have_no_base() {
        let Segment::Conflict(hunk) = &parse(SAMPLE)[1] else { panic!("no hunk") };
        assert_eq!(hunk.base, None);
        assert!(merge(hunk).is_none());
    }

    #[::core::prelude::v1::test]
    fn merge_combines_changes_to_different_lines() {
        let diff3 = "<<<<<<< a\nONE\ntwo\n||||||| base\none\ntwo\n=======\none\nTWO\n>>>>>>> b\n";
        let Segment::Conflict(hunk) = &parse(diff3)[0] else { panic!("no hunk") };
        assert_eq!(merge(hunk).and_then(|merged| merged.combined).as_deref(), Some("ONE\nTWO\n"));
    }

    fn git(folder: &Path, args: &[&str]) {
        let output = crate::git_cli::command(folder).args(args).output().expect("git runs");
        assert!(output.status.success() || args[0] == "merge", "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    }

    #[::core::prelude::v1::test]
    fn fill_bases_reads_the_base_from_git() {
        let folder = std::env::temp_dir().join(format!("mirai-conflicts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q", "-b", "main"]);
        git(&folder, &["config", "user.email", "test@example.com"]);
        git(&folder, &["config", "user.name", "Test"]);
        git(&folder, &["config", "merge.conflictStyle", "merge"]);
        git(&folder, &["config", "core.autocrlf", "false"]);
        std::fs::write(folder.join("f.txt"), "top\none\ntwo\nbottom\n").unwrap();
        git(&folder, &["add", "f.txt"]);
        git(&folder, &["commit", "-qm", "base"]);
        git(&folder, &["checkout", "-qb", "side"]);
        std::fs::write(folder.join("f.txt"), "top\none\nTWO\nbottom\n").unwrap();
        git(&folder, &["commit", "-qam", "theirs"]);
        git(&folder, &["checkout", "-q", "main"]);
        std::fs::write(folder.join("f.txt"), "top\nONE\ntwo\nbottom\n").unwrap();
        git(&folder, &["commit", "-qam", "ours"]);
        git(&folder, &["merge", "-q", "side"]);
        let text = read_file(&folder, "f.txt").unwrap();
        let mut segments = parse(&text);
        assert_eq!(hunk_count(&segments), 1);
        fill_bases(&folder, "f.txt", &mut segments);
        let hunk = segments.iter().find_map(|segment| match segment {
            Segment::Conflict(hunk) => Some(hunk.clone()),
            Segment::Text(_) => None,
        });
        let hunk = hunk.unwrap();
        assert_eq!(hunk.base.as_deref(), Some("one\ntwo\n"));
        assert_eq!(merge(&hunk).and_then(|merged| merged.combined).as_deref(), Some("ONE\nTWO\n"));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
