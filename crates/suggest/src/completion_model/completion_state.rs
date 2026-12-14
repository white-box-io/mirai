use super::*;

impl CompletionModel {
    pub fn new(
        items: Vec<SuggestItem>,
        column: usize,
        line_context: LineContext,
        word_distance: &'static dyn WordDistance,
        filter_graceful: bool,
        snippet_sort_order: SnippetSortOrder,
        fuzzy_score_options: Option<FuzzyScoreOptions>,
    ) -> Self {
        Self {
            items,
            column,
            word_distance,
            filter_graceful,
            fuzzy_score_options: fuzzy_score_options.unwrap_or(FuzzyScoreOptions::DEFAULT),
            snippet_sort_order,
            line_context,
            refilter_kind: Refilter::All,
            refilters: 0,
            filtered_items: None,
            items_by_provider: BTreeMap::new(),
            incomplete_containers: BTreeMap::new(),
            stats: CompletionStats { p_label_len: 0 },
        }
    }

    pub fn line_context(&self) -> &LineContext {
        &self.line_context
    }

    pub fn set_line_context(&mut self, value: LineContext) {
        if self.line_context.leading_line_content != value.leading_line_content
            || self.line_context.character_count_delta != value.character_count_delta
        {
            self.refilter_kind = if self.line_context.character_count_delta < value.character_count_delta && self.filtered_items.is_some() {
                Refilter::Incr
            } else {
                Refilter::All
            };
            self.line_context = value;
        }
    }

    pub fn items(&mut self) -> &[ScoredItem] {
        self.ensure_cached_state();
        self.filtered_items.as_deref().unwrap_or(&[])
    }

    pub fn items_by_provider(&mut self) -> &BTreeMap<usize, Vec<SuggestItem>> {
        self.ensure_cached_state();
        &self.items_by_provider
    }

    pub fn incomplete_provider(&mut self) -> BTreeSet<usize> {
        self.ensure_cached_state();
        let mut result = BTreeSet::new();
        for (provider, provider_items) in self.items_by_provider.iter() {
            let incomplete = self.incomplete_containers.get(provider).copied().unwrap_or(false);
            if !provider_items.is_empty() && incomplete {
                result.insert(*provider);
            }
        }
        result
    }

    pub fn stats(&mut self) -> CompletionStats {
        self.ensure_cached_state();
        self.stats
    }

    fn ensure_cached_state(&mut self) {
        if self.refilter_kind != Refilter::Nothing {
            self.refilters += 1;
            self.create_cached_state();
        }
    }

    /// Number of times the cached state was rebuilt; JS tests observe this via object identity.
    pub fn refilter_count(&self) -> usize {
        self.refilters
    }

    fn create_cached_state(&mut self) {
        self.items_by_provider = BTreeMap::new();
        self.incomplete_containers = BTreeMap::new();

        let mut label_lengths: Vec<usize> = Vec::new();

        let leading_line_content: Vec<char> = self.line_context.leading_line_content.chars().collect();
        let character_count_delta = self.line_context.character_count_delta;
        // `None` plays JS's "not yet cached": a word length never matches the initial state.
        let mut cached: Option<(Vec<char>, Vec<char>)> = None;

        let source: Vec<SuggestItem> = match &self.filtered_items {
            Some(scored) if self.refilter_kind == Refilter::Incr => scored.iter().map(|scored| scored.item.clone()).collect(),
            _ => self.items.clone(),
        };
        let mut target: Vec<ScoredItem> = Vec::new();

        let score_fn = pick_score_fn(self.filter_graceful, source.len());

        for (i, item) in source.iter().enumerate() {
            if item.is_invalid() {
                continue;
            }

            // JS reads `items[0].container.incomplete`; items of one provider share that container.
            let container = self.incomplete_containers.entry(item.provider_rank).or_insert(false);
            *container |= item.incomplete;
            self.items_by_provider.entry(item.provider_rank).or_default().push(item.clone());

            let overwrite_before = item.position.column as i64 - item.range_start_column;
            let word_len = overwrite_before + character_count_delta - (item.position.column as i64 - self.column as i64);
            if cached.as_ref().is_none_or(|(word, _)| word.len() as i64 != word_len) {
                let word = if word_len == 0 { Vec::new() } else { trailing_chars(&leading_line_content, word_len) };
                let word_low = word.iter().flat_map(|c| c.to_lowercase()).collect();
                cached = Some((word, word_low));
            }
            let (word, word_low) = cached.as_ref().expect("word cache was just filled");

            let label_chars: Vec<char> = item.label.chars().collect();
            let Some(score) = score_item(item, word, word_low, word_len, overwrite_before, score_fn, self.fuzzy_score_options) else {
                continue;
            };

            let distance = self.word_distance.distance(item.position, &WordDistanceItem { label: item.label.clone(), kind: item.kind });
            target.push(ScoredItem { item: item.clone(), score, distance, idx: i, word: word.iter().copied().collect() });

            label_lengths.push(label_chars.len());
        }

        sort_scored_items(&mut target, self.snippet_sort_order);

        self.stats = CompletionStats {
            p_label_len: if label_lengths.is_empty() {
                0
            } else {
                let index = quick_select(label_lengths.len() as f64 - 0.85, &label_lengths, &|a: &usize, b: &usize| a.cmp(b));
                label_lengths[index]
            },
        };
        self.filtered_items = Some(target);
        self.refilter_kind = Refilter::Nothing;
    }
}
