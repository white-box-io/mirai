use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::provider::CancelSignal;

/// What this session already read: (file, first line, line limit) -> content hash. Lets `read`
/// answer "unchanged" instead of sending the same lines again.
pub type ReadMemory = Arc<Mutex<HashMap<(PathBuf, usize, usize), u64>>>;

#[derive(Debug, Clone)]
pub struct ToolContext {
    pub cwd: PathBuf,
    pub cancel: CancelSignal,
    /// Plan-first research: tools that change things are refused.
    pub read_only: bool,
    pub reads: ReadMemory,
    /// Asks Mirai before write, edit and shell; None runs them without asking.
    pub approver: Option<super::approval::Approver>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutput {
    pub text: String,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn ok(text: impl Into<String>) -> Self {
        Self { text: text.into(), is_error: false }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self { text: text.into(), is_error: true }
    }
}
