//! A file change's lines with line numbers. The stored diff keeps no numbers (its hunk rows read "···"), so
//! each hunk is found in the file as it is on disk now: its first kept or added line gives the start, and
//! the lines after it count up. Removed lines have no number in the new file.

use agent::changes::DiffLineKind;

pub struct NumberedLine {
    pub number: Option<usize>,
    pub kind: DiffLineKind,
    pub text: String,
}

/// The 1-based line in `file` where `text` first appears at or after `from`.
fn find_line(file: &[&str], text: &str, from: usize) -> Option<usize> {
    let wanted = text.trim_end();
    file.iter().enumerate().skip(from.saturating_sub(1)).find(|(_, line)| line.trim_end() == wanted).map(|(index, _)| index + 1)
}

/// The line the hunk starting at `start` begins on in the new file.
fn hunk_start(lines: &[(DiffLineKind, String)], start: usize, file: &[&str], from: usize) -> Option<usize> {
    for (kind, text) in lines.iter().skip(start) {
        match kind {
            DiffLineKind::Hunk => return None,
            DiffLineKind::Removed => {}
            _ => return find_line(file, text, from),
        }
    }
    None
}

pub fn numbered(lines: &[(DiffLineKind, String)], file_text: Option<&str>) -> Vec<NumberedLine> {
    let file: Vec<&str> = file_text.map(|text| text.lines().collect()).unwrap_or_default();
    let mut next: Option<usize> = None;
    let mut numbered = Vec::with_capacity(lines.len());
    for (index, (kind, text)) in lines.iter().enumerate() {
        let number = match kind {
            DiffLineKind::Hunk => {
                next = hunk_start(lines, index + 1, &file, next.unwrap_or(1));
                None
            }
            DiffLineKind::Removed => None,
            DiffLineKind::Added | DiffLineKind::Context => {
                let number = next;
                next = next.map(|line| line + 1);
                number
            }
        };
        numbered.push(NumberedLine { number, kind: *kind, text: text.trim_end_matches(['\n', '\r']).to_string() });
    }
    numbered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_come_from_the_file_on_disk() {
        let lines = vec![
            (DiffLineKind::Hunk, "···".to_string()),
            (DiffLineKind::Context, "b".to_string()),
            (DiffLineKind::Removed, "old".to_string()),
            (DiffLineKind::Added, "c".to_string()),
            (DiffLineKind::Context, "d".to_string()),
        ];
        let numbers: Vec<Option<usize>> = numbered(&lines, Some("a\nb\nc\nd\n")).iter().map(|line| line.number).collect();
        assert_eq!(numbers, [None, Some(2), None, Some(3), Some(4)]);
        let unknown: Vec<Option<usize>> = numbered(&lines, None).iter().map(|line| line.number).collect();
        assert!(unknown.iter().all(Option::is_none));
    }
}
