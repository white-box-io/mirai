//! VS Code's suggestion locality distance, ported from `vs/editor/contrib/suggest/browser/wordDistance.ts`.

use std::collections::HashMap;

/// A single line position, 1-based column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }

    fn equals(&self, other: &Position) -> bool {
        self.line == other.line && self.column == other.column
    }
}

/// A single line range, 1-based positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl Range {
    pub fn from_positions(start: Position, end: Position) -> Self {
        Self { start_line: start.line, start_column: start.column, end_line: end.line, end_column: end.column }
    }

    /// Range comparison by start position, then by end position, like `Range.compareRangesUsingStarts`.
    fn compare_ranges_using_starts(&self, other: &Range) -> std::cmp::Ordering {
        (self.start_line, self.start_column).cmp(&(other.start_line, other.start_column))
    }

    fn contains_range(&self, other: &Range) -> bool {
        (self.start_line, self.start_column) <= (other.start_line, other.start_column)
            && (other.start_line, other.start_column) <= (self.end_line, self.end_column)
    }
}

const FAR_AWAY: i64 = 2 << 20;

pub trait WordDistance {
    fn distance(&self, anchor: Position, item: &WordDistanceItem) -> i64;
}

/// The bits of a completion item the distance needs.
#[derive(Clone, Debug)]
pub struct WordDistanceItem {
    pub label: String,
    pub kind: i64,
}

/// `WordDistance.None`: every item is equally close.
#[derive(Clone, Copy, Debug)]
pub struct NoWordDistance;

pub const NONE: NoWordDistance = NoWordDistance;

impl WordDistance for NoWordDistance {
    fn distance(&self, _anchor: Position, _item: &WordDistanceItem) -> i64 {
        0
    }
}

pub const KEYWORD_KIND: i64 = 17;

/// The inputs that would otherwise come from the editor: current position, the bracket
/// selection ranges of that position, and the word ranges of the surrounding region.
pub struct LocalityInputs {
    pub position: Position,
    pub current_position: Position,
    pub selection_ranges: Vec<Range>,
    pub word_ranges: HashMap<String, Vec<Range>>,
}

pub struct LocalityWordDistance {
    position: Position,
    current_position: Position,
    selection_ranges: Vec<Range>,
    word_ranges: HashMap<String, Vec<Range>>,
}

impl LocalityWordDistance {
    /// Mirrors `WordDistance.create` after the worker returned the ranges.
    pub fn new(inputs: LocalityInputs) -> Self {
        Self {
            position: inputs.position,
            current_position: inputs.current_position,
            selection_ranges: inputs.selection_ranges,
            word_ranges: inputs.word_ranges,
        }
    }
}

impl WordDistance for LocalityWordDistance {
    fn distance(&self, anchor: Position, item: &WordDistanceItem) -> i64 {
        if !self.position.equals(&self.current_position) {
            return 0;
        }
        if item.kind == KEYWORD_KIND {
            return FAR_AWAY;
        }
        let Some(word_lines) = self.word_ranges.get(&item.label) else {
            return FAR_AWAY;
        };
        if word_lines.is_empty() {
            return FAR_AWAY;
        }
        let best_word_range = find_best_word_range(word_lines, anchor);
        let mut block_distance = self.selection_ranges.len() as i64;
        for range in &self.selection_ranges {
            if !range.contains_range(&best_word_range) {
                break;
            }
            block_distance -= 1;
        }
        block_distance
    }
}

