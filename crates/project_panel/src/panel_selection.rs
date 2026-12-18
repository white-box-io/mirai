use super::*;
use std::ops::RangeInclusive;

impl ProjectPanel {
    pub(super) fn activate(&mut self, entry: Entry, cx: &mut Context<Self>) {
        if entry.is_dir {
            if !self.expanded.remove(&entry.path) {
                self.expanded.insert(entry.path);
            }
            self.reload(cx);
        } else {
            cx.emit(ProjectPanelEvent::OpenFile(entry.path));
        }
    }

    pub(super) fn selected_index(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.entries.iter().position(|entry| &entry.path == selected)
    }

    pub(super) fn select_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(index) else { return };
        self.selected = Some(entry.path.clone());
        self.extra_selected.clear();
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.selected_index().map_or(0, |index| index + 1);
        self.select_index(next, cx);
    }

    pub(super) fn select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.selected_index().filter(|index| *index > 0) {
            self.select_index(index - 1, cx);
        }
    }

    pub(super) fn collapse_selected(&mut self, _: &CollapseSelected, _: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected_index() else { return };
        let entry = self.entries[index].clone();
        if entry.is_dir && self.expanded.remove(&entry.path) {
            self.reload(cx);
            cx.notify();
            return;
        }
        let parent_index = entry.path.parent().and_then(|parent| self.entries.iter().position(|candidate| candidate.path == parent));
        if let Some(parent_index) = parent_index {
            self.select_index(parent_index, cx);
        }
    }

    pub(super) fn expand_selected(&mut self, _: &ExpandSelected, _: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected_index() else { return };
        let entry = self.entries[index].clone();
        if !entry.is_dir {
            return;
        }
        if self.expanded.insert(entry.path) {
            self.reload(cx);
            cx.notify();
        } else {
            self.select_index(index + 1, cx);
        }
    }

    pub(super) fn open_selected(&mut self, _: &OpenSelected, _: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected_index() else { return };
        let entry = self.entries[index].clone();
        self.activate(entry, cx);
        cx.notify();
    }

    pub(super) fn rename_selected(&mut self, _: &RenameSelected, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.selected.clone() {
            self.start_rename(path, window, cx);
        }
    }

    pub(super) fn delete_selected(&mut self, _: &DeleteSelected, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.selected.clone() {
            self.confirm_delete(path, window, cx);
        }
    }

    pub(super) fn copy_selected(&mut self, _: &CopySelected, _: &mut Window, cx: &mut Context<Self>) {
        let paths = self.selected_paths();
        if !paths.is_empty() {
            self.remember_paths_for_paste(paths, false, cx);
        }
    }

    pub(super) fn cut_selected(&mut self, _: &CutSelected, _: &mut Window, cx: &mut Context<Self>) {
        let paths = self.selected_paths();
        if !paths.is_empty() {
            self.remember_paths_for_paste(paths, true, cx);
        }
    }

    pub(super) fn is_row_selected(&self, path: &Path) -> bool {
        self.selected.as_deref() == Some(path) || self.extra_selected.iter().any(|extra| extra == path)
    }

    pub(super) fn selected_paths(&self) -> Vec<PathBuf> {
        self.selected.iter().chain(self.extra_selected.iter()).cloned().collect()
    }

    /// Right-click on a row outside the selection: that row alone becomes selected.
    pub(super) fn select_for_context_menu(&mut self, path: PathBuf) {
        if !self.is_row_selected(&path) {
            self.selected = Some(path);
            self.extra_selected.clear();
        }
    }

    /// Plain click, Ctrl+click or Shift+click on a row.
    pub(super) fn select_row_with_modifiers(&mut self, index: usize, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if modifiers.control {
            self.toggle_row_selection(index, window, cx);
        } else if modifiers.shift {
            self.extend_selection_to(index, window, cx);
        } else {
            self.extra_selected.clear();
            self.click_entry(index, window, cx);
        }
    }

    fn toggle_row_selection(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.focus_handle.focus(window, cx);
        if self.is_row_selected(&entry.path) {
            self.remove_from_selection(&entry.path);
        } else if self.selected.is_none() {
            self.selected = Some(entry.path);
        } else {
            self.extra_selected.push(entry.path);
        }
        cx.notify();
    }

    fn remove_from_selection(&mut self, path: &Path) {
        if self.selected.as_deref() == Some(path) {
            self.selected = self.extra_selected.pop();
        } else {
            self.extra_selected.retain(|extra| extra != path);
        }
    }

    fn extend_selection_to(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(clicked) = self.entries.get(index).map(|entry| entry.path.clone()) else { return };
        self.focus_handle.focus(window, cx);
        let Some(anchor_index) = self.selected_index() else {
            self.selected = Some(clicked);
            cx.notify();
            return;
        };
        let range = index_range(anchor_index, index);
        let paths: Vec<PathBuf> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(position, _)| range.contains(position))
            .map(|(_, entry)| entry.path.clone())
            .filter(|path| self.selected.as_ref() != Some(path))
            .collect();
        self.extra_selected = paths;
        cx.notify();
    }

    pub(super) fn paste_selected(&mut self, _: &PasteSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.selected.clone().or_else(|| self.root.clone()) {
            self.paste_into(&target, cx);
        }
    }

    pub(super) fn duplicate_selected(&mut self, _: &DuplicateSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.selected.clone() {
            self.duplicate(&path, cx);
        }
    }

    pub(super) fn copy_path_selected(&mut self, _: &CopyPathSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.selected.clone() {
            self.copy_path_text(&path, false, cx);
        }
    }

    pub(super) fn copy_relative_path_selected(&mut self, _: &CopyRelativePathSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.selected.clone() {
            self.copy_path_text(&path, true, cx);
        }
    }

    pub(super) fn cancel_edit_on_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edit(window, cx);
    }
}

/// Visible row positions from the anchor row to the clicked row, in either direction.
pub(super) fn index_range(anchor: usize, clicked: usize) -> RangeInclusive<usize> {
    anchor.min(clicked)..=anchor.max(clicked)
}

#[cfg(test)]
mod tests {
    use super::index_range;

    #[test]
    fn range_goes_down_from_anchor() {
        assert_eq!(index_range(2, 5), 2..=5);
    }

    #[test]
    fn range_goes_up_from_anchor() {
        assert_eq!(index_range(5, 2), 2..=5);
    }

    #[test]
    fn range_of_same_row_is_one_row() {
        assert_eq!(index_range(3, 3), 3..=3);
    }
}
