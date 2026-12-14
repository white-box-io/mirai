mod pacer;
mod store;
mod window;

use serde_json::Value;

pub use pacer::RateLimiter;
pub use window::{Decision, decide};

const SAFETY_MARGIN: u32 = 2;
const BUILT_IN_LIMITS: [(&str, u32); 1] = [("nvidia", 40)];

pub fn limit_for(provider_id: &str, provider_json: &Value) -> Option<u32> {
    let configured = provider_json.pointer("/options/rpm").and_then(Value::as_u64);
    if let Some(requests_per_minute) = configured {
        return u32::try_from(requests_per_minute).ok().filter(|limit| *limit > 0);
    }
    let service = service_id(provider_id);
    BUILT_IN_LIMITS.iter().find(|(name, _)| *name == service).map(|(_, limit)| *limit)
}

pub fn allowed_requests(limit: u32) -> u32 {
    limit.saturating_sub(SAFETY_MARGIN).max(1)
}

fn service_id(provider_id: &str) -> &str {
    match provider_id.rsplit_once('-') {
        Some((base, suffix)) if !suffix.is_empty() && suffix.chars().all(|letter| letter.is_ascii_digit()) => base,
        _ => provider_id,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[::core::prelude::v1::test]
    fn nvidia_keys_default_to_forty() {
        assert_eq!(limit_for("nvidia", &json!({})), Some(40));
        assert_eq!(limit_for("nvidia-3", &json!({})), Some(40));
        assert_eq!(limit_for("other", &json!({})), None);
    }

    #[::core::prelude::v1::test]
    fn configured_rpm_wins() {
        let provider = json!({ "options": { "rpm": 10 } });
        assert_eq!(limit_for("nvidia", &provider), Some(10));
        assert_eq!(limit_for("other", &provider), Some(10));
    }

    #[::core::prelude::v1::test]
    fn margin_keeps_two_spare() {
        assert_eq!(allowed_requests(40), 38);
        assert_eq!(allowed_requests(1), 1);
    }
}
