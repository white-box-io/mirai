use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct FuzzyScore {
    pub score: f64,
    pub word_start: usize,
    /// Column of each pattern character, one past its matched word position relative to `word_start`,
    /// stored from the last pattern character to the first.
    pub matches: Vec<usize>,
}

impl FuzzyScore {
    pub const DEFAULT_SCORE: f64 = -100.0;

    pub fn is_default(score: Option<&FuzzyScore>) -> bool {
        match score {
            None => true,
            Some(score) => score.matches.is_empty() && score.score == -100.0 && score.word_start == 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuzzyScoreOptions {
    pub first_match_can_be_weak: bool,
    pub boost_full_match: bool,
}

impl FuzzyScoreOptions {
    pub const DEFAULT: Self = Self { first_match_can_be_weak: false, boost_full_match: true };
}

impl Default for FuzzyScoreOptions {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub start: usize,
    pub end: usize,
}

pub struct Tables {
    pub(super) min_word_match_pos: Vec<usize>,
    pub(super) max_word_match_pos: Vec<usize>,
    pub(super) diag: Vec<Vec<i64>>,
    pub(super) table: Vec<Vec<f64>>,
    pub(super) arrows: Vec<Vec<i32>>,
}

pub(super) fn zero_table<T: Clone>(fill: T, width: usize) -> Vec<Vec<T>> {
    vec![vec![fill; width]; MAX_LEN + 1]
}

impl Default for Tables {
    fn default() -> Self {
        Self::new()
    }
}

impl Tables {
    pub fn new() -> Self {
        Self {
            min_word_match_pos: vec![0; 2 * MAX_LEN],
            max_word_match_pos: vec![0; 2 * MAX_LEN],
            diag: zero_table(0, 2 * MAX_LEN + 1),
            table: zero_table(0.0, 2 * MAX_LEN + 1),
            arrows: zero_table(0, 2 * MAX_LEN + 1),
        }
    }
}

thread_local! {
    pub(super) static TABLES: RefCell<Tables> = RefCell::new(Tables::new());
}
