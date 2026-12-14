use super::*;

type Scorer = fn(&[char], &[char], usize, &[char], &[char], usize, FuzzyScoreOptions) -> Option<FuzzyScore>;

#[derive(Default)]
struct Opts {
    pattern_pos: usize,
    word_pos: usize,
    first_match_can_be_weak: Option<bool>,
}

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn lower_chars(text: &str) -> Vec<char> {
    text.chars().flat_map(|c| c.to_lowercase()).collect()
}

fn score_with(filter: Scorer, pattern: &str, pattern_pos: usize, word: &str, word_pos: usize, first_match_can_be_weak: bool) -> Option<FuzzyScore> {
    filter(
        &chars(pattern),
        &lower_chars(pattern),
        pattern_pos,
        &chars(word),
        &lower_chars(word),
        word_pos,
        FuzzyScoreOptions { first_match_can_be_weak, boost_full_match: true },
    )
}

// `word.substring(start, end)` swaps reversed bounds; match offsets can land one before the cursor.
fn substring(word: &[char], start: usize, end: usize) -> Vec<char> {
    let start = start.min(word.len());
    let end = end.min(word.len());
    let (start, end) = if start > end { (end, start) } else { (start, end) };
    word[start..end].to_vec()
}

fn decorate(word: &[char], matches: &[Match]) -> String {
    let mut actual = String::new();
    let mut pos = 0;
    for m in matches {
        actual.extend(substring(word, pos, m.start));
        let start = m.start.min(word.len());
        let end = m.end.min(word.len());
        for c in &word[start..end] {
            actual.push('^');
            actual.push(*c);
        }
        pos = m.end;
    }
    actual.extend(substring(word, pos, word.len()));
    actual
}

fn assert_matches_with(pattern: &str, word: &str, decorated: Option<&str>, filter: Scorer, opts: Opts) {
    let first_match_can_be_weak = opts.first_match_can_be_weak.unwrap_or(false);
    let r = score_with(filter, pattern, opts.pattern_pos, word, opts.word_pos, first_match_can_be_weak);
    assert_eq!(r.is_some(), decorated.is_some(), "{pattern:?} {word:?}");
    if let Some(r) = r {
        let matches = create_matches(Some(&r));
        assert_eq!(decorate(&chars(word), &matches), decorated.unwrap(), "{pattern:?} {word:?}");
    }
}

fn assert_matches(pattern: &str, word: &str, decorated: Option<&str>, filter: Scorer) {
    assert_matches_with(pattern, word, decorated, filter, Opts::default());
}

fn assert_top_score(pattern: &str, expected: usize, words: &[&str]) {
    let mut top_score = -100.0 * 10.0;
    let mut top_idx = 0;
    for (i, word) in words.iter().enumerate() {
        if let Some(m) = score_with(fuzzy_score, pattern, 0, word, 0, false)
            && m.score > top_score
        {
            top_score = m.score;
            top_idx = i;
        }
    }
    assert_eq!(top_idx, expected, "{pattern} -> actual={} <> expected={}", words[top_idx], words[expected]);
}

fn graceful(pattern: &[char], low_pattern: &[char], pattern_pos: usize, word: &[char], low_word: &[char], word_pos: usize, _options: FuzzyScoreOptions) -> Option<FuzzyScore> {
    fuzzy_score_graceful(pattern, low_pattern, pattern_pos, word, low_word, word_pos)
}

fn graceful_aggressive(pattern: &[char], low_pattern: &[char], pattern_pos: usize, word: &[char], low_word: &[char], word_pos: usize, _options: FuzzyScoreOptions) -> Option<FuzzyScore> {
    fuzzy_score_graceful_aggressive(pattern, low_pattern, pattern_pos, word, low_word, word_pos)
}

fn any_score_scorer(pattern: &[char], low_pattern: &[char], pattern_pos: usize, word: &[char], low_word: &[char], word_pos: usize, _options: FuzzyScoreOptions) -> Option<FuzzyScore> {
    Some(any_score(pattern, low_pattern, pattern_pos, word, low_word, word_pos))
}

