//! Turns a file's aligned rows into what Review lists: blocks of changes with a few lines around them, the lines
//! of each (one column or side by side), and the notes on them.

use agent::changes::DiffLineKind;
use office::side_by_side::{Line, RowKind, SideRow};

use super::diff_lines::NumberedLine;

/// Unchanged lines shown around a change.
const CONTEXT_LINES: usize = 3;
const NAME_LIMIT: usize = 64;

/// Changes that lie close together, with the lines around them: a range of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffBlock {
    pub start: usize,
    pub end: usize,
    /// The first changed line, in the new file when it has one.
    pub line: usize,
    /// The function (or section) the change is in.
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Old,
    New,
    Both,
}

/// One row of the diff list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffRow {
    /// A block you took out, by its place in the undone list.
    Undone(usize),
    Head(usize),
    Line(usize, Half),
    Note(String),
    NoteEditor,
}

fn line_number(row: &SideRow) -> usize {
    row.right.as_ref().or(row.left.as_ref()).map_or(0, |line| line.number)
}

/// The nearest line above that starts at the margin with a word: a function, a class, a heading.
fn name_above(rows: &[SideRow], start: usize) -> String {
    let starts_section = |line: &&Line| line.text.starts_with(|letter: char| letter.is_alphabetic() || letter == '#');
    let above = rows[..=start.min(rows.len().saturating_sub(1))].iter().rev().filter_map(|row| row.right.as_ref()).find(starts_section);
    above.map(|line| line.text.trim_end_matches(['{', ' ', '\r', '\n']).chars().take(NAME_LIMIT).collect()).unwrap_or_default()
}

pub fn blocks_of(rows: &[SideRow]) -> Vec<DiffBlock> {
    let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
    for (start, end) in git_panel::hunk_patch::changed_runs(rows) {
        let (from, to) = (start.saturating_sub(CONTEXT_LINES), (end + CONTEXT_LINES).min(rows.len()));
        match ranges.last_mut() {
            Some(last) if from <= last.1 => last.1 = to,
            _ => ranges.push((from, to, start)),
        }
    }
    ranges.into_iter().map(|(start, end, changed)| DiffBlock { start, end, line: line_number(&rows[changed]), name: name_above(rows, start) }).collect()
}

/// In one column a run of changes shows all its old lines, then all its new ones.
fn unified_lines(rows: &[SideRow], start: usize, end: usize) -> Vec<(usize, Half)> {
    let mut lines = Vec::new();
    let mut at = start;
    while at < end {
        if rows[at].kind == RowKind::Same {
            lines.push((at, Half::New));
            at += 1;
            continue;
        }
        let run_end = (at..end).find(|&index| rows[index].kind == RowKind::Same).unwrap_or(end);
        lines.extend((at..run_end).filter(|&index| rows[index].left.is_some()).map(|index| (index, Half::Old)));
        lines.extend((at..run_end).filter(|&index| rows[index].right.is_some()).map(|index| (index, Half::New)));
        at = run_end;
    }
    lines
}

/// The whole list. `notes` are (line in the new file, note id); `noting` is the line a note is being written on.
pub fn diff_rows(rows: &[SideRow], blocks: &[DiffBlock], undone: usize, side_by_side: bool, notes: &[(usize, String)], noting: Option<usize>) -> Vec<DiffRow> {
    let mut list: Vec<DiffRow> = (0..undone).map(DiffRow::Undone).collect();
    for (index, block) in blocks.iter().enumerate() {
        list.push(DiffRow::Head(index));
        let lines = match side_by_side {
            true => (block.start..block.end).map(|row| (row, Half::Both)).collect(),
            false => unified_lines(rows, block.start, block.end),
        };
        for (row, half) in lines {
            list.push(DiffRow::Line(row, half));
            let Some(number) = rows[row].right.as_ref().filter(|_| half != Half::Old).map(|line| line.number).filter(|&number| number > 0) else { continue };
            list.extend(notes.iter().filter(|(line, _)| *line == number).map(|(_, id)| DiffRow::Note(id.clone())));
            if noting == Some(number) {
                list.push(DiffRow::NoteEditor);
            }
        }
    }
    list
}

/// Rows from the diff the agent reported, for a file git cannot compare (no repo, or already committed).
/// A number of 0 is not known.
pub fn rows_from_change(lines: Vec<NumberedLine>) -> Vec<SideRow> {
    let row = |line: NumberedLine| {
        let text = Line { number: line.number.unwrap_or(0), text: line.text };
        let (left, right, kind) = match line.kind {
            DiffLineKind::Hunk => return None,
            DiffLineKind::Added => (None, Some(text), RowKind::Added),
            DiffLineKind::Removed => (Some(text), None, RowKind::Removed),
            DiffLineKind::Context => (Some(Line { number: 0, text: text.text.clone() }), Some(text), RowKind::Same),
        };
        Some(SideRow { left, right, kind, left_parts: Vec::new(), right_parts: Vec::new() })
    };
    lines.into_iter().filter_map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use office::side_by_side::align_lines;

    fn sample() -> Vec<SideRow> {
        let old: String = (1..=30).map(|line| if line == 1 { "fn first() {\n".to_string() } else { format!("    line {line}\n") }).collect();
        let new = old.replace("    line 5\n", "    line five\n").replace("    line 25\n", "");
        align_lines(&old, &new)
    }

    #[::core::prelude::v1::test]
    fn far_changes_are_blocks_of_their_own() {
        let blocks = blocks_of(&sample());
        assert_eq!(blocks.len(), 2);
        assert_eq!((blocks[0].line, blocks[0].name.as_str()), (5, "fn first()"));
        assert_eq!((blocks[0].start, blocks[0].end), (1, 8));
    }

    #[::core::prelude::v1::test]
    fn one_column_shows_the_old_line_before_the_new_one() {
        let rows = sample();
        let blocks = blocks_of(&rows);
        let list = diff_rows(&rows, &blocks[..1], 0, false, &[(5, "n1".into())], Some(6));
        assert_eq!(list[0], DiffRow::Head(0));
        let old = list.iter().position(|row| *row == DiffRow::Line(4, Half::Old)).unwrap();
        assert_eq!(list[old + 1..old + 3], [DiffRow::Line(4, Half::New), DiffRow::Note("n1".into())]);
        assert!(list.contains(&DiffRow::NoteEditor));
        assert_eq!(diff_rows(&rows, &blocks[..1], 1, true, &[], None).len(), 1 + 1 + 7);
    }
}
