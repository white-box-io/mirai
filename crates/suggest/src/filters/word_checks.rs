use super::*;

pub(super) fn char_at(value: &[char], index: i64) -> Option<char> {
    if index < 0 || index as usize >= value.len() {
        None
    } else {
        Some(value[index as usize])
    }
}

pub(super) fn is_separator_at_pos(value: &[char], index: i64) -> bool {
    let Some(c) = char_at(value, index) else {
        return false;
    };
    matches!(
        c,
        '_' | '-'
            | '.'
            | ' '
            | '/'
            | '\\'
            | '\''
            | '"'
            | ':'
            | '$'
            | '<'
            | '>'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
    ) || is_emoji_imprecise(c as u32)
}

pub(super) fn is_whitespace_at_pos(value: &[char], index: i64) -> bool {
    matches!(char_at(value, index), Some(' ') | Some('\t'))
}

pub(super) fn is_upper_case_at_pos(pos: i64, word: &[char], word_low: &[char]) -> bool {
    let upper = char_at(word, pos);
    upper.is_some() && upper != char_at(word_low, pos)
}

#[allow(clippy::too_many_arguments)]
pub fn is_pattern_in_word(
    pattern_low: &[char],
    pattern_pos: usize,
    pattern_len: usize,
    word_low: &[char],
    word_pos: usize,
    word_len: usize,
    fill_min_word_pos: bool,
    tables: &mut Tables,
) -> bool {
    let mut pattern_pos = pattern_pos;
    let mut word_pos = word_pos;
    while pattern_pos < pattern_len && word_pos < word_len {
        if pattern_low[pattern_pos] == word_low[word_pos] {
            if fill_min_word_pos {
                tables.min_word_match_pos[pattern_pos] = word_pos;
            }
            pattern_pos += 1;
        }
        word_pos += 1;
    }
    pattern_pos == pattern_len
}

pub fn any_score(
    pattern: &[char],
    low_pattern: &[char],
    pattern_pos: usize,
    word: &[char],
    low_word: &[char],
    word_pos: usize,
) -> FuzzyScore {
    let max = pattern.len().min(13);
    let options = FuzzyScoreOptions { first_match_can_be_weak: true, boost_full_match: true };
    let mut pattern_pos = pattern_pos;
    while pattern_pos < max {
        if let Some(result) = fuzzy_score(pattern, low_pattern, pattern_pos, word, low_word, word_pos, options) {
            return result;
        }
        pattern_pos += 1;
    }
    FuzzyScore { score: 0.0, word_start: word_pos, matches: Vec::new() }
}

pub fn create_matches(score: Option<&FuzzyScore>) -> Vec<Match> {
    let Some(score) = score else {
        return Vec::new();
    };
    let mut res: Vec<Match> = Vec::new();
    let word_pos = score.word_start;
    // `matches` lists the last pattern character first, so reverse it to build runs front to back.
    for &column in score.matches.iter().rev() {
        let pos = column as i64 + word_pos as i64;
        if pos < 0 {
            continue;
        }
        let pos = pos as usize;
        match res.last_mut() {
            Some(last) if last.end as i64 == pos as i64 => last.end = pos + 1,
            _ => res.push(Match { start: pos, end: pos + 1 }),
        }
    }
    res
}