#[test]
fn fuzzy_score_23215() {
    assert_matches("tit", "win.tit", Some("win.^t^i^t"), fuzzy_score);
    assert_matches("title", "win.title", Some("win.^t^i^t^l^e"), fuzzy_score);
    assert_matches("WordCla", "WordCharacterClassifier", Some("^W^o^r^dCharacter^C^l^assifier"), fuzzy_score);
    assert_matches("WordCCla", "WordCharacterClassifier", Some("^W^o^r^d^Character^C^l^assifier"), fuzzy_score);
}

#[test]
fn fuzzy_score_23332() {
    assert_matches("dete", "\"editor.quickSuggestionsDelay\"", None, fuzzy_score);
}

#[test]
fn fuzzy_score_23190() {
    assert_matches("c:\\do", "& 'C:\\Documents and Settings'", Some("& '^C^:^\\^D^ocuments and Settings'"), fuzzy_score);
    assert_matches("c:\\do", "& 'c:\\Documents and Settings'", Some("& '^c^:^\\^D^ocuments and Settings'"), fuzzy_score);
}

#[test]
fn fuzzy_score_23581() {
    assert_matches("close", "css.lint.importStatement", Some("^css.^lint.imp^ort^Stat^ement"), fuzzy_score);
    assert_matches("close", "css.colorDecorators.enable", Some("^css.co^l^orDecorator^s.^enable"), fuzzy_score);
    assert_matches("close", "workbench.quickOpen.closeOnFocusOut", Some("workbench.quickOpen.^c^l^o^s^eOnFocusOut"), fuzzy_score);
}

#[test]
fn fuzzy_score_23458() {
    assert_matches("highlight", "editorHoverHighlight", Some("editorHover^H^i^g^h^l^i^g^h^t"), fuzzy_score);
    assert_matches("hhighlight", "editorHoverHighlight", Some("editor^Hover^H^i^g^h^l^i^g^h^t"), fuzzy_score);
    assert_matches("dhhighlight", "editorHoverHighlight", None, fuzzy_score);
}

#[test]
fn fuzzy_score_23746() {
    assert_matches("-moz", "-moz-foo", Some("^-^m^o^z-foo"), fuzzy_score);
    assert_matches("moz", "-moz-foo", Some("-^m^o^z-foo"), fuzzy_score);
    assert_matches("moz", "-moz-animation", Some("-^m^o^z-animation"), fuzzy_score);
    assert_matches("moza", "-moz-animation", Some("-^m^o^z-^animation"), fuzzy_score);
}

