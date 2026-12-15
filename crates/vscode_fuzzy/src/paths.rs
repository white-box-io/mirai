// Mirai adapter for the ported scorer; not from rscode.
//! Ranks relative file paths the way VS Code's "Go to file" does: the file name is the label, its folder the
//! description.

use crate::scorer::{compare_item_scores, prepare_query, score_item_uncached, ScorerItem};

/// A path that matched: its index in the list, its score and the char indexes of the matched letters in the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathMatch {
    pub index: usize,
    pub score: i32,
    pub positions: Vec<usize>,
}

fn split(path: &str) -> (&str, Option<&str>) {
    match path.rfind(['/', '\\']) {
        Some(at) => (&path[at + 1..], Some(&path[..at])),
        None => (path, None),
    }
}

fn lowercase(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

/// Cheap test that every letter of `wanted` is in `path` in order, so most paths skip the scoring tables.
fn has_letters_in_order(path: &str, wanted: &[char]) -> bool {
    let mut remaining = wanted.iter().peekable();
    for character in path.chars().map(lowercase) {
        let character = if character == '\\' { '/' } else { character };
        if remaining.peek().is_some_and(|next| **next == character) {
            remaining.next();
        }
    }
    remaining.peek().is_none()
}

/// The best `limit` paths for `query`, best first. A query with spaces matches each word on its own, and a
/// query in quotes must appear as typed.
pub fn rank_paths(paths: &[String], query: &str, limit: usize) -> Vec<PathMatch> {
    let query = prepare_query(query);
    if query.piece.normalized.is_empty() {
        return Vec::new();
    }
    let pieces: Vec<Vec<char>> = match &query.values {
        Some(values) => values.iter().map(|piece| piece.normalized_lowercase.chars().map(|c| if c == '\\' { '/' } else { c }).collect()).collect(),
        None => vec![query.piece.normalized_lowercase.chars().map(|c| if c == '\\' { '/' } else { c }).collect()],
    };
    let mut found: Vec<(usize, crate::ItemScore)> = paths
        .iter()
        .enumerate()
        .filter(|(_, path)| pieces.iter().all(|piece| has_letters_in_order(path, piece)))
        .filter_map(|(index, path)| {
            let (label, description) = split(path);
            let score = score_item_uncached(&ScorerItem { label, description, path: Some(path) }, &query, true);
            (score.score > 0).then_some((index, score))
        })
        .collect();
    found.sort_by(|(a, score_a), (b, score_b)| {
        let (label_a, description_a) = split(&paths[*a]);
        let (label_b, description_b) = split(&paths[*b]);
        let item_a = ScorerItem { label: label_a, description: description_a, path: Some(&paths[*a]) };
        let item_b = ScorerItem { label: label_b, description: description_b, path: Some(&paths[*b]) };
        compare_item_scores(&item_a, score_a, &item_b, score_b, &query).then(a.cmp(b))
    });
    found.truncate(limit);
    found
        .into_iter()
        .map(|(index, score)| {
            let (_, description) = split(&paths[index]);
            let label_start = description.map_or(0, |description| description.chars().count() + 1);
            let mut positions: Vec<usize> = score.description_match.iter().flatten().flat_map(|range| range.clone()).collect();
            positions.extend(score.label_match.iter().flatten().flat_map(|range| (range.start + label_start)..(range.end + label_start)));
            positions.sort_unstable();
            positions.dedup();
            PathMatch { index, score: score.score, positions }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|path| path.to_string()).collect()
    }

    fn ranked(list: &[&str], query: &str) -> Vec<String> {
        let paths = paths(list);
        rank_paths(&paths, query, 10).into_iter().map(|found| paths[found.index].clone()).collect()
    }

    #[test]
    fn file_name_prefix_wins_and_shorter_names_first() {
        assert_eq!(ranked(&["src/windowActions.ts", "src/window.ts", "lib/awindow.ts"], "window"), ["src/window.ts", "src/windowActions.ts", "lib/awindow.ts"]);
    }

    #[test]
    fn words_match_on_their_own() {
        assert_eq!(ranked(&["crates/editor/src/main.rs", "crates/agent/src/main.rs", "crates/editor/src/lib.rs"], "main editor"), ["crates/editor/src/main.rs"]);
    }

    #[test]
    fn quotes_need_the_letters_together() {
        assert_eq!(ranked(&["src/mxain.rs", "src/main.rs"], "\"main\""), ["src/main.rs"]);
    }

    #[test]
    fn positions_count_chars_in_the_whole_path() {
        let paths = paths(&["src/Main.rs"]);
        assert_eq!(rank_paths(&paths, "main", 5)[0].positions, vec![4, 5, 6, 7]);
        let paths = super::tests::paths(&["src/main.rs"]);
        assert_eq!(rank_paths(&paths, "src/ma", 5)[0].positions, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn backslash_paths_match_slash_queries() {
        assert_eq!(ranked(&["src\\main.rs", "lib\\other.rs"], "src/main"), ["src\\main.rs"]);
    }

    #[test]
    fn whole_name_beats_the_same_name_in_a_folder_and_scattered_letters() {
        assert_eq!(ranked(&["a/m_a_i_n.rs", "src/main.rs", "notes.txt", "main.rs"], "main.rs")[..2], ["main.rs", "src/main.rs"]);
    }

    #[test]
    fn no_letters_no_match() {
        assert!(ranked(&["src/main.rs"], "zzz").is_empty());
        assert!(ranked(&["src/main.rs"], "").is_empty());
    }
}
