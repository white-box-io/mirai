//! Show changes inline: a read-only tab with the file's last commit and its current text merged, removed lines
//! tinted red and added lines tinted green (with marks on the scrollbar), so what an agent changed reads top to
//! bottom in one column. The side-by-side diff and the gutter's quick diff stay as they were.

use std::ops::Range;

use gpui_component::input::{OverviewRulerDecoration, OverviewRulerDecorationCollection, OverviewRulerLane, RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use similar::{ChangeTag, TextDiff};

use super::*;

actions!(editor_pane, [ShowChangesInline]);

/// The merged text and which of its lines were removed or added.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct InlineDiff {
    pub text: String,
    pub removed: Vec<Range<usize>>,
    pub added: Vec<Range<usize>>,
}

/// The tints a diff tab keeps alive while it is open.
pub(crate) struct DiffTints {
    _tints: RangeDecorationCollection,
    _ruler: OverviewRulerDecorationCollection,
}

pub(crate) fn build(old: &str, new: &str) -> InlineDiff {
    let diff = TextDiff::from_lines(old, new);
    let mut merged = InlineDiff { text: String::new(), removed: Vec::new(), added: Vec::new() };
    for change in diff.iter_all_changes() {
        let start = merged.text.len();
        merged.text.push_str(change.value());
        // A last line without a line break would run into the next one.
        if !merged.text.ends_with('\n') {
            merged.text.push('\n');
        }
        let range = start..merged.text.len();
        match change.tag() {
            ChangeTag::Delete => merged.removed.push(range),
            ChangeTag::Insert => merged.added.push(range),
            ChangeTag::Equal => {}
        }
    }
    merged
}

/// The diff tab's name: beside the file, so it reads as that file's changes, never written to disk.
fn tab_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match path.extension() {
        Some(ext) => format!("{stem} (changes).{}", ext.to_string_lossy()),
        None => format!("{stem} (changes)"),
    };
    path.with_file_name(name)
}

impl EditorPane {
    /// "Show changes inline": the active file against its last commit.
    pub(crate) fn show_changes_inline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        let Some(head) = file.git.head.clone() else {
            self.notice = Some("No committed version of this file to compare with (not in git, or not committed yet).".to_string());
            cx.notify();
            return;
        };
        let current = file.editor.read(cx).value().to_string();
        let path = file.path.clone();
        let diff = build(&head, &current);
        if diff.added.is_empty() && diff.removed.is_empty() {
            self.notice = Some("No changes since the last commit.".to_string());
            cx.notify();
            return;
        }
        let open_ids: Vec<EntityId> = self.files.iter().map(|file| file.editor.entity_id()).collect();
        self.inline_diffs.retain(|id, _| open_ids.contains(id));
        self.open_text(tab_path(&path), diff.text.clone(), language::name_for(&path), window, cx);
        let Some(tab) = self.files.last() else { return };
        let theme = cx.theme().clone();
        let lines = diff.removed.iter().map(|range| (range.clone(), theme.danger)).chain(diff.added.iter().map(|range| (range.clone(), theme.success)));
        let (tints, ruler): (Vec<RangeDecoration>, Vec<OverviewRulerDecoration>) = lines
            .map(|(range, color)| {
                (RangeDecoration::new(range.clone()).with_style(RangeDecorationStyle::Fill).with_color(color.opacity(0.16)), OverviewRulerDecoration::new(range).with_lane(OverviewRulerLane::Full).with_color(color))
            })
            .unzip();
        let editor = tab.editor.clone();
        let tints = editor.update(cx, |state, cx| state.create_range_decorations_collection(tints, cx));
        let ruler = editor.update(cx, |state, cx| state.create_overview_ruler_decorations_collection(ruler, cx));
        self.inline_diffs.insert(editor.entity_id(), DiffTints { _tints: tints, _ruler: ruler });
        if let Some(first) = diff.removed.first().into_iter().chain(diff.added.first()).map(|range| range.start).min() {
            editor.update(cx, |state, cx| state.set_selected_range(first..first, cx));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn removed_and_added_lines_sit_in_order() {
        let diff = build("a\nb\nc\n", "a\nB\nc\nd");
        assert_eq!(diff.text, "a\nb\nB\nc\nd\n");
        assert_eq!(&diff.text[diff.added[1].clone()], "d\n");
        assert_eq!(&diff.text[diff.removed[0].clone()], "b\n");
        assert_eq!(&diff.text[diff.added[0].clone()], "B\n");
        assert_eq!(build("x\n", "x\n").added.len(), 0);
        assert_eq!(tab_path(Path::new("src/index.php")), Path::new("src/index (changes).php"));
    }
}
