use crate::Hub;
use agent::review_notes::{ReviewNote, notes_prompt};
use serde_json::{Value, json};

impl Hub {
    fn review_error(message: &str) -> Value { json!({"error": message}) }
    pub(crate) fn review_note_add(&mut self, thread_id: String, note: ReviewNote) -> Value {
        let Some(index) = self.thread_index_of(&thread_id) else { return Self::review_error("no such thread") };
        let notes = &mut self.threads[index].review_notes;
        notes.retain(|existing| existing.id != note.id);
        notes.push(note);
        self.save();
        json!({"threadId": thread_id, "count": self.threads[index].review_notes.len()})
    }

    pub(crate) fn review_note_remove(&mut self, thread_id: String, note_id: String) -> Value {
        let Some(index) = self.thread_index_of(&thread_id) else { return Self::review_error("no such thread") };
        self.threads[index].review_notes.retain(|note| note.id != note_id);
        self.save();
        json!({"threadId": thread_id, "count": self.threads[index].review_notes.len()})
    }

    pub(crate) fn review_notes_clear(&mut self, thread_id: String) -> Value {
        let Some(index) = self.thread_index_of(&thread_id) else { return Self::review_error("no such thread") };
        self.threads[index].review_notes.clear();
        self.save();
        json!({"threadId": thread_id, "cleared": true})
    }

    pub(crate) fn thread_send_review(&mut self, thread_id: String) -> Value {
        let Some(index) = self.thread_index_of(&thread_id) else { return Self::review_error("no such thread") };
        if self.threads[index].review_notes.is_empty() { return Self::review_error("no review notes") }
        let prompt = notes_prompt(&self.threads[index].review_notes);
        self.threads[index].review_notes.clear();
        self.save();
        self.send_message(thread_id, prompt)
    }
}
