//! Account quota, where the provider tells us. Codex's app-server answers `account/rateLimits/read` and sends
//! `account/rateLimits/updated`: a primary (and sometimes secondary) window with used %, length and reset time.
//! Other providers have no quota API; for them Mirai only knows "hit a limit" (failed turns, T3's records).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuotaWindow {
    pub used_percent: f32,
    pub window_minutes: Option<u64>,
    /// Unix seconds.
    pub resets_at: Option<u64>,
    /// Kiro counts credits, not just a percent.
    #[serde(default)]
    pub credits_used: Option<f64>,
    #[serde(default)]
    pub credits_limit: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Quota {
    pub primary: Option<QuotaWindow>,
    pub secondary: Option<QuotaWindow>,
    pub plan: Option<String>,
    /// The provider says no more normal use right now.
    pub reached: bool,
    /// Unix seconds when Mirai read this.
    pub checked_at: u64,
}

pub fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

fn window(value: Option<&Value>) -> Option<QuotaWindow> {
    let value = value.filter(|value| !value.is_null())?;
    Some(QuotaWindow {
        used_percent: value.get("usedPercent")?.as_f64()? as f32,
        window_minutes: value.get("windowDurationMins").and_then(Value::as_u64),
        resets_at: value.get("resetsAt").and_then(Value::as_u64),
        credits_used: None,
        credits_limit: None,
    })
}

/// Reads Codex's `account/rateLimits/read` reply or `account/rateLimits/updated` params.
pub fn parse_codex(reply: &Value) -> Option<Quota> {
    let limits = reply.get("rateLimits").unwrap_or(reply);
    let primary = window(limits.get("primary"));
    let secondary = window(limits.get("secondary"));
    if primary.is_none() && secondary.is_none() {
        return None;
    }
    let reached_type = limits.get("rateLimitReachedType").and_then(Value::as_str).is_some();
    let ordinary_blocked = reply.get("ordinaryUsageAllowed").and_then(Value::as_bool) == Some(false);
    let full = [&primary, &secondary].iter().any(|window| window.as_ref().is_some_and(|window| window.used_percent >= 100.0));
    Some(Quota {
        plan: limits.get("planType").and_then(Value::as_str).map(String::from),
        reached: reached_type || ordinary_blocked || full,
        checked_at: now_seconds(),
        primary,
        secondary,
    })
}

/// The latest reset among full windows, as an ISO time (matches `AccountLimit.reset_at`).
pub fn reset_iso(quota: &Quota) -> Option<String> {
    let resets = [&quota.primary, &quota.secondary].into_iter().flatten().filter(|window| window.used_percent >= 100.0).filter_map(|window| window.resets_at).max()?;
    Some(crate::settings::iso_utc_from_seconds(resets))
}

/// "in 3h", "in 12d", "now".
pub fn until(unix_seconds: u64) -> String {
    let now = now_seconds();
    if unix_seconds <= now {
        return "now".into();
    }
    let seconds = unix_seconds - now;
    match seconds {
        0..3_600 => format!("in {}m", seconds / 60 + 1),
        3_600..86_400 => format!("in {}h", seconds / 3_600),
        _ => format!("in {}d", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_codex_reply() {
        let reply = json!({
            "ordinaryUsageAllowed": false,
            "rateLimits": { "primary": { "usedPercent": 100, "windowDurationMins": 43200, "resetsAt": 1795848701u64 }, "secondary": null, "planType": "free", "rateLimitReachedType": "rate_limit_reached" }
        });
        let quota = parse_codex(&reply).unwrap();
        assert!(quota.reached);
        assert_eq!(quota.plan.as_deref(), Some("free"));
        assert_eq!(quota.primary.as_ref().unwrap().window_minutes, Some(43200));
        assert!(reset_iso(&quota).unwrap().starts_with("2026-"));
    }

    #[test]
    fn a_partly_used_window_is_not_reached() {
        let quota = parse_codex(&json!({ "rateLimits": { "primary": { "usedPercent": 42.5, "windowDurationMins": 300 } } })).unwrap();
        assert!(!quota.reached);
        assert_eq!(reset_iso(&quota), None);
    }
}
