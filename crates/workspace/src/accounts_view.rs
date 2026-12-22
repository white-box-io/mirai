//! Settings → Accounts data: one row per account, its quota windows and labels. The list page is
//! `accounts_list.rs`, its cards `accounts_cards.rs`, the editor `accounts_detail.rs`, Add account `accounts_add.rs`.

use std::time::{Duration, Instant};

use gpui_kit::*;
use serde_json::Value;

const SCORECARD_REFRESH: Duration = Duration::from_secs(10);

/// What the Accounts tab remembers between frames: the account whose detail view is open.
#[derive(Default)]
pub(crate) struct AccountsUi {
    pub selected: Option<String>,
    /// The provider picked in the list's provider menu; None shows all.
    pub provider_filter: Option<String>,
    /// The provider tile chosen in the Add account dialog.
    pub add_provider: Option<&'static str>,
    /// How logins open: a terminal kind, or a command to copy.
    pub login_method: agent::login_launch::LoginMethod,
    /// Providers whose section shows every card, not just the first few.
    pub expanded_providers: std::collections::BTreeSet<String>,
    scorecard_by_provider: Vec<Value>,
    scorecard_read_at: Option<Instant>,
}

impl AccountsUi {
    /// The last-30-days numbers per provider; read again at most every 10 seconds.
    pub(crate) fn scorecard(&mut self) -> Vec<Value> {
        if self.scorecard_read_at.is_none_or(|read_at| read_at.elapsed() >= SCORECARD_REFRESH) {
            self.scorecard_by_provider = hub::scorecard_json(30).get("byProvider").and_then(Value::as_array).cloned().unwrap_or_default();
            self.scorecard_read_at = Some(Instant::now());
        }
        self.scorecard_by_provider.clone()
    }
}

pub(crate) fn provider_label(provider: &str) -> &str {
    match provider {
        "codex" => "Codex",
        "opencode" => "OpenCode",
        "mirai-opencode" => "Mirai OpenCode",
        "mirai-codex" => "Mirai Codex",
        "cline" => "Cline",
        "kiro" => "Kiro",
        "qoder" => "Qoder",
        "agy" => "Antigravity CLI",
        "antigravity" => "Antigravity",
        "kaggle" => "Kaggle",
        "qwen" => "Qwen",
        "claude" => "Claude",
        "freebuff" => "Freebuff",
        other => other,
    }
}

/// One quota window of an account, ready to show.
pub(crate) struct QuotaMeter {
    pub label: String,
    pub left_percent: f64,
    pub resets: Option<String>,
    /// The window already reset, so `left_percent` is out of date.
    pub reset_passed: bool,
    pub credits_used: Option<f64>,
    pub credits_limit: Option<f64>,
}

impl QuotaMeter {
    /// "37 credits left", "12 credits used" (limit unknown) or "40% left" when the provider counts no credits.
    pub fn left_text(&self) -> String {
        match (self.credits_used, self.credits_limit) {
            (Some(used), Some(limit)) => format!("{} credits left", credit_number((limit - used).max(0.0))),
            (Some(used), None) => format!("{} credits used", credit_number(used)),
            _ => format!("{:.0}% left", self.left_percent),
        }
    }

    /// No bar when Kiro gave no limit.
    pub fn has_bar(&self) -> bool {
        self.credits_used.is_none() || self.credits_limit.is_some()
    }
}

fn credit_number(credits: f64) -> String {
    if credits.fract() == 0.0 { format!("{credits:.0}") } else { format!("{credits:.1}") }
}

pub(crate) struct AccountRow {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub state: String,
    pub is_default: bool,
    pub limited: bool,
    pub limit_reset: Option<String>,
    pub limit_message: Option<String>,
    pub turns_today: u64,
    pub ram_mb: u64,
    pub hidden: bool,
    pub quota: Option<Value>,
    /// Unix seconds, set only when `quota` is the last known one from disk.
    pub quota_seen_at: Option<u64>,
}

impl AccountRow {
    pub fn from_json(row: &Value) -> Self {
        let text = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        Self {
            id: text("id"),
            name: text("name"),
            provider: text("provider"),
            state: text("state"),
            is_default: row.get("isDefault").and_then(Value::as_bool).unwrap_or(false),
            limited: row.get("limited").and_then(Value::as_bool).unwrap_or(false),
            limit_reset: row.get("limitResetAt").and_then(Value::as_str).map(String::from),
            limit_message: row.get("limitMessage").and_then(Value::as_str).map(String::from),
            turns_today: row.get("turnsToday").and_then(Value::as_u64).unwrap_or(0),
            ram_mb: row.get("ramMb").and_then(Value::as_u64).unwrap_or(0),
            hidden: row.get("hidden").and_then(Value::as_bool).unwrap_or(false),
            quota: row.get("quota").filter(|quota| !quota.is_null()).cloned(),
            quota_seen_at: row.get("quota_seen_at").and_then(Value::as_u64),
        }
    }

