use super::*;
use crate::word_distance::NONE;

fn suggest_item(label: &str, overwrite_before: usize) -> SuggestItem {
    SuggestItem::new(label, overwrite_before)
}

fn build_model(items: Vec<SuggestItem>, column: usize, line_context: LineContext, snippet_sort_order: SnippetSortOrder) -> CompletionModel {
    CompletionModel::new(items, column, line_context, &NONE, true, snippet_sort_order, None)
}

fn labels(scored: &[ScoredItem]) -> Vec<&str> {
    scored.iter().map(|scored| scored.item.label.as_str()).collect()
}

fn setup_model() -> CompletionModel {
    build_model(
        // `createSuggestItem` defaults the position to column 1, so this item starts at -1.
        vec![suggest_item("foo", 3), suggest_item("Foo", 3), suggest_item("foo", 2).at(1, 1)],
        1,
        LineContext::new("foo", 0),
        SnippetSortOrder::Bottom,
    )
}

#[test]
fn filtering_cached() {
    let mut model = setup_model();

    // repeated reads keep the cached state
    let _ = model.items();
    assert_eq!(model.refilter_count(), 1);
    let _ = model.items();
    assert_eq!(model.refilter_count(), 1);
    // still the same context, no refilter
    model.set_line_context(LineContext::new("foo", 0));
    let _ = model.items();
    assert_eq!(model.refilter_count(), 1);
    // different context, refilter (incremental)
    model.set_line_context(LineContext::new("foo1", 1));
    let _ = model.items();
    assert_eq!(model.refilter_count(), 2);
}

#[test]
fn complete_incomplete() {
    let mut model = setup_model();
    assert_eq!(model.incomplete_provider().len(), 0);

    let mut incomplete = build_model(
        vec![suggest_item("foo", 3).with_incomplete(true), suggest_item("foo", 2)],
        1,
        LineContext::new("foo", 0),
        SnippetSortOrder::Bottom,
    );
    assert_eq!(incomplete.incomplete_provider().len(), 1);
}

#[test]
fn fuzzy_matching_of_snippets_stopped_working_with_inline_snippet_suggestions_49895() {
    let at_two = |label: &str, incomplete: bool| suggest_item(label, 1).at(1, 2).with_incomplete(incomplete);
    let items = vec![
        at_two("foobar1", false),
        at_two("foobar2", false),
        at_two("foobar3", false),
        at_two("foobar4", false),
        at_two("foobar5", false),
        at_two("foofoo1", true),
    ];
    let mut model = build_model(items, 2, LineContext::new("f", 0), SnippetSortOrder::Bottom);
    assert_eq!(model.incomplete_provider().len(), 1);
    assert_eq!(model.items().len(), 6);
}

#[test]
fn proper_current_word_when_length_zero_16380() {
    let mut model = build_model(
        vec![
            suggest_item("    </div", 4),
            suggest_item("a", 0),
            suggest_item("p", 0),
            suggest_item("    </tag", 4),
            suggest_item("    XYZ", 4),
        ],
        1,
        LineContext::new("   <", 0),
        SnippetSortOrder::Bottom,
    );

    assert_eq!(labels(model.items()), vec!["    </div", "    </tag", "a", "p"]);
}

#[test]
fn keep_snippet_sorting_with_prefix_top_25495() {
    let mut model = build_model(
        vec![
            suggest_item("Snippet1", 1).with_kind(SNIPPET_KIND),
            suggest_item("tnippet2", 1).with_kind(SNIPPET_KIND),
            suggest_item("semver", 1).with_kind(9),
        ],
        1,
        LineContext::new("s", 0),
        SnippetSortOrder::Top,
    );

    let scored = model.items();
    assert_eq!(labels(scored), vec!["Snippet1", "semver"]);
    assert!(scored[0].score.score < scored[1].score.score);
}

#[test]
fn keep_snippet_sorting_with_prefix_bottom_25495() {
    let mut model = build_model(
        vec![
            suggest_item("snippet1", 1).with_kind(SNIPPET_KIND),
            suggest_item("tnippet2", 1).with_kind(SNIPPET_KIND),
            suggest_item("Semver", 1).with_kind(9),
        ],
        1,
        LineContext::new("s", 0),
        SnippetSortOrder::Bottom,
    );

    let scored = model.items();
    assert_eq!(labels(scored), vec!["Semver", "snippet1"]);
    assert!(scored[0].score.score < scored[1].score.score);
}

