use super::*;

pub fn fuzzy_score(
    pattern: &[char],
    pattern_low: &[char],
    pattern_start: usize,
    word: &[char],
    word_low: &[char],
    word_start: usize,
    options: FuzzyScoreOptions,
) -> Option<FuzzyScore> {
    let pattern_len = pattern.len().min(MAX_LEN);
    let word_len = word.len().min(MAX_LEN);

    if pattern_start >= pattern_len || word_start >= word_len || pattern_len - pattern_start > word_len - word_start {
        return None;
    }

    TABLES.with(|tables| {
        let tables_ref: &mut Tables = &mut tables.borrow_mut();

        if !is_pattern_in_word(pattern_low, pattern_start, pattern_len, word_low, word_start, word_len, true, tables_ref) {
            return None;
        }
        fill_in_max_word_match_pos(tables_ref, pattern_len, word_len, pattern_start, word_start, pattern_low, word_low);

        let mut has_strong_first_match = false;
        let mut pattern_row: i64 = 1;
        let mut pattern_pos = pattern_start;
        let mut column: i64 = 1;
        while pattern_pos < pattern_len {
            let min_word_match_pos = tables_ref.min_word_match_pos[pattern_pos] as i64;
            let max_word_match_pos = tables_ref.max_word_match_pos[pattern_pos] as i64;
            let next_max_word_match_pos = if pattern_pos + 1 < pattern_len {
                tables_ref.max_word_match_pos[pattern_pos + 1] as i64
            } else {
                word_len as i64
            };

            column = min_word_match_pos - word_start as i64 + 1;
            let mut word_pos = min_word_match_pos;

            while word_pos < next_max_word_match_pos {
                let mut score = SCORE_MIN;
                let mut can_come_diag = false;

                if word_pos <= max_word_match_pos {
                    score = do_score(
                        pattern,
                        pattern_low,
                        pattern_pos,
                        pattern_start,
                        word,
                        word_low,
                        word_pos,
                        word_len,
                        word_start,
                        tables_ref.diag[pattern_row as usize - 1][(column - 1) as usize] == 0,
                        &mut has_strong_first_match,
                    );
                }

                let mut diag_score = 0.0;
                if score != SCORE_MIN {
                    can_come_diag = true;
                    diag_score = score + tables_ref.table[pattern_row as usize - 1][(column - 1) as usize];
                }

                let can_come_left = word_pos > min_word_match_pos;
                let left_score = if can_come_left {
                    tables_ref.table[pattern_row as usize][(column - 1) as usize]
                        + if tables_ref.diag[pattern_row as usize][(column - 1) as usize] > 0 { -5.0 } else { 0.0 }
                } else {
                    0.0
                };

                let can_come_left_left = word_pos > min_word_match_pos + 1 && tables_ref.diag[pattern_row as usize][(column - 1) as usize] > 0;
                let left_left_score = if can_come_left_left {
                    tables_ref.table[pattern_row as usize][(column - 2) as usize]
                        + if tables_ref.diag[pattern_row as usize][(column - 2) as usize] > 0 { -5.0 } else { 0.0 }
                } else {
                    0.0
                };

                let row = pattern_row as usize;
                let col = column as usize;
                if can_come_left_left && (!can_come_left || left_left_score >= left_score) && (!can_come_diag || left_left_score >= diag_score) {
                    tables_ref.table[row][col] = left_left_score;
                    tables_ref.arrows[row][col] = LEFT_LEFT;
                    tables_ref.diag[row][col] = 0;
                } else if can_come_left && (!can_come_diag || left_score >= diag_score) {
                    tables_ref.table[row][col] = left_score;
                    tables_ref.arrows[row][col] = LEFT;
                    tables_ref.diag[row][col] = 0;
                } else if can_come_diag {
                    tables_ref.table[row][col] = diag_score;
                    tables_ref.arrows[row][col] = DIAG;
                    tables_ref.diag[row][col] = tables_ref.diag[row - 1][col - 1] + 1;
                } else {
                    debug_assert!(false, "not possible");
                }

                column += 1;
                word_pos += 1;
            }

            pattern_row += 1;
            pattern_pos += 1;
        }

        if !has_strong_first_match && !options.first_match_can_be_weak {
            return None;
        }

        pattern_row -= 1;
        column -= 1;
        Some(backtrack(tables_ref, pattern_row, column, pattern_low, pattern_start, word_low, word_len, word, word_start, options))
    })
}

pub(super) fn fill_in_max_word_match_pos(
    tables: &mut Tables,
    pattern_len: usize,
    word_len: usize,
    pattern_start: usize,
    word_start: usize,
    pattern_low: &[char],
    word_low: &[char],
) {
    let mut pattern_pos = pattern_len as i64 - 1;
    let mut word_pos = word_len as i64 - 1;
    while pattern_pos >= pattern_start as i64 && word_pos >= word_start as i64 {
        if pattern_low[pattern_pos as usize] == word_low[word_pos as usize] {
            tables.max_word_match_pos[pattern_pos as usize] = word_pos as usize;
            pattern_pos -= 1;
        }
        word_pos -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn backtrack(
    tables: &Tables,
    row: i64,
    column: i64,
    pattern_low: &[char],
    pattern_start: usize,
    word_low: &[char],
    word_len: usize,
    word: &[char],
    word_start: usize,
    options: FuzzyScoreOptions,
) -> FuzzyScore {
    let pattern_len = pattern_low.len();
    let mut matches = Vec::new();
    // The original reads `_table[row][column]` after decrementing; a zero column names no cell and yields undefined.
    let mut score = SCORE_MIN;
    if row >= 0 && column >= 1 {
        score = tables.table[row as usize][column as usize];
    }

    let mut backwards_diag_length: i64 = 0;
    let mut max_match_column: i64 = 0;

    let mut r = row;
    let mut c = column;
    while r >= 1 {
        let mut diag_column = c;
        while let Some(arrow) = arrow_at(tables, r, diag_column) {
            if arrow == LEFT_LEFT {
                diag_column -= 2;
            } else if arrow == LEFT {
                diag_column -= 1;
            } else {
                break;
            }
            if diag_column < 1 {
                break;
            }
        }

        let word_pos_back = word_start as i64 + c - 1;
        if backwards_diag_length > 1
            && char_at(pattern_low, pattern_start as i64 + r - 1) == char_at(word_low, word_pos_back)
            && !is_upper_case_at_pos(diag_column + word_start as i64 - 1, word, word_low)
            && backwards_diag_length + 1 > diag_at(tables, r, diag_column)
        {
            diag_column = c;
        }

        if diag_column == c {
            backwards_diag_length += 1;
        } else {
            backwards_diag_length = 1;
        }

        if max_match_column == 0 {
            max_match_column = diag_column;
        }

        r -= 1;
        c = diag_column - 1;
        matches.push(c as usize);
    }

    if word_len - word_start == pattern_len - pattern_start && options.boost_full_match {
        score += 2.0;
    }

    let skipped_chars_count = max_match_column as f64 - pattern_len as f64;
    FuzzyScore { score: score - skipped_chars_count, word_start, matches }
}

pub(super) fn arrow_at(tables: &Tables, row: i64, column: i64) -> Option<i32> {
    if row < 1 || column < 1 {
        return None;
    }
    Some(tables.arrows[row as usize][column as usize])
}

pub(super) fn diag_at(tables: &Tables, row: i64, column: i64) -> i64 {
    if row < 1 || column < 1 {
        return 0;
    }
    tables.diag[row as usize][column as usize]
}
