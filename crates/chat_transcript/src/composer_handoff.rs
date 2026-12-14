//! A message the user chose to edit: the chat list leaves its text here and the owning window puts it
//! back into the message box on its next frame.

use std::sync::Mutex;

static PENDING_TEXT: Mutex<Option<String>> = Mutex::new(None);

pub fn request_edit(text: &str) {
    *PENDING_TEXT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(text.to_string());
}

pub fn take_requested_edit() -> Option<String> {
    PENDING_TEXT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()
}
