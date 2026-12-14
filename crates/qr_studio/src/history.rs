//! Undo and redo as a stack of whole-document snapshots.

use crate::document::Document;

const MAX_STEPS: usize = 100;

#[derive(Default)]
pub struct History {
    past: Vec<Document>,
    future: Vec<Document>,
}

impl History {
    /// Call before a change, with the document as it is now.
    pub fn record(&mut self, before: &Document) {
        if self.past.last() == Some(before) {
            return;
        }
        self.past.push(before.clone());
        if self.past.len() > MAX_STEPS {
            self.past.remove(0);
        }
        self.future.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self, current: &Document) -> Option<Document> {
        let previous = self.past.pop()?;
        self.future.push(current.clone());
        Some(previous)
    }

    pub fn redo(&mut self, current: &Document) -> Option<Document> {
        let next = self.future.pop()?;
        self.past.push(current.clone());
        Some(next)
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_walk_the_snapshots() {
        let mut history = History::default();
        let mut document = Document::default();
        history.record(&document);
        document.print_marks = true;
        let undone = history.undo(&document).unwrap();
        assert!(!undone.print_marks);
        let redone = history.redo(&undone).unwrap();
        assert!(redone.print_marks);
        assert!(history.undo(&redone).is_some());
        assert!(history.undo(&Document::default()).is_none());
    }

    #[test]
    fn a_new_change_clears_redo() {
        let mut history = History::default();
        let document = Document::default();
        history.record(&document);
        let _ = history.undo(&document);
        assert!(history.can_redo());
        let mut changed = document.clone();
        changed.print_marks = true;
        history.record(&changed);
        assert!(!history.can_redo());
    }
}
