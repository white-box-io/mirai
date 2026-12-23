//! VS Code's `editor.detectIndentation`: a file opened with tabs keeps tabs, and one indented by 2 spaces keeps 2,
//! whatever the tab size setting says. Guessed from how the indent changes between lines, like VS Code's
//! guessIndentation; a file with too little indentation to tell keeps the setting.

const LINES_LOOKED_AT: usize = 2000;
/// Fewer indented lines than this tell nothing.
const MIN_EVIDENCE: usize = 2;

/// The file's own indentation: (indent size, tabs). None when the file does not say.
pub(crate) fn detect(text: &str) -> Option<(usize, bool)> {
    let (mut tab_lines, mut space_lines) = (0usize, 0usize);
    let mut steps = [0usize; 9];
    let mut previous_spaces = 0usize;
    for line in text.lines().take(LINES_LOOKED_AT) {
        let trimmed = line.trim_start_matches([' ', '\t']);
        // Blank lines and block comment middles (" * text") say nothing.
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let indent = &line[..line.len() - trimmed.len()];
        if indent.starts_with('\t') {
            tab_lines += 1;
            continue;
        }
        let spaces = indent.len();
        if spaces > 0 {
            space_lines += 1;
        }
        let step = spaces.abs_diff(previous_spaces);
        if (2..=8).contains(&step) {
            steps[step] += 1;
        }
        previous_spaces = spaces;
    }
    if tab_lines >= MIN_EVIDENCE && tab_lines > space_lines {
        return Some((4, true));
    }
    if space_lines < MIN_EVIDENCE {
        return None;
    }
    // A 4-space file also has 8-space steps; count them for 4, and 4-space steps for 2 only when nothing else fits.
    let score = |size: usize| match size {
        2 => steps[2] * 2 + steps[6],
        4 => steps[4] * 2 + steps[8],
        8 => steps[8] * 2,
        other => steps[other] * 2,
    };
    [4, 2, 8, 3].into_iter().max_by_key(|&size| (score(size), size == 4)).filter(|&size| score(size) > 0).map(|size| (size, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn guesses_tabs_and_space_sizes() {
        assert_eq!(detect("a {\n\tb;\n\tc {\n\t\td;\n\t}\n}"), Some((4, true)));
        assert_eq!(detect("a {\n  b;\n  c {\n    d;\n  }\n}"), Some((2, false)));
        assert_eq!(detect("a {\n    b;\n    c {\n        d;\n    }\n}"), Some((4, false)));
        assert_eq!(detect("one line"), None);
        assert_eq!(detect("/**\n * doc\n */\nfn a() {\n    b();\n    c();\n}"), Some((4, false)));
    }
}