    pub fn not_installed(id: &str, name: &str, provider: &str) -> Self {
        let installed = agent::settings::claude_chat_installed();
        Self {
            id: id.into(),
            name: name.into(),
            provider: provider.into(),
            state: if installed { "off".into() } else { "not_installed".into() },
            is_default: false,
            limited: false,
            limit_reset: None,
            limit_message: None,
            turns_today: 0,
            ram_mb: 0,
            hidden: installed,
            quota: None,
            quota_seen_at: None,
        }
    }

    /// "as of 3h ago" when the quota comes from the cache.
    pub fn quota_age_label(&self) -> Option<String> {
        self.quota_seen_at.map(|seen_at| format!("as of {}", agent::quota_cache::ago(seen_at, agent::quota::now_seconds())))
    }

    pub fn is_not_installed(&self) -> bool {
        self.state == "not_installed"
    }

    pub fn is_running(&self) -> bool {
        !self.hidden && matches!(self.state.as_str(), "ready" | "busy" | "frozen" | "starting")
    }

    pub fn needs_sign_in(&self) -> bool {
        !self.hidden && self.state == "down" && agent::accounts::has_login(&self.id)
    }

    /// "Codex" and "name@example.com" from "Codex · name@example.com".
    pub fn title_and_identity(&self) -> (String, String) {
        match self.name.split_once(" · ").or_else(|| self.name.split_once(" - ")) {
            Some((title, identity)) => (title.to_string(), identity.to_string()),
            None => (self.name.clone(), String::new()),
        }
    }

    pub fn plan(&self) -> Option<String> {
        let plan = self.quota.as_ref()?.get("plan")?.as_str()?;
        let mut letters = plan.chars();
        letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str())
    }

    /// "Ready", "At limit · resets in 2h", "Signed out".
    pub fn status_headline(&self) -> String {
        if self.hidden {
            return "Disabled".into();
        }
        if self.limited {
            let reset = reset_label(self.limit_reset.as_deref());
            return if reset.starts_with("resets") { format!("At limit · {reset}") } else { "At limit".into() };
        }
        match self.state.as_str() {
            "ready" => "Ready",
            "busy" => "Working",
            "starting" => "Starting",
            "frozen" => "Frozen",
            "down" if self.needs_sign_in() => "Signed out",
            "down" => "Down",
            _ => "Stopped",
        }
        .into()
    }

    pub fn quota_meters(&self) -> Vec<QuotaMeter> {
        let Some(quota) = &self.quota else { return Vec::new() };
        ["primary", "secondary"]
            .iter()
            .filter_map(|key| quota.get(key).filter(|window| !window.is_null()))
            .map(|window| {
                let used = window.get("used_percent").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 100.0);
                let resets_at = window.get("resets_at").and_then(Value::as_u64);
                QuotaMeter {
                    label: window_name(window.get("window_minutes").and_then(Value::as_u64)),
                    left_percent: 100.0 - used,
                    resets: resets_at.map(|at| format!("resets {}", agent::quota::until(at))),
                    reset_passed: agent::quota_cache::reset_has_passed(resets_at, agent::quota::now_seconds()),
                    credits_used: window.get("credits_used").and_then(Value::as_f64),
                    credits_limit: window.get("credits_limit").and_then(Value::as_f64),
                }
            })
            .collect()
    }
}

/// "2026-12-01T10:00:00.000Z" -> "resets in 9d" (or "reset time unknown").
pub(crate) fn reset_label(iso: Option<&str>) -> String {
    let Some(iso) = iso.filter(|iso| iso.len() >= 19) else { return "reset time unknown".into() };
    let parsed = chrono::DateTime::parse_from_rfc3339(iso).or_else(|_| chrono::DateTime::parse_from_rfc3339(&format!("{}Z", iso.get(..19).unwrap_or(iso))));
    match parsed {
        Ok(time) => format!("resets {}", agent::quota::until(time.timestamp().max(0) as u64)),
        Err(_) => "reset time unknown".into(),
    }
}

fn window_name(minutes: Option<u64>) -> String {
    match minutes {
        Some(minutes) if minutes >= 60 * 24 * 28 => "Monthly".into(),
        Some(minutes) if minutes >= 60 * 24 * 7 => "Weekly".into(),
        Some(minutes) if minutes >= 60 * 24 => format!("{}d", minutes / (60 * 24)),
        Some(minutes) if minutes >= 60 => format!("{}h", minutes / 60),
        Some(minutes) => format!("{minutes}m"),
        None => "Limit".into(),
    }
}

fn accent_color(hex: &str) -> Option<Hsla> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(|value| rgb(value).into())
}

/// The account's saved accent colour, if one is set.
pub(crate) fn account_accent(accents: &std::collections::BTreeMap<String, String>, agent_id: &str) -> Option<Hsla> {
    accents.get(agent_id).and_then(|hex| accent_color(hex))
}

#[cfg(test)]
mod tests {
    use super::*;

    // `gpui_kit::*` brings GPUI's own `test` macro; use the standard one by path.
    #[::core::prelude::v1::test]
    fn unknown_reset_is_said_plainly() {
        assert_eq!(reset_label(None), "reset time unknown");
        assert_eq!(reset_label(Some("")), "reset time unknown");
    }
}
