//! Fuzzy scoring for "Go to file": the query letters in order inside a relative path.
//! Matches in the file name, next to each other, or at word starts score higher.

const NO_SCORE: i32 = i32::MIN / 2;
const NO_PREVIOUS: usize = usize::MAX;
const WORD_START_BONUS: i32 = 8;
const CAMEL_BONUS: i32 = 6;
const FILE_NAME_BONUS: i32 = 3;
const SAME_CASE_BONUS: i32 = 1;
const CONSECUTIVE_BONUS: i32 = 6;
const GAP_PENALTY: i32 = 1;
const EXACT_NAME_BONUS: i32 = 1000;
const NAME_WITHOUT_EXTENSION_BONUS: i32 = 800;
const NAME_PREFIX_BONUS: i32 = 500;
const NAME_CONTAINS_BONUS: i32 = 250;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub score: i32,
    /// Character indexes (not bytes) of the matched letters in the path.
    pub positions: Vec<usize>,
}

fn is_separator(character: char) -> bool {
    matches!(character, '/' | '\\' | '_' | '-' | '.' | ' ')
}

fn lowercase(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

fn letter_bonus(path: &[char], index: usize, name_start: usize, typed: char) -> i32 {
    let mut bonus = 0;
    if index == 0 || is_separator(path[index - 1]) {
        bonus += WORD_START_BONUS;
    } else if path[index - 1].is_lowercase() && path[index].is_uppercase() {
        bonus += CAMEL_BONUS;
    }
    if index >= name_start {
        bonus += FILE_NAME_BONUS;
    }
    if path[index] == typed {
        bonus += SAME_CASE_BONUS;
    }
    bonus
}

/// Best letter positions for `query` in `path`, or None when the letters are not all there in order.
pub fn fuzzy_match(path: &str, query: &str) -> Option<FuzzyMatch> {
    let typed: Vec<char> = query.chars().filter(|character| !character.is_whitespace()).collect();
    if typed.is_empty() {
        return None;
    }
    let characters: Vec<char> = path.chars().collect();
    let lowered: Vec<char> = characters.iter().copied().map(lowercase).collect();
    let wanted: Vec<char> = typed.iter().copied().map(lowercase).collect();
    if !is_subsequence(&lowered, &wanted) {
        return None;
    }
    let name_start = characters.iter().rposition(|character| matches!(character, '/' | '\\')).map_or(0, |index| index + 1);
    let (scores, previous) = fill_tables(&characters, &lowered, &wanted, &typed, name_start);
    let last_row = wanted.len() - 1;
    let width = characters.len();
    let (end, best) = (0..width).map(|column| (column, scores[last_row * width + column])).max_by_key(|(_, score)| *score)?;
    if best <= NO_SCORE {
        return None;
    }
    let positions = trace_positions(&previous, width, last_row, end);
    let score = best + name_bonus(&characters[name_start..], &wanted) - characters.len() as i32 / 16;
    Some(FuzzyMatch { score, positions })
}

fn is_subsequence(lowered: &[char], wanted: &[char]) -> bool {
    let mut remaining = wanted.iter().peekable();
    for character in lowered {
        if remaining.peek().is_some_and(|next| *next == character) {
            remaining.next();
        }
    }
    remaining.peek().is_none()
}

/// The same test as `is_subsequence` without allocating, so most paths drop out before the scoring tables.
fn has_letters_in_order(path: &str, wanted: &[char]) -> bool {
    let mut remaining = wanted.iter().peekable();
    for character in path.chars().map(lowercase) {
        if remaining.peek().is_some_and(|next| **next == character) {
            remaining.next();
        }
    }
    remaining.peek().is_none()
}

/// `scores[row * width + column]`: best score with query letter `row` placed at path letter `column`.
fn fill_tables(characters: &[char], lowered: &[char], wanted: &[char], typed: &[char], name_start: usize) -> (Vec<i32>, Vec<usize>) {
    let width = characters.len();
    let mut scores = vec![NO_SCORE; wanted.len() * width];
    let mut previous = vec![NO_PREVIOUS; wanted.len() * width];
    for row in 0..wanted.len() {
        let mut gapped_best = NO_SCORE;
        let mut gapped_from = NO_PREVIOUS;
        for column in 0..width {
            if row > 0 && column >= 2 {
                let earlier = scores[(row - 1) * width + column - 2];
                if earlier > NO_SCORE && earlier + (column as i32 - 2) * GAP_PENALTY > gapped_best {
                    gapped_best = earlier + (column as i32 - 2) * GAP_PENALTY;
                    gapped_from = column - 2;
                }
            }
            if lowered[column] != wanted[row] {
                continue;
            }
            let bonus = letter_bonus(characters, column, name_start, typed[row]);
            let (base, from) = if row == 0 { (0, NO_PREVIOUS) } else { best_predecessor(&scores, width, row, column, gapped_best, gapped_from) };
            if row > 0 && from == NO_PREVIOUS {
                continue;
            }
            scores[row * width + column] = base + bonus;
            previous[row * width + column] = from;
        }
    }
    (scores, previous)
}

fn best_predecessor(scores: &[i32], width: usize, row: usize, column: usize, gapped_best: i32, gapped_from: usize) -> (i32, usize) {
    let mut best = (NO_SCORE, NO_PREVIOUS);
    if column >= 1 {
        let adjacent = scores[(row - 1) * width + column - 1];
        if adjacent > NO_SCORE {
            best = (adjacent + CONSECUTIVE_BONUS, column - 1);
        }
    }
    if gapped_from != NO_PREVIOUS {
        let gapped = gapped_best - (column as i32 - 1) * GAP_PENALTY;
        if gapped > best.0 {
            best = (gapped, gapped_from);
        }
    }
    best
}

fn trace_positions(previous: &[usize], width: usize, last_row: usize, end: usize) -> Vec<usize> {
    let mut positions = vec![end];
    let mut column = end;
    for row in (1..=last_row).rev() {
        column = previous[row * width + column];
        positions.push(column);
    }
    positions.reverse();
    positions
}

/// Typing the file name itself beats typing a piece of it, which beats letters spread around.
fn name_bonus(name: &[char], wanted: &[char]) -> i32 {
    let name: String = name.iter().copied().map(lowercase).collect();
    let wanted: String = wanted.iter().collect();
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
    if name == wanted {
        EXACT_NAME_BONUS
    } else if stem == wanted {
        NAME_WITHOUT_EXTENSION_BONUS
    } else if name.starts_with(&wanted) {
        NAME_PREFIX_BONUS
    } else if name.contains(&wanted) {
        NAME_CONTAINS_BONUS
    } else {
        0
    }
}

/// The best `limit` paths for `query`, best first. Returns indexes into `paths`.
pub fn top_matches(paths: &[String], query: &str, limit: usize) -> Vec<(usize, FuzzyMatch)> {
    let wanted: Vec<char> = query.chars().filter(|character| !character.is_whitespace()).map(lowercase).collect();
    let mut found: Vec<(usize, FuzzyMatch)> = paths
        .iter()
        .enumerate()
        .filter(|(_, path)| has_letters_in_order(path, &wanted))
        .filter_map(|(index, path)| fuzzy_match(path, query).map(|found| (index, found)))
        .collect();
    found.sort_by(|first, second| second.1.score.cmp(&first.1.score).then(paths[first.0].len().cmp(&paths[second.0].len())).then(first.0.cmp(&second.0)));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(path: &str, query: &str) -> i32 {
        fuzzy_match(path, query).unwrap().score
    }

    #[::core::prelude::v1::test]
    fn the_cheap_prefilter_agrees_with_the_full_match() {
        let wanted: Vec<char> = "mn".chars().collect();
        assert!(has_letters_in_order("src/Main.rs", &wanted));
        assert!(!has_letters_in_order("src/nm.rs", &wanted));
    }

    #[::core::prelude::v1::test]
    fn letters_must_all_be_there_in_order() {
        assert_eq!(fuzzy_match("src/main.rs", "zzz"), None);
        assert_eq!(fuzzy_match("src/main.rs", "nam"), None);
        assert_eq!(fuzzy_match("src/main.rs", ""), None);
    }

    #[::core::prelude::v1::test]
    fn exact_name_beats_prefix_beats_subsequence() {
        let exact = score("src/main.rs", "main.rs");
        let prefix = score("src/main.rs.bak", "main.rs");
        let spread = score("src/my_app_in.rs", "main.rs");
        assert!(exact > prefix, "{exact} > {prefix}");
        assert!(prefix > spread, "{prefix} > {spread}");
    }

    #[::core::prelude::v1::test]
    fn name_without_extension_beats_contains() {
        assert!(score("a/main.rs", "main") > score("a/domain.rs", "main"));
    }

    #[::core::prelude::v1::test]
    fn path_segments_beat_scattered_letters() {
        assert!(score("src/main.rs", "src/main") > score("a/s/r/c/m/a/i/n.rs", "src/main"));
    }

    #[::core::prelude::v1::test]
    fn word_starts_beat_middle_letters() {
        assert!(score("crates/file_picker.rs", "fp") > score("crates/xfxpx.rs", "fp"));
    }

    #[::core::prelude::v1::test]
    fn file_name_beats_folder_match() {
        assert!(score("docs/readme/a.txt", "readme") < score("docs/readme.md", "readme"));
    }

    #[::core::prelude::v1::test]
    fn matching_ignores_case_and_reports_positions() {
        let found = fuzzy_match("src/Main.rs", "MAIN").unwrap();
        assert_eq!(found.positions, vec![4, 5, 6, 7]);
    }

    #[::core::prelude::v1::test]
    fn top_matches_sorts_and_limits() {
        let paths: Vec<String> = ["a/m_a_i_n.rs", "src/main.rs", "notes.txt", "main.rs"].iter().map(|path| path.to_string()).collect();
        let top = top_matches(&paths, "main.rs", 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].0, 3);
        assert_eq!(top[1].0, 1);
    }
}
