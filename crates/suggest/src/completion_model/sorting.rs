use super::*;

pub(super) fn score_item(
    item: &SuggestItem,
    word: &[char],
    word_low: &[char],
    word_len: i64,
    overwrite_before: i64,
    score_fn: FuzzyScorer,
    options: FuzzyScoreOptions,
) -> Option<FuzzyScore> {
    if word_len == 0 {
        return Some(default_score());
    }

    let mut word_pos = 0usize;
    while (word_pos as i64) < overwrite_before {
        match word.get(word_pos) {
            Some(' ') | Some('\t') => word_pos += 1,
            _ => break,
        }
    }

    if word_pos as i64 >= word_len {
        return Some(default_score());
    }

    let label_chars: Vec<char> = item.label.chars().collect();
    let label_low = lowercase_chars(&item.label);

    // VS Code scores the word from `wordPos` against the completion text.
    if let Some(filter_text) = &item.filter_text {
        let filter_chars: Vec<char> = filter_text.chars().collect();
        let filter_text_low = lowercase_chars(filter_text);
        let matched = score_fn(word, word_low, word_pos, &filter_chars, &filter_text_low, 0, options)?;
        if equals_ignore_case(filter_text, &item.label) {
            Some(matched)
        } else {
            let mut from_label = filters::any_score(word, word_low, word_pos, &label_chars, &label_low, 0);
            from_label.score = matched.score;
            Some(from_label)
        }
    } else {
        score_fn(word, word_low, word_pos, &label_chars, &label_low, 0, options)
    }
}

/// `content.slice(-count)`, including JS's `- |x|` form for negative counts.
pub(super) fn trailing_chars(content: &[char], count: i64) -> Vec<char> {
    let len = content.len() as i64;
    let start = if count == 0 { len } else { len - count.abs() };
    let start = start.clamp(0, len) as usize;
    content[start..].to_vec()
}

pub(super) fn sort_scored_items(items: &mut [ScoredItem], snippet_sort_order: SnippetSortOrder) {
    items.sort_by(|a, b| match snippet_sort_order {
        SnippetSortOrder::Top => compare_completion_items_snippets_up(a, b),
        SnippetSortOrder::Bottom => compare_completion_items_snippets_down(a, b),
        SnippetSortOrder::Inline | SnippetSortOrder::None => compare_completion_items(a, b),
    });
}

pub(super) fn compare_completion_items(a: &ScoredItem, b: &ScoredItem) -> Ordering {
    if a.score.score > b.score.score {
        Ordering::Less
    } else if a.score.score < b.score.score {
        Ordering::Greater
    } else if a.distance < b.distance {
        Ordering::Less
    } else if a.distance > b.distance {
        Ordering::Greater
    } else {
        a.idx.cmp(&b.idx)
    }
}

pub(super) fn compare_completion_items_snippets_down(a: &ScoredItem, b: &ScoredItem) -> Ordering {
    if a.item.kind != b.item.kind {
        if a.item.kind == SNIPPET_KIND {
            return Ordering::Greater;
        } else if b.item.kind == SNIPPET_KIND {
            return Ordering::Less;
        }
    }
    compare_completion_items(a, b)
}

pub(super) fn compare_completion_items_snippets_up(a: &ScoredItem, b: &ScoredItem) -> Ordering {
    if a.item.kind != b.item.kind {
        if a.item.kind == SNIPPET_KIND {
            return Ordering::Less;
        } else if b.item.kind == SNIPPET_KIND {
            return Ordering::Greater;
        }
    }
    compare_completion_items(a, b)
}

/// `defaultComparator` from `suggest.ts`: sortText, then label, then kind.
pub fn default_comparator(a: &SuggestItem, b: &SuggestItem) -> Ordering {
    if let (Some(a_sort), Some(b_sort)) = (&a.sort_text, &b.sort_text) {
        let order = a_sort.cmp(b_sort);
        if order != Ordering::Equal {
            return order;
        }
    }
    let order = a.label.cmp(&b.label);
    if order != Ordering::Equal {
        return order;
    }
    a.kind.cmp(&b.kind)
}

pub(super) fn snippet_up_comparator(a: &SuggestItem, b: &SuggestItem) -> Ordering {
    if a.kind != b.kind {
        if a.kind == SNIPPET_KIND {
            return Ordering::Less;
        } else if b.kind == SNIPPET_KIND {
            return Ordering::Greater;
        }
    }
    default_comparator(a, b)
}

pub(super) fn snippet_down_comparator(a: &SuggestItem, b: &SuggestItem) -> Ordering {
    if a.kind != b.kind {
        if a.kind == SNIPPET_KIND {
            return Ordering::Greater;
        } else if b.kind == SNIPPET_KIND {
            return Ordering::Less;
        }
    }
    default_comparator(a, b)
}

/// `getSuggestionComparator` from `suggest.ts`.
pub fn suggestion_comparator(snippet_sort_order: SnippetSortOrder) -> fn(&SuggestItem, &SuggestItem) -> Ordering {
    match snippet_sort_order {
        SnippetSortOrder::Top => snippet_up_comparator,
        SnippetSortOrder::Bottom => snippet_down_comparator,
        SnippetSortOrder::Inline | SnippetSortOrder::None => default_comparator,
    }
}

/// `quickSelect` from `vs/base/common/arrays.ts`: index of the k-th smallest element.
/// `compare` orders `<` for smaller, `>` for greater.
pub fn quick_select<T, F>(nth: f64, values: &[T], compare: &F) -> usize
where
    T: Copy,
    F: Fn(&T, &T) -> Ordering,
{
    assert!(nth.is_finite() && nth >= 0.0 && nth < values.len() as f64, "invalid index");

    let k = nth.trunc() as usize;
    let mut sorted: Vec<usize> = (0..values.len()).collect();
    sorted.sort_by(|&a, &b| compare(&values[a], &values[b]));
    sorted[k]
}
