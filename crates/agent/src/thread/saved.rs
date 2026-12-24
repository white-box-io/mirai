use super::*;

pub(super) fn new_thread_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0);
    format!("t{millis:x}{}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedThread {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub agent_id: String,
    pub model: Option<String>,
    pub cwd: String,
    pub items: Vec<ChatItem>,
    pub turns: usize,
    pub tool_calls: usize,
    pub files_touched: Vec<String>,
    #[serde(default)]
    pub changes: Vec<crate::changes::FileChange>,
    #[serde(default)]
    pub review_notes: Vec<crate::review_notes::ReviewNote>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_turns: Option<usize>,
    #[serde(default)]
    pub owned_files: Vec<String>,
    #[serde(default)]
    pub review: Review,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_override: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub started_by_task: bool,
    /// None in threads saved before access levels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<crate::access::AccessLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_from_file: Option<String>,
    #[serde(default)]
    pub last_active_unix: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub follow_ups: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub steered: std::collections::BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub sent_at: std::collections::BTreeMap<usize, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_mode: Option<PlanModeState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<super::PrLink>,
}

pub fn unix_seconds(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or(0)
}