#[test]
fn fuzzy_score_basic() {
    assert_matches("ab", "abA", Some("^a^bA"), fuzzy_score);
    assert_matches("ccm", "cacmelCase", Some("^ca^c^melCase"), fuzzy_score);
    assert_matches("bti", "the_black_knight", None, fuzzy_score);
    assert_matches("ccm", "camelCase", None, fuzzy_score);
    assert_matches("cmcm", "camelCase", None, fuzzy_score);
    assert_matches("BK", "the_black_knight", Some("the_^black_^knight"), fuzzy_score);
    assert_matches("KeyboardLayout=", "KeyboardLayout", None, fuzzy_score);
    assert_matches("LLL", "SVisualLoggerLogsList", Some("SVisual^Logger^Logs^List"), fuzzy_score);
    assert_matches("LLLL", "SVilLoLosLi", None, fuzzy_score);
    assert_matches("LLLL", "SVisualLoggerLogsList", None, fuzzy_score);
    assert_matches("TEdit", "TextEdit", Some("^Text^E^d^i^t"), fuzzy_score);
    assert_matches("TEdit", "TextEditor", Some("^Text^E^d^i^tor"), fuzzy_score);
    assert_matches("TEdit", "Textedit", Some("^Text^e^d^i^t"), fuzzy_score);
    assert_matches("TEdit", "text_edit", Some("^text_^e^d^i^t"), fuzzy_score);
    assert_matches("TEditDit", "TextEditorDecorationType", Some("^Text^E^d^i^tor^Decorat^ion^Type"), fuzzy_score);
    assert_matches("TEdit", "TextEditorDecorationType", Some("^Text^E^d^i^torDecorationType"), fuzzy_score);
    assert_matches("Tedit", "TextEdit", Some("^Text^E^d^i^t"), fuzzy_score);
    assert_matches("ba", "?AB?", None, fuzzy_score);
    assert_matches("bkn", "the_black_knight", Some("the_^black_^k^night"), fuzzy_score);
    assert_matches("bt", "the_black_knight", Some("the_^black_knigh^t"), fuzzy_score);
    assert_matches("ccm", "camelCasecm", Some("^camel^Casec^m"), fuzzy_score);
    assert_matches("fdm", "findModel", Some("^fin^d^Model"), fuzzy_score);
    assert_matches("fob", "foobar", Some("^f^oo^bar"), fuzzy_score);
    assert_matches("fobz", "foobar", None, fuzzy_score);
    assert_matches("foobar", "foobar", Some("^f^o^o^b^a^r"), fuzzy_score);
    assert_matches("form", "editor.formatOnSave", Some("editor.^f^o^r^matOnSave"), fuzzy_score);
    assert_matches("g p", "Git: Pull", Some("^Git:^ ^Pull"), fuzzy_score);
    assert_matches("g p", "Git: Pull", Some("^Git:^ ^Pull"), fuzzy_score);
    assert_matches("gip", "Git: Pull", Some("^G^it: ^Pull"), fuzzy_score);
    assert_matches("gip", "Git: Pull", Some("^G^it: ^Pull"), fuzzy_score);
    assert_matches("gp", "Git: Pull", Some("^Git: ^Pull"), fuzzy_score);
    assert_matches("gp", "Git_Git_Pull", Some("^Git_Git_^Pull"), fuzzy_score);
    assert_matches("is", "ImportStatement", Some("^Import^Statement"), fuzzy_score);
    assert_matches("is", "isValid", Some("^i^sValid"), fuzzy_score);
    assert_matches("lowrd", "lowWord", Some("^l^o^wWo^r^d"), fuzzy_score);
    assert_matches("myvable", "myvariable", Some("^m^y^v^aria^b^l^e"), fuzzy_score);
    assert_matches("no", "", None, fuzzy_score);
    assert_matches("no", "match", None, fuzzy_score);
    assert_matches("ob", "foobar", None, fuzzy_score);
    assert_matches("sl", "SVisualLoggerLogsList", Some("^SVisual^LoggerLogsList"), fuzzy_score);
    assert_matches("sllll", "SVisualLoggerLogsList", Some("^SVisua^l^Logger^Logs^List"), fuzzy_score);
    assert_matches("Three", "HTMLHRElement", None, fuzzy_score);
    assert_matches("Three", "Three", Some("^T^h^r^e^e"), fuzzy_score);
    assert_matches("fo", "barfoo", None, fuzzy_score);
    assert_matches("fo", "bar_foo", Some("bar_^f^oo"), fuzzy_score);
    assert_matches("fo", "bar_Foo", Some("bar_^F^oo"), fuzzy_score);
    assert_matches("fo", "bar foo", Some("bar ^f^oo"), fuzzy_score);
    assert_matches("fo", "bar.foo", Some("bar.^f^oo"), fuzzy_score);
    assert_matches("fo", "bar/foo", Some("bar/^f^oo"), fuzzy_score);
    assert_matches("fo", "bar\\foo", Some("bar\\^f^oo"), fuzzy_score);
}

#[test]
fn fuzzy_score_first_match_can_be_weak() {
    let weak = || Opts { first_match_can_be_weak: Some(true), ..Opts::default() };
    assert_matches_with("Three", "HTMLHRElement", Some("H^TML^H^R^El^ement"), fuzzy_score, weak());
    assert_matches_with("tor", "constructor", Some("construc^t^o^r"), fuzzy_score, weak());
    assert_matches_with("ur", "constructor", Some("constr^ucto^r"), fuzzy_score, weak());
    assert_top_score("tor", 2, &["constructor", "Thor", "cTor"]);
}

