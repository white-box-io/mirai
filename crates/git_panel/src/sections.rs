//! Tracked / Untracked sections of the Changes list: rebuilding the rows, collapsing, staging a whole section.

use gpui_kit::*;

use crate::change_tree::{self, Section};
use crate::git_cli::{ChangeKind, ChangedFile};
use crate::{GitPanel, git_ops};

fn section_of(file: &ChangedFile) -> Section {
    if file.untracked { Section::Untracked } else { Section::Tracked }
}

impl GitPanel {
    pub(crate) fn rebuild_change_rows(&mut self) {
        let files: Vec<(&str, bool)> = self.snapshot.as_ref().map(|snapshot| snapshot.status.files.iter().map(|file| (file.path.as_str(), file.untracked)).collect()).unwrap_or_default();
        self.change_rows = change_tree::build_rows(&files, &self.collapsed_sections);
    }

    fn files_in(&self, section: Section) -> impl Iterator<Item = &ChangedFile> {
        self.snapshot.iter().flat_map(|snapshot| snapshot.status.files.iter()).filter(move |file| section_of(file) == section)
    }

    pub(crate) fn section_staged_count(&self, section: Section) -> usize {
        self.files_in(section).filter(|file| file.is_staged()).count()
    }

    pub(crate) fn toggle_section_collapsed(&mut self, section: Section, cx: &mut Context<Self>) {
        match self.collapsed_sections.iter().position(|collapsed| *collapsed == section) {
            Some(position) => {
                self.collapsed_sections.remove(position);
            }
            None => self.collapsed_sections.push(section),
        }
        self.rebuild_change_rows();
        cx.notify();
    }

    pub(crate) fn toggle_section(&mut self, section: Section, stage: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.top() else { return };
        let paths: Vec<String> = self.files_in(section).map(|file| file.path.clone()).collect();
        if paths.is_empty() {
            return;
        }
        if self.busy {
            self.tell_busy(cx);
            return;
        }
        self.show_staged_now(|file| section_of(file) == section, stage, cx);
        if stage {
            self.run_operation(move || git_ops::stage(&top, &paths), None, window, cx);
        } else {
            self.run_operation(move || git_ops::unstage(&top, &paths), None, window, cx);
        }
    }

    /// Like Zed: the checkboxes change at once; the status read after git finishes corrects anything git refused.
    pub(crate) fn show_staged_now(&mut self, matches: impl Fn(&ChangedFile) -> bool, stage: bool, cx: &mut Context<Self>) {
        let Some(snapshot) = self.snapshot.as_mut() else { return };
        for file in snapshot.status.files.iter_mut().filter(|file| matches(file)) {
            mark_staged(file, stage);
        }
        self.staged_count = snapshot.status.files.iter().filter(|file| file.is_staged()).count();
        cx.notify();
    }
}

fn mark_staged(file: &mut ChangedFile, stage: bool) {
    if stage {
        file.staged = file.staged.or(file.unstaged).or(Some(ChangeKind::Added));
        file.unstaged = None;
    } else {
        file.unstaged = file.unstaged.or(file.staged);
        file.staged = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(staged: Option<ChangeKind>, unstaged: Option<ChangeKind>) -> ChangedFile {
        ChangedFile { path: "a".into(), original_path: None, staged, unstaged, untracked: false, conflicted: false }
    }

    #[::core::prelude::v1::test]
    fn staging_moves_the_change_to_staged() {
        let mut changed = file(None, Some(ChangeKind::Modified));
        mark_staged(&mut changed, true);
        assert_eq!((changed.staged, changed.unstaged), (Some(ChangeKind::Modified), None));
        mark_staged(&mut changed, false);
        assert_eq!((changed.staged, changed.unstaged), (None, Some(ChangeKind::Modified)));
    }
}
