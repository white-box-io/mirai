//! Keeps the host's copy of open documents in step with the editor: open and close deltas, edits batched per
//! document, editors and saves. JSON is written straight into byte buffers; no `Value` tree on the typing path.

pub mod batcher;
pub mod delta;
pub mod editors;
mod json;
pub mod model_changed;
pub mod sync;
pub mod uri;
