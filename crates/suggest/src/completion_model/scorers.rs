use super::*;

pub(super) type FuzzyScorer = fn(&[char], &[char], usize, &[char], &[char], usize, FuzzyScoreOptions) -> Option<FuzzyScore>;

pub(super) const FUZZY_SCORE: FuzzyScorer = filters::fuzzy_score;
pub(super) const GRACEFUL_AGGRESSIVE: FuzzyScorer = graceful_aggressive_scorer;

pub(super) fn graceful_aggressive_scorer(pattern: &[char], low_pattern: &[char], pattern_pos: usize, word: &[char], low_word: &[char], word_pos: usize, _options: FuzzyScoreOptions) -> Option<FuzzyScore> {
    filters::fuzzy_score_graceful_aggressive(pattern, low_pattern, pattern_pos, word, low_word, word_pos)
}

pub(super) fn lowercase_chars(text: &str) -> Vec<char> {
    text.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// Mirror of `compareIgnoreCase(a, b) === 0`: lowering is applied per code point on both sides.
pub(super) fn equals_ignore_case(first: &str, second: &str) -> bool {
    lowercase_chars(first) == lowercase_chars(second)
}

pub(super) fn pick_score_fn(filter_graceful: bool, source_len: usize) -> FuzzyScorer {
    if !filter_graceful || source_len > 2000 {
        FUZZY_SCORE
    } else {
        GRACEFUL_AGGRESSIVE
    }
}

pub(super) fn default_score() -> FuzzyScore {
    FuzzyScore { score: FuzzyScore::DEFAULT_SCORE, word_start: 0, matches: Vec::new() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refilter {
    Nothing,
    All,
    Incr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnippetSortOrder {
    Top,
    Bottom,
    Inline,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionStats {
    pub p_label_len: usize,
}

#[derive(Clone, Debug)]
pub struct ScoredItem {
    pub item: SuggestItem,
    pub score: FuzzyScore,
    pub distance: i64,
    pub idx: usize,
    pub word: String,
}

/// Sorted, filtered completion view model.
pub struct CompletionModel {
    pub(super) items: Vec<SuggestItem>,
    pub(super) column: usize,
    pub(super) word_distance: &'static dyn WordDistance,
    pub(super) filter_graceful: bool,
    pub(super) fuzzy_score_options: FuzzyScoreOptions,
    pub(super) snippet_sort_order: SnippetSortOrder,
    pub(super) line_context: LineContext,
    pub(super) refilter_kind: Refilter,
    pub(super) refilters: usize,
    pub(super) filtered_items: Option<Vec<ScoredItem>>,
    pub(super) items_by_provider: BTreeMap<usize, Vec<SuggestItem>>,
    pub(super) incomplete_containers: BTreeMap<usize, bool>,
    pub(super) stats: CompletionStats,
}
