//! Settings → API keys: turns the `api_keys_usage` answer into a `Usage`, keeping the last good reading
//! when a refresh fails, and words the failure for the card.

use serde_json::Value;

use crate::api_keys_view::{Usage, text};

const OFFLINE_MARKERS: [&str; 6] = ["no answer within", "could not resolve", "failed to connect", "timed out", "network", "offline"];

pub(crate) fn is_offline_error(error: &str) -> bool {
    let lowered = error.to_lowercase();
    OFFLINE_MARKERS.iter().any(|marker| lowered.contains(marker))
}

/// "Couldn't load — you seem to be offline." or "Couldn't load: key rejected (401)".
pub(crate) fn failure_line(error: &str) -> String {
    if is_offline_error(error) {
        return "Couldn't load — you seem to be offline.".into();
    }
    let reason = error.lines().next().unwrap_or("").trim();
    if reason.is_empty() { "Couldn't load: usage unavailable".into() } else { format!("Couldn't load: {reason}") }
}

/// An error from a model-list fetch, worded for the add sheet: offline gets the plain line, others stay as they are.
pub(crate) fn fetch_error_line(error: &str) -> String {
    if is_offline_error(error) { "Couldn't load — you seem to be offline.".into() } else { error.to_string() }
}

/// "Last updated 5m ago, refresh failed".
pub(crate) fn stale_line(read_at: u64, now: u64) -> String {
    format!("Last updated {}, refresh failed", agent::quota_cache::ago(read_at, now))
}

pub(crate) fn usage_from_answer(answer: &Value, now: u64) -> Result<Usage, String> {
    let Some(used) = answer.get("used").and_then(Value::as_f64) else {
        let error = text(answer, "error");
        return Err(if error.is_empty() { "usage unavailable".into() } else { error });
    };
    Ok(Usage::Read {
        used,
        limit: answer.get("limit").and_then(Value::as_f64).unwrap_or(agent::api_keys::CLOUDFLARE_DAILY_NEURONS),
        unit: Some(text(answer, "unit")).filter(|unit| !unit.is_empty()).unwrap_or_else(|| "neurons".into()),
        resets_in_minutes: answer.get("resetsInMinutes").and_then(Value::as_i64).unwrap_or(0),
        read_at: now,
    })
}

/// The last good reading, whether it is current or already behind a failure.
pub(crate) fn last_good(previous: Option<&Usage>) -> Option<Usage> {
    match previous {
        Some(read @ Usage::Read { .. }) => Some(read.clone()),
        Some(Usage::Failed { last_good, .. }) => last_good.as_deref().cloned(),
        _ => None,
    }
}

pub(crate) fn usage_after_answer(previous: Option<&Usage>, answer: &Value, now: u64) -> Usage {
    match usage_from_answer(answer, now) {
        Ok(read) => read,
        Err(reason) => Usage::Failed { reason, last_good: last_good(previous).map(Box::new) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(used: f64, read_at: u64) -> Usage {
        Usage::Read { used, limit: 10_000.0, unit: "neurons".into(), resets_in_minutes: 60, read_at }
    }

    #[::core::prelude::v1::test]
    fn network_errors_count_as_offline() {
        assert!(is_offline_error("no answer within 60 s"));
        assert!(is_offline_error("Could not resolve host: api.cloudflare.com"));
        assert!(!is_offline_error("key rejected (401)"));
        assert!(!is_offline_error("HTTP 500: oops"));
    }

    #[::core::prelude::v1::test]
    fn failure_lines_by_cause() {
        assert_eq!(failure_line("no answer within 60 s"), "Couldn't load — you seem to be offline.");
        assert_eq!(failure_line("key rejected (401)\nmore"), "Couldn't load: key rejected (401)");
        assert_eq!(failure_line(""), "Couldn't load: usage unavailable");
    }

    #[::core::prelude::v1::test]
    fn fetch_errors_keep_their_text_unless_offline() {
        assert_eq!(fetch_error_line("no answer within 60 s"), "Couldn't load — you seem to be offline.");
        assert_eq!(fetch_error_line("key rejected (401)"), "key rejected (401)");
        assert!(is_offline_error("no answer within the time limit"));
    }

    #[::core::prelude::v1::test]
    fn stale_line_names_the_age() {
        assert_eq!(stale_line(0, 300), "Last updated 5m ago, refresh failed");
    }

    #[::core::prelude::v1::test]
    fn answer_with_numbers_is_read() {
        let usage = usage_from_answer(&json!({ "used": 12.0, "limit": 50.0, "unit": "requests", "resetsInMinutes": 30 }), 99);
        assert!(matches!(usage, Ok(Usage::Read { used, read_at: 99, .. }) if used == 12.0));
    }

    #[::core::prelude::v1::test]
    fn answer_with_error_fails_with_its_text() {
        assert_eq!(usage_from_answer(&json!({ "error": "boom" }), 1).err().as_deref(), Some("boom"));
        assert_eq!(usage_from_answer(&json!({}), 1).err().as_deref(), Some("usage unavailable"));
    }

    #[::core::prelude::v1::test]
    fn failed_refresh_keeps_last_good_reading() {
        let previous = read(5.0, 10);
        let failed = usage_after_answer(Some(&previous), &json!({ "error": "boom" }), 20);
        let Usage::Failed { last_good: Some(kept), .. } = &failed else { panic!("expected failed with last good") };
        assert!(matches!(**kept, Usage::Read { used, read_at: 10, .. } if used == 5.0));
        let failed_again = usage_after_answer(Some(&failed), &json!({ "error": "boom" }), 30);
        assert!(matches!(failed_again, Usage::Failed { last_good: Some(_), .. }));
    }

    #[::core::prelude::v1::test]
    fn first_failure_has_no_last_good() {
        let failed = usage_after_answer(Some(&Usage::Loading), &json!({ "error": "boom" }), 20);
        assert!(matches!(failed, Usage::Failed { last_good: None, .. }));
    }
}
