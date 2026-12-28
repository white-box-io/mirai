//! The changes a rename would make, as per-file changed lines, and the dialog body that shows them.

use crate::text_edits::{FileEdit, apply_text_edits};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const MAX_PREVIEW_LINES: usize = 50;

pub struct PreviewFile {
    pub path: PathBuf,
    /// (1-based line number, text before, text after)
    pub lines: Vec<(usize, String, String)>,
}

/// The lines each file's edits change. A file missing from `texts` is shown as empty text.
pub fn build_preview(files: &[FileEdit], texts: &HashMap<PathBuf, String>) -> Vec<PreviewFile> {
    files
        .iter()
        .map(|file| {
            let before = texts.get(&file.path).map(String::as_str).unwrap_or_default();
            let after = apply_text_edits(before, &file.edits);
            PreviewFile { path: file.path.clone(), lines: changed_lines(before, &after) }
        })
        .filter(|file| !file.lines.is_empty())
        .collect()
}

fn changed_lines(before: &str, after: &str) -> Vec<(usize, String, String)> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let prefix = old.iter().zip(&new).take_while(|(first, second)| first == second).count();
    let suffix = old[prefix..].iter().rev().zip(new[prefix..].iter().rev()).take_while(|(first, second)| first == second).count();
    let old_middle = &old[prefix..old.len() - suffix];
    let new_middle = &new[prefix..new.len() - suffix];
    (0..old_middle.len().max(new_middle.len()))
        .map(|index| (prefix + index + 1, old_middle.get(index).copied().unwrap_or_default(), new_middle.get(index).copied().unwrap_or_default()))
        .filter(|(_, old_line, new_line)| old_line != new_line)
        .map(|(number, old_line, new_line)| (number, old_line.trim().to_string(), new_line.trim().to_string()))
        .collect()
}

/// Keeps at most `max_lines` changed lines in total; returns the rest as a count.
pub fn limit_lines(files: Vec<PreviewFile>, max_lines: usize) -> (Vec<PreviewFile>, usize) {
    let mut room = max_lines;
    let mut hidden = 0;
    let mut kept = Vec::new();
    for mut file in files {
        let total = file.lines.len();
        file.lines.truncate(room);
        room -= file.lines.len();
        hidden += total - file.lines.len();
        if !file.lines.is_empty() {
            kept.push(file);
        }
    }
    (kept, hidden)
}

pub fn preview_body(files: &[PreviewFile], hidden: usize, root: &Path, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let mono = theme.mono_font_family.clone();
    let mut body = v_flex().id("rename-preview").gap_3().max_h(px(400.)).overflow_y_scroll();
    for file in files {
        let name = file.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let relative = file.path.strip_prefix(root).unwrap_or(&file.path).to_string_lossy().into_owned();
        let mut block = v_flex().gap_1().child(
            div().flex().gap_2().items_baseline().child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(name)).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(relative)),
        );
        for (number, old_line, new_line) in &file.lines {
            block = block.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(mono.clone()).child(format!("Ln {number}: {old_line} \u{2192} {new_line}")));
        }
        body = body.child(block);
    }
    if hidden > 0 {
        body = body.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("\u{2026}and {hidden} more")));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::{Position, Range, TextEdit};

    fn edit(line: u32, start: u32, end: u32, new_text: &str) -> TextEdit {
        TextEdit { range: Range::new(Position::new(line, start), Position::new(line, end)), new_text: new_text.to_string() }
    }

    fn preview_of(text: &str, edits: Vec<TextEdit>) -> Vec<PreviewFile> {
        let path = PathBuf::from("a.rs");
        let texts = HashMap::from([(path.clone(), text.to_string())]);
        build_preview(&[FileEdit { path, edits }], &texts)
    }

    #[::core::prelude::v1::test]
    fn only_changed_lines_are_listed() {
        let files = preview_of("let foo = 1;\nkeep\nfoo();\n", vec![edit(0, 4, 7, "bar"), edit(2, 0, 3, "bar")]);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].lines, vec![(1, "let foo = 1;".to_string(), "let bar = 1;".to_string()), (3, "foo();".to_string(), "bar();".to_string())]);
    }

    #[::core::prelude::v1::test]
    fn a_file_with_no_visible_change_is_dropped() {
        assert!(preview_of("same\n", vec![edit(0, 0, 4, "same")]).is_empty());
    }

    #[::core::prelude::v1::test]
    fn a_missing_text_shows_the_inserted_lines() {
        let files = build_preview(&[FileEdit { path: PathBuf::from("x"), edits: vec![edit(0, 0, 0, "hi")] }], &HashMap::new());
        assert_eq!(files[0].lines, vec![(1, String::new(), "hi".to_string())]);
    }

    #[::core::prelude::v1::test]
    fn limiting_keeps_the_first_lines_and_counts_the_rest() {
        let file = |count: usize| PreviewFile { path: PathBuf::from("f"), lines: (1..=count).map(|number| (number, "a".to_string(), "b".to_string())).collect() };
        let (kept, hidden) = limit_lines(vec![file(3), file(4), file(2)], 5);
        assert_eq!(kept.iter().map(|file| file.lines.len()).collect::<Vec<_>>(), vec![3, 2]);
        assert_eq!(hidden, 4);
    }
}