#[test]
fn fuzzy_score_many_matches() {
    let word = "a".repeat(300);
    assert_matches("aaaaaa", &word, Some(&format!("^a^a^a^a^a^a{}", "a".repeat(294))), fuzzy_score);
}

#[test]
fn fuzzy_score_no_freeze_fjfj_to_jfjf() {
    assert_matches("jfjfj", "fjfjfjfjfjfjfjfjfjfjfj", None, fuzzy_score);
    assert_matches("jfjfjfjfjfjfjfjfjfj", "fjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfj", None, fuzzy_score);
    assert_matches(
        "jfjfjfjfjfjfjfjfjfjjfjfjfjfjfjfjfjfjfjjfjfjfjfjfjfjfjfjfjjfjfjfjfjfjfjfjfjfjjfjfjfjfjfjfjfjfjfjjfjfjfjfjfjfjfjfjfj",
        "fjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfj",
        None,
        fuzzy_score,
    );
    assert_matches(
        "jfjfjfjfjfjfjfjfjfj",
        "fJfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfj",
        Some("f^J^f^j^f^j^f^j^f^j^f^j^f^j^f^j^f^j^f^jfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfj"),
        fuzzy_score,
    );
    assert_matches_with(
        "jfjfjfjfjfjfjfjfjfj",
        "fjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfj",
        Some("f^j^f^j^f^j^f^j^f^j^f^j^f^j^f^j^f^j^f^jfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfjfj"),
        fuzzy_score,
        Opts { first_match_can_be_weak: Some(true), ..Opts::default() },
    );
}

#[test]
fn fuzzy_score_issue_26423() {
    assert_matches("baba", "abababab", None, fuzzy_score);
    assert_matches("fsfsfs", "dsafdsafdsafdsafdsafdsafdsafasdfdsa", None, fuzzy_score);
    assert_matches(
        "fsfsfsfsfsfsfsf",
        "dsafdsafdsafdsafdsafdsafdsafasdfdsafdsafdsafdsafdsfdsafdsfdfdfasdnfdsajfndsjnafjndsajlknfdsa",
        None,
        fuzzy_score,
    );
}

#[test]
fn fuzzy_score_haxe_metadata_26995() {
    assert_matches("f", ":Foo", Some(":^Foo"), fuzzy_score);
    assert_matches("f", ":foo", Some(":^foo"), fuzzy_score);
}

#[test]
fn separator_only_match_should_not_be_weak_79558() {
    assert_matches(".", "foo.bar", Some("foo^.bar"), fuzzy_score);
}

#[test]
fn cannot_set_property_1_of_undefined_26511() {
    let word = "a".repeat(122);
    let pattern = "a".repeat(119);
    let _ = score_with(fuzzy_score, &pattern, 0, &word, 0, false);
}

#[test]
fn sort_text_26096() {
    let at2 = || Opts { pattern_pos: 2, ..Opts::default() };
    let at1 = || Opts { pattern_pos: 1, ..Opts::default() };
    assert_matches_with("  ", "  group", None, fuzzy_score, at2());
    assert_matches_with("  g", "  group", Some("  ^group"), fuzzy_score, at2());
    assert_matches("g", "  group", Some("  ^group"), fuzzy_score);
    assert_matches("g g", "  groupGroup", None, fuzzy_score);
    assert_matches("g g", "  group Group", Some("  ^group^ ^Group"), fuzzy_score);
    assert_matches_with(" g g", "  group Group", Some("  ^group^ ^Group"), fuzzy_score, at1());
    assert_matches("zz", "zzGroup", Some("^z^zGroup"), fuzzy_score);
    assert_matches("zzg", "zzGroup", Some("^z^z^Group"), fuzzy_score);
    assert_matches("g", "zzGroup", Some("zz^Group"), fuzzy_score);
}

