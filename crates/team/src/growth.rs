//! How the team grows: the leader asks you first (default), or adds members freely.

use serde::{Deserialize, Serialize};

pub const DEFAULT_MAX_SIZE: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Growth {
    #[default]
    AskFirst,
    Free,
}

impl Growth {
    /// "ask" or "free" (also "ask_first", "ask me first", "leader adds freely"); anything else asks first.
    pub fn from_label(label: &str) -> Self {
        let label = label.trim().to_lowercase();
        if label.starts_with("free") || label.contains("freely") { Self::Free } else { Self::AskFirst }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AskFirst => "Ask me first",
            Self::Free => "Leader adds freely",
        }
    }

    pub fn setting_value(self) -> &'static str {
        match self {
            Self::AskFirst => "ask",
            Self::Free => "free",
        }
    }
}
