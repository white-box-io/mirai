use super::*;

pub fn fuzzy_score_graceful_aggressive(pattern: &[char], low_pattern: &[char], pattern_pos: usize, word: &[char], low_word: &[char], word_pos: usize) -> Option<FuzzyScore> {
    fuzzy_score_with_permutations(pattern, low_pattern, pattern_pos, word, low_word, word_pos, true, FuzzyScoreOptions::DEFAULT)
}

pub fn fuzzy_score_graceful(pattern: &[char], low_pattern: &[char], pattern_pos: usize, word: &[char], low_word: &[char], word_pos: usize) -> Option<FuzzyScore> {
    fuzzy_score_with_permutations(pattern, low_pattern, pattern_pos, word, low_word, word_pos, false, FuzzyScoreOptions::DEFAULT)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fuzzy_score_with_permutations(
    pattern: &[char],
    low_pattern: &[char],
    pattern_pos: usize,
    word: &[char],
    low_word: &[char],
    word_pos: usize,
    aggressive: bool,
    options: FuzzyScoreOptions,
) -> Option<FuzzyScore> {
    let mut top = fuzzy_score(pattern, low_pattern, pattern_pos, word, low_word, word_pos, options);

    if top.is_some() && !aggressive {
        return top;
    }

    if pattern.len() >= 3 {
        let tries = 7.min(pattern.len() - 1);
        let mut moving_pattern_pos = pattern_pos + 1;
        while moving_pattern_pos < tries {
            if let Some(new_pattern) = next_typo_permutation(pattern, moving_pattern_pos) {
                // `newPattern.toLowerCase()` in the original; case mapping never changes the length of a `char`.
                let new_low: Vec<char> = new_pattern.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
                let candidate = fuzzy_score(&new_pattern, &new_low, pattern_pos, word, low_word, word_pos, options);
                if let Some(mut candidate) = candidate {
                    candidate.score -= 3.0;
                    if top.as_ref().is_none_or(|top| candidate.score > top.score) {
                        top = Some(candidate);
                    }
                }
            }
            moving_pattern_pos += 1;
        }
    }

    top
}

pub(super) fn next_typo_permutation(pattern: &[char], pattern_pos: usize) -> Option<Vec<char>> {
    if pattern_pos + 1 >= pattern.len() {
        return None;
    }
    let swap1 = pattern[pattern_pos];
    let swap2 = pattern[pattern_pos + 1];
    if swap1 == swap2 {
        return None;
    }
    let mut result = Vec::with_capacity(pattern.len());
    result.extend_from_slice(&pattern[..pattern_pos]);
    result.push(swap2);
    result.push(swap1);
    result.extend_from_slice(&pattern[pattern_pos + 2..]);
    Some(result)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn do_score(
    pattern: &[char],
    pattern_low: &[char],
    pattern_pos: usize,
    pattern_start: usize,
    word: &[char],
    word_low: &[char],
    word_pos: i64,
    word_len: usize,
    word_start: usize,
    new_match_start: bool,
    out_first_match_strong: &mut bool,
) -> f64 {
    let same = match (char_at(pattern_low, pattern_pos as i64), char_at(word_low, word_pos)) {
        (Some(a), Some(b)) => a == b,
        _ => return SCORE_MIN,
    };
    if !same {
        return SCORE_MIN;
    }

    let at_word_position = word_pos == pattern_pos as i64 - pattern_start as i64;
    let word_is_upper = is_upper_case_at_pos(word_pos, word, word_low);
    let previous_is_upper = word_pos == 0 || !is_upper_case_at_pos(word_pos - 1, word, word_low);
    let at_separator = is_separator_at_pos(word_low, word_pos) && (word_pos == 0 || !is_separator_at_pos(word_low, word_pos - 1));
    let after_separator = is_separator_at_pos(word_low, word_pos - 1) || is_whitespace_at_pos(word_low, word_pos - 1);
    let same_case = char_at(pattern, pattern_pos as i64) == char_at(word, word_pos);

    let mut score = 1.0;
    let mut is_gap_location = false;
    if at_word_position {
        score = if same_case { 7.0 } else { 5.0 };
    } else if word_is_upper && previous_is_upper {
        score = if same_case { 7.0 } else { 5.0 };
        is_gap_location = true;
    } else if at_separator {
        score = 5.0;
    } else if after_separator {
        score = 5.0;
        is_gap_location = true;
    }

    if score > 1.0 && pattern_pos == pattern_start {
        *out_first_match_strong = true;
    }

    if !is_gap_location {
        is_gap_location = is_upper_case_at_pos(word_pos, word, word_low) || is_separator_at_pos(word_low, word_pos - 1) || is_whitespace_at_pos(word_low, word_pos - 1);
    }

    if pattern_pos == pattern_start {
        if word_pos > word_start as i64 {
            score -= if is_gap_location { 3.0 } else { 5.0 };
        }
    } else if new_match_start {
        score += if is_gap_location { 2.0 } else { 0.0 };
    } else {
        score += if is_gap_location { 0.0 } else { 1.0 };
    }

    if word_pos + 1 == word_len as i64 {
        score -= if is_gap_location { 3.0 } else { 5.0 };
    }

    score
}

// Copied from `strings.isEmojiImprecise`, a fast approximation generated from the Unicode emoji data.
pub(super) fn is_emoji_imprecise(x: u32) -> bool {
    (0x1F1E6..=0x1F1FF).contains(&x)
        || x == 8986
        || x == 8987
        || x == 9200
        || x == 9203
        || (9728..=10175).contains(&x)
        || x == 11088
        || x == 11093
        || (127744..=128591).contains(&x)
        || (128640..=128764).contains(&x)
        || (128992..=129008).contains(&x)
        || (129280..=129535).contains(&x)
        || (129648..=129782).contains(&x)
}