#[test]
fn keep_snippet_sorting_with_prefix_inline_25495() {
    let mut model = build_model(
        vec![
            suggest_item("snippet1", 1).with_kind(SNIPPET_KIND),
            suggest_item("tnippet2", 1).with_kind(SNIPPET_KIND),
            suggest_item("Semver", 1),
        ],
        1,
        LineContext::new("s", 0),
        SnippetSortOrder::Inline,
    );

    let scored = model.items();
    assert_eq!(labels(scored), vec!["snippet1", "Semver"]);
    assert!(scored[0].score.score > scored[1].score.score);
}

#[test]
fn filter_text_seems_ignored_in_autocompletion_26874() {
    let item_with_filter = suggest_item("Map - java.util", 1).with_filter_text("Map");
    let item_without_filter = suggest_item("Map - java.util", 1);

    let mut model = build_model(vec![item_with_filter, item_without_filter], 1, LineContext::new("M", 0), SnippetSortOrder::Bottom);
    assert_eq!(model.items().len(), 2);

    model.set_line_context(LineContext::new("Map ", 3));
    assert_eq!(model.items().len(), 1);
}

#[test]
fn vscode_1_12_no_longer_obeys_sort_text_26096() {
    let groups = suggest_item("<- groups", 2).at(1, 3).with_kind(9).with_sort_text("00002").with_filter_text("  groups");
    let source = suggest_item("source", 0).at(1, 3).with_kind(9).with_sort_text("00001").with_filter_text("source");
    let comparator = suggestion_comparator(SnippetSortOrder::Inline);
    let mut items = vec![groups, source];
    items.sort_by(comparator);

    let mut model = build_model(items, 3, LineContext::new("  ", 0), SnippetSortOrder::Bottom);
    assert_eq!(labels(model.items()), vec!["source", "<- groups"]);
}

#[test]
fn completion_item_sorting_broken_when_using_label_details_153026() {
    let item_zzz = suggest_item("ZZZ", 0).with_kind(11);
    let item_aaa = suggest_item("AAA", 0).with_kind(11);
    let item_iii = suggest_item("III", 0).with_kind(11);

    let comparator = suggestion_comparator(SnippetSortOrder::Inline);
    let mut actual = [item_zzz, item_aaa, item_iii];
    actual.sort_by(comparator);

    let sorted_labels: Vec<String> = actual.iter().map(|item| item.label.clone()).collect();
    assert_eq!(sorted_labels, vec!["AAA", "III", "ZZZ"]);
}

#[test]
fn score_only_filtered_items_when_typing_more_score_all_when_typing_less() {
    let mut model = build_model(
        vec![
            suggest_item("console", 0),
            suggest_item("co_new", 0),
            suggest_item("bar", 0),
            suggest_item("car", 0),
            suggest_item("foo", 0),
        ],
        1,
        LineContext::new("", 0),
        SnippetSortOrder::Bottom,
    );

    assert_eq!(model.items().len(), 5);

    model.set_line_context(LineContext::new("c", 1));
    assert_eq!(model.items().len(), 3);

    model.set_line_context(LineContext::new("cn", 2));
    assert_eq!(model.items().len(), 2);

    model.set_line_context(LineContext::new("", 0));
    assert_eq!(model.items().len(), 5);
}

#[test]
fn have_more_relaxed_suggest_matching_algorithm_15419() {
    let mut model = build_model(
        vec![
            suggest_item("result", 0),
            suggest_item("replyToUser", 0),
            suggest_item("randomLolut", 0),
            suggest_item("car", 0),
            suggest_item("foo", 0),
        ],
        1,
        LineContext::new("", 0),
        SnippetSortOrder::Bottom,
    );

    model.set_line_context(LineContext::new("rlut", 4));
    assert_eq!(labels(model.items()), vec!["result", "replyToUser", "randomLolut"]);
}

#[test]
fn emmet_suggestion_not_appearing_at_the_top_in_jsx_files_39518() {
    let mut model = build_model(
        vec![
            suggest_item("from", 0),
            suggest_item("form", 0),
            suggest_item("form:get", 0),
            suggest_item("testForeignMeasure", 0),
            suggest_item("fooRoom", 0),
        ],
        1,
        LineContext::new("", 0),
        SnippetSortOrder::Bottom,
    );

    model.set_line_context(LineContext::new("form", 4));
    let scored = model.items();
    assert_eq!(scored.len(), 5);
    assert_eq!(&labels(scored)[..3], &["form", "form:get", "from"]);
}

#[test]
fn stats_report_the_85th_percentile_label_length() {
    let mut model = build_model(
        vec![suggest_item("a", 0), suggest_item("bb", 0), suggest_item("ccc", 0), suggest_item("dddd", 0)],
        1,
        LineContext::new("", 0),
        SnippetSortOrder::Bottom,
    );
    assert_eq!(model.stats(), CompletionStats { p_label_len: 4 });
}