fn find_best_word_range(word_lines: &[Range], anchor: Position) -> Range {
    let anchor_range = Range::from_positions(anchor, anchor);
    // Same as JS `binarySearch`: the last index whose key is not greater, whichever on ties.
    let mut low = 0;
    let mut high = word_lines.len();
    while low < high {
        let mid = (low + high) / 2;
        match word_lines[mid].compare_ranges_using_starts(&anchor_range) {
            std::cmp::Ordering::Greater => high = mid,
            _ => low = mid + 1,
        }
    }
    if low > 0 {
        word_lines[low - 1]
    } else {
        word_lines[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start_line: usize, start_column: usize, end_line: usize, end_column: usize) -> Range {
        Range { start_line, start_column, end_line, end_column }
    }

    fn item(label: &str, kind: i64) -> WordDistanceItem {
        WordDistanceItem { label: label.to_string(), kind }
    }

    #[test]
    fn none_returns_zero() {
        assert_eq!(NoWordDistance.distance(Position::new(1, 1), &item("a", 13)), 0);
    }

    #[test]
    fn suggest_locality_bonus_can_boost_current_word_90515() {
        let position = Position::new(2, 2);
        // Real ranges from `function abc(aa, ab){\na\n}` with the cursor on line 2; `WordDistance.create`
        // drops the word under the cursor ("a"), and only the line 2 "a" lies inside the bracket block.
        let word_ranges: HashMap<String, Vec<Range>> = [
            ("function".to_string(), vec![range(1, 1, 1, 9)]),
            ("abc".to_string(), vec![range(1, 10, 1, 13)]),
            ("aa".to_string(), vec![range(1, 14, 1, 16)]),
            ("ab".to_string(), vec![range(1, 18, 1, 20)]),
        ]
        .into_iter()
        .collect();
        let distance = LocalityWordDistance::new(LocalityInputs {
            position,
            current_position: position,
            selection_ranges: vec![range(2, 1, 3, 2)],
            word_ranges,
        });

        let d1 = distance.distance(position, &item("a", 0));
        let d2 = distance.distance(position, &item("aa", 0));
        let d3 = distance.distance(position, &item("ab", 0));

        assert!(d1 > d2, "d1={d1} d2={d2}");
        assert_eq!(d2, d3);
    }

    #[test]
    fn keyword_is_far_away() {
        let position = Position::new(2, 2);
        let mut word_ranges = HashMap::new();
        word_ranges.insert("if".to_string(), vec![range(1, 1, 1, 3)]);
        let distance = LocalityWordDistance::new(LocalityInputs {
            position,
            current_position: position,
            selection_ranges: vec![range(1, 1, 3, 1)],
            word_ranges,
        });
        assert_eq!(distance.distance(position, &item("if", KEYWORD_KIND)), FAR_AWAY);
    }

    #[test]
    fn word_inside_every_selection_block_is_closest() {
        let position = Position::new(2, 2);
        let mut word_ranges = HashMap::new();
        word_ranges.insert("inner".to_string(), vec![range(2, 2, 2, 6)]);
        let distance = LocalityWordDistance::new(LocalityInputs {
            position,
            current_position: position,
            selection_ranges: vec![range(1, 1, 3, 1), range(1, 1, 3, 1)],
            word_ranges,
        });
        assert_eq!(distance.distance(position, &item("inner", 0)), 0);
    }

    #[test]
    fn word_outside_selection_blocks_counts_them_all() {
        let position = Position::new(2, 2);
        let mut word_ranges = HashMap::new();
        word_ranges.insert("outer".to_string(), vec![range(5, 1, 5, 1)]);
        let distance = LocalityWordDistance::new(LocalityInputs {
            position,
            current_position: position,
            selection_ranges: vec![range(1, 1, 3, 1), range(1, 1, 3, 1)],
            word_ranges,
        });
        assert_eq!(distance.distance(position, &item("outer", 0)), 2);
    }

    #[test]
    fn moved_position_has_no_distance() {
        let mut word_ranges = HashMap::new();
        word_ranges.insert("far".to_string(), Vec::new());
        let distance = LocalityWordDistance::new(LocalityInputs {
            position: Position::new(2, 2),
            current_position: Position::new(3, 2),
            selection_ranges: vec![range(1, 1, 3, 1)],
            word_ranges,
        });
        assert_eq!(distance.distance(Position::new(2, 2), &item("far", 0)), 0);
    }

    #[test]
    fn best_word_range_closest_before_anchor() {
        let lines = vec![range(1, 1, 1, 4), range(3, 1, 3, 4), range(5, 1, 5, 4)];
        assert_eq!(find_best_word_range(&lines, Position::new(4, 0)), lines[1]);
        assert_eq!(find_best_word_range(&lines, Position::new(3, 2)), lines[1]);
        assert_eq!(find_best_word_range(&lines, Position::new(4, 1)), lines[1]);
        // range and anchor starting together compare equal, so the range wins.
        assert_eq!(find_best_word_range(&lines, Position::new(3, 1)), lines[1]);
        assert_eq!(find_best_word_range(&lines, Position::new(2, 1)), lines[0]);
        assert_eq!(find_best_word_range(&lines, Position::new(1, 1)), lines[0]);
        assert_eq!(find_best_word_range(&lines, Position::new(9, 1)), lines[2]);
        assert_eq!(find_best_word_range(&lines, Position::new(0, 1)), lines[0]);
    }
}