#[test]
fn pattern_pos_79815() {
    let at1 = || Opts { pattern_pos: 1, ..Opts::default() };
    let at2 = || Opts { pattern_pos: 2, ..Opts::default() };
    assert_matches("p", "prop", Some("^prop"), fuzzy_score);
    assert_matches_with(":p", "prop", Some("^prop"), fuzzy_score, at1());
    assert_matches_with(":p", "prop", None, fuzzy_score, at2());
    assert_matches_with(":p", "proP", Some("pro^P"), fuzzy_score, Opts { pattern_pos: 1, word_pos: 1, ..Opts::default() });
    assert_matches_with(":p", "aprop", Some("a^prop"), fuzzy_score, Opts { pattern_pos: 1, first_match_can_be_weak: Some(true), ..Opts::default() });
    assert_matches_with(":p", "aprop", None, fuzzy_score, Opts { pattern_pos: 1, first_match_can_be_weak: Some(false), ..Opts::default() });
}

#[test]
fn top_score_fuzzy_score() {
    assert_top_score("cons", 2, &["ArrayBufferConstructor", "Console", "console"]);
    assert_top_score("Foo", 1, &["foo", "Foo", "foo"]);
    assert_top_score("onMess", 1, &["onmessage", "onMessage", "onThisMegaEscape"]);
    assert_top_score("CC", 1, &["camelCase", "CamelCase"]);
    assert_top_score("cC", 0, &["camelCase", "CamelCase"]);
    assert_top_score("p", 4, &["parse", "posix", "pafdsa", "path", "p"]);
    assert_top_score("pa", 0, &["parse", "pafdsa", "path"]);
    assert_top_score("log", 3, &["HTMLOptGroupElement", "ScrollLogicalPosition", "SVGFEMorphologyElement", "log", "logger"]);
    assert_top_score("e", 2, &["AbstractWorker", "ActiveXObject", "else"]);
    assert_top_score("workbench.sideb", 1, &["workbench.editor.defaultSideBySideLayout", "workbench.sideBar.location"]);
    assert_top_score(
        "editor.r",
        2,
        &["diffEditor.renderSideBySide", "editor.overviewRulerlanes", "editor.renderControlCharacter", "editor.renderWhitespace"],
    );
    assert_top_score("-mo", 1, &["-ms-ime-mode", "-moz-columns"]);
    assert_top_score("convertModelPosition", 0, &["convertModelPositionToViewPosition", "convertViewToModelPosition"]);
    assert_top_score("is", 0, &["isValidViewletId", "import statement"]);
    assert_top_score("title", 1, &["files.trimTrailingWhitespace", "window.title"]);
    assert_top_score("const", 1, &["constructor", "const", "cuOnstrul"]);
}

#[test]
fn unexpected_suggestion_scoring_28791() {
    assert_top_score("_lines", 1, &["_lineStarts", "_lines"]);
    assert_top_score("_lines", 1, &["_lineS", "_lines"]);
    assert_top_score("_lineS", 0, &["_lineS", "_lines"]);
}

#[test]
fn html_closing_tag_38880() {
    let at0 = || Opts { pattern_pos: 0, ..Opts::default() };
    let at2 = || Opts { pattern_pos: 2, ..Opts::default() };
    let at1 = || Opts { pattern_pos: 1, ..Opts::default() };
    assert_matches_with("\t\t<", "\t\t</body>", Some("^\t^\t^</body>"), fuzzy_score, at0());
    assert_matches_with("\t\t<", "\t\t</body>", Some("\t\t^</body>"), fuzzy_score, at2());
    assert_matches_with("\t<", "\t</body>", Some("\t^</body>"), fuzzy_score, at1());
}

#[test]
fn graceful_permutations() {
    assert_matches("rlut", "result", None, fuzzy_score);
    assert_matches("rlut", "result", Some("^res^u^l^t"), graceful);

    assert_matches("cno", "console", Some("^co^ns^ole"), fuzzy_score);
    assert_matches("cno", "console", Some("^co^ns^ole"), graceful);
    assert_matches("cno", "console", Some("^c^o^nsole"), graceful_aggressive);
    assert_matches("cno", "co_new", Some("^c^o_^new"), graceful);
    assert_matches("cno", "co_new", Some("^c^o_^new"), graceful_aggressive);
}

