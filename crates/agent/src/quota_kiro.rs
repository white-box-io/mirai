//! Kiro's credits. Kiro's ACP agent answers `_kiro/account/getUsage` with the plan, the billing cycle
//! reset date and a usage breakdown per resource; the CREDIT entry has `used` and `limit`.

use chrono::{Datelike, NaiveDate, TimeZone, Utc};
use serde_json::Value;

use crate::quota::{now_seconds, Quota, QuotaWindow};

/// Kiro Free gives 50 credits a month (kiro.dev pricing). Used only when Kiro sends no limit on a free plan.
const FREE_PLAN_CREDITS: f64 = 50.0;

/// Reads the reply of `_kiro/account/getUsage`. None when Kiro sent no credit breakdown.
pub fn parse_kiro(reply: &Value) -> Option<Quota> {
    let data = reply.get("data").filter(|data| !data.is_null())?;
    let credit = data.get("usageBreakdowns")?.as_array()?.iter().find(|entry| entry.get("resourceType").and_then(Value::as_str) == Some("CREDIT"))?;
    let used = credit.get("used")?.as_f64()?;
    let plan = data.get("planName").and_then(Value::as_str).map(String::from);
    let limit = credit_limit(credit, plan.as_deref());
    let used_percent = limit.map(|limit| (used / limit * 100.0).clamp(0.0, 100.0) as f32).unwrap_or(0.0);
    let resets_at = data.get("billingCycleReset").and_then(Value::as_str).and_then(date_to_seconds).or_else(|| Some(next_month_start(now_seconds())));
    Some(Quota {
        reached: limit.is_some_and(|limit| used >= limit),
        plan,
        checked_at: now_seconds(),
        primary: Some(QuotaWindow { used_percent, window_minutes: Some(60 * 24 * 30), resets_at, credits_used: Some(used), credits_limit: limit }),
        secondary: None,
    })
}

fn credit_limit(credit: &Value, plan: Option<&str>) -> Option<f64> {
    let reported = credit.get("limit").and_then(Value::as_f64).filter(|limit| *limit > 0.0);
    let is_free = plan.is_some_and(|plan| plan.to_lowercase().contains("free"));
    reported.or(is_free.then_some(FREE_PLAN_CREDITS))
}

/// "2027-01-01" to unix seconds at 00:00 UTC.
fn date_to_seconds(date: &str) -> Option<u64> {
    let day = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    u64::try_from(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp()).ok()
}

/// First second of the next calendar month, UTC.
pub fn next_month_start(now: u64) -> u64 {
    let today = Utc.timestamp_opt(now as i64, 0).single().unwrap_or_default();
    let (year, month) = if today.month() == 12 { (today.year() + 1, 1) } else { (today.year(), today.month() + 1) };
    NaiveDate::from_ymd_opt(year, month, 1).and_then(|day| day.and_hms_opt(0, 0, 0)).map(|time| time.and_utc().timestamp().max(0) as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reply(used: f64, limit: f64, plan: &str) -> Value {
        json!({ "success": true, "data": { "planName": plan, "billingCycleReset": "2027-01-01", "usageBreakdowns": [{ "resourceType": "CREDIT", "used": used, "limit": limit }] } })
    }

    #[::core::prelude::v1::test]
    fn reads_a_full_free_plan() {
        let quota = parse_kiro(&reply(50.0, 50.0, "KIRO FREE")).unwrap();
        let window = quota.primary.unwrap();
        assert!(quota.reached);
        assert_eq!(window.credits_used, Some(50.0));
        assert_eq!(window.credits_limit, Some(50.0));
        assert_eq!(window.used_percent, 100.0);
        assert_eq!(window.resets_at, Some(1_798_761_600));
    }

    #[::core::prelude::v1::test]
    fn partly_used_is_not_reached() {
        let quota = parse_kiro(&reply(12.5, 50.0, "KIRO FREE")).unwrap();
        assert!(!quota.reached);
        assert_eq!(quota.primary.unwrap().used_percent, 25.0);
    }

    #[::core::prelude::v1::test]
    fn missing_limit_on_a_paid_plan_stays_unknown() {
        let quota = parse_kiro(&reply(10.0, 0.0, "KIRO PRO")).unwrap();
        let window = quota.primary.unwrap();
        assert_eq!(window.credits_limit, None);
        assert!(!quota.reached);
    }

    #[::core::prelude::v1::test]
    fn missing_limit_on_free_uses_fifty() {
        let window = parse_kiro(&reply(10.0, 0.0, "KIRO FREE")).unwrap().primary.unwrap();
        assert_eq!(window.credits_limit, Some(50.0));
    }

    #[::core::prelude::v1::test]
    fn no_credit_entry_gives_none() {
        assert!(parse_kiro(&json!({ "data": { "usageBreakdowns": [] } })).is_none());
        assert!(parse_kiro(&json!({ "success": true, "data": null })).is_none());
    }

    #[::core::prelude::v1::test]
    fn next_month_wraps_the_year() {
        assert_eq!(next_month_start(1_797_000_000), 1_798_761_600);
    }
}
