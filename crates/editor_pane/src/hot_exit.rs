//! Hot exit: unsaved edits outlive closing Mirai or a crash. While a file is unsaved its text is backed up to
//! ~/.mirai/recovery every 2 s (`refresh_dirty`); closing the window backs every unsaved file up at once instead of
//! asking. The next start opens those files with the unsaved text back in place, still marked unsaved.

use super::*;

impl EditorPane {
    /// Writes every unsaved file's text to its recovery copy now (window close, quit).
    pub fn back_up_unsaved_now(&mut self, cx: &App) {
        for file in self.files.iter().filter(|file| file.dirty && !file.read_only && !file.very_large && !crate::search_editor::is_search_tab(&file.path)) {
            recovery::save(&file.path, &file.editor.read(cx).text().to_string());
        }
    }

    /// "Don't save" on close: the unsaved text is dropped, so its recovery copies go too.
    pub fn discard_unsaved_backups(&mut self) {
        for file in self.files.iter().filter(|file| file.dirty) {
            recovery::clear(&file.path);
        }
        self.last_recovery_save.clear();
    }

    /// Opens every file that has unsaved text from the last session and puts that text back. Returns how many.
    pub fn restore_unsaved(&mut self, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let mut restored = 0;
        for (path, text) in recovery::pending() {
            if !path.is_file() {
                continue;
            }
            self.recovered.insert(path.clone(), text);
            if let Err(message) = self.open(path.clone(), window, cx) {
                self.recovered.remove(&path);
                self.notice = Some(message);
                continue;
            }
            let Some(index) = self.files.iter().position(|file| file.path == path) else { continue };
            // A preview tab would be replaced by the next file opened here before it finishes loading.
            self.files[index].preview = false;
            if !self.files[index].loading {
                self.apply_recovered_text(index, window, cx);
            }
            restored += 1;
        }
        restored
    }

    /// Called when a tab finishes loading: swaps in the unsaved text from the last session, if any.
    pub(crate) fn apply_recovered_text(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.files.get(index).map(|file| file.path.clone()) else { return };
        let Some(text) = self.recovered.remove(&path) else { return };
        let file = &mut self.files[index];
        if file.read_only || file.very_large || file.large_readonly || file.saved_text == text {
            recovery::clear(&path);
            return;
        }
        file.editor.update(cx, |editor, cx| editor.set_value(text, window, cx));
        file.dirty = true;
        file.preview = false;
        file.edited_at = Some(Instant::now());
        file.revision += 1;
        cx.notify();
    }
}