#[test]
fn list_highlight_66923() {
    assert_matches("foo", "barbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_foo", Some("barbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_^f^o^o"), fuzzy_score);
}

#[test]
fn autocompletion_truncated_74133() {
    assert_matches(
        "foo",
        "ffffffffffffffffffffffffffffbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_foo",
        Some("ffffffffffffffffffffffffffffbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_^f^o^o"),
        fuzzy_score,
    );
    assert_matches(
        "Aoo",
        "Affffffffffffffffffffffffffffbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_foo",
        Some("^Affffffffffffffffffffffffffffbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_f^o^o"),
        fuzzy_score,
    );
    assert_matches(
        "foo",
        "Gffffffffffffffffffffffffffffbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbarbar_foo",
        None,
        fuzzy_score,
    );
}

#[test]
fn go_to_symbol_84787() {
    let match_ = fuzzy_score(
        &chars(":get"),
        &lower_chars(":get"),
        1,
        &chars("get"),
        &lower_chars("get"),
        0,
        FuzzyScoreOptions { first_match_can_be_weak: true, boost_full_match: true },
    );
    assert!(match_.is_some());
}

#[test]
fn wrong_highlight_after_emoji_113404() {
    assert_matches("di", "\u{2728}div classname=\"\"></div>", Some("\u{2728}^d^iv classname=\"\"></div>"), fuzzy_score);
    assert_matches("di", "adiv classname=\"\"></div>", Some("adiv classname=\"\"></^d^iv>"), fuzzy_score);
}

#[test]
fn suggestion_not_highlighted_85826() {
    assert_matches("SemanticTokens", "SemanticTokensEdits", Some("^S^e^m^a^n^t^i^c^T^o^k^e^n^sEdits"), fuzzy_score);
    assert_matches("SemanticTokens", "SemanticTokensEdits", Some("^S^e^m^a^n^t^i^c^T^o^k^e^n^sEdits"), graceful_aggressive);
}

#[test]
fn intellisense_in_front_of_cursor_115250() {
    assert_matches("lo", "log", Some("^l^og"), fuzzy_score);
    assert_matches(".lo", "log", Some("^l^og"), any_score_scorer);
    assert_matches(".", "log", Some("log"), any_score_scorer);
}

#[test]
fn any_score_does_not_require_strong_first_match() {
    assert_matches("bar", "foobAr", Some("foo^b^A^r"), any_score_scorer);
    assert_matches("bar", "foobar", Some("foo^b^a^r"), any_score_scorer);
}

#[test]
fn configurable_full_match_boost() {
    let boost = |word: &str, word_prefix_len: usize, boost_full_match: bool| {
        fuzzy_score(
            &chars("create"),
            &chars("create"),
            0,
            &chars(word),
            &lower_chars(word),
            word_prefix_len,
            FuzzyScoreOptions { boost_full_match, first_match_can_be_weak: true },
        )
        .map(|s| s.score)
    };
    let a = "createModelServices";
    let b = "create";

    let a_boost = boost(a, 0, true).unwrap();
    let b_boost = boost(b, 0, true).unwrap();
    assert!(a_boost < b_boost);

    let word_prefix = "$(symbol-function) ";
    let a_boost = boost(&format!("{word_prefix}{a}"), word_prefix.chars().count(), true).unwrap();
    let b_boost = boost(&format!("{word_prefix}{b}"), word_prefix.chars().count(), true).unwrap();
    assert!(a_boost < b_boost);

    let a_score = boost(a, 0, false).unwrap();
    let b_score = boost(b, 0, false).unwrap();
    assert_eq!(a_score, b_score);
}

#[test]
fn whole_word_match_147423() {
    assert_matches("i", "machine/{id}", Some("machine/{^id}"), fuzzy_score);
    assert_matches("ok", "obobobf{ok}/user", Some("^obobobf{o^k}/user"), fuzzy_score);
}
