use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ProviderError {
    RateLimited { retry_after_secs: Option<u64> },
    OutOfCredits,
    Http { status: u16, body_snippet: String },
    Network(String),
    Cancelled,
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProviderError::RateLimited { .. } => write!(formatter, "rate limited"),
            ProviderError::OutOfCredits => write!(formatter, "out of credits"),
            ProviderError::Http { status, body_snippet } => write!(formatter, "HTTP {status}: {body_snippet}"),
            ProviderError::Network(message) => write!(formatter, "network error: {message}"),
            ProviderError::Cancelled => write!(formatter, "cancelled"),
        }
    }
}

impl std::error::Error for ProviderError {}

const CREDIT_PHRASES: [&str; 5] = [
    "insufficient credit",
    "insufficient_quota",
    "insufficient funds",
    "out of credit",
    "credits exhausted",
];

pub fn error_from_http(status: u16, body: &str, retry_after_secs: Option<u64>) -> ProviderError {
    match status {
        429 => ProviderError::RateLimited { retry_after_secs },
        402 => ProviderError::OutOfCredits,
        _ if mentions_missing_credits(body) => ProviderError::OutOfCredits,
        _ => ProviderError::Http { status, body_snippet: snippet(body) },
    }
}

pub fn error_from_stream_payload(error_value: &serde_json::Value) -> ProviderError {
    let code = error_value["code"].as_u64().and_then(|code| u16::try_from(code).ok());
    let body = error_value.to_string();
    error_from_http(code.unwrap_or(500), &body, None)
}

fn mentions_missing_credits(body: &str) -> bool {
    let lowered = body.to_lowercase();
    CREDIT_PHRASES.iter().any(|phrase| lowered.contains(phrase))
}

fn snippet(body: &str) -> String {
    body.chars().take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn maps_status_codes() {
        assert_eq!(error_from_http(429, "slow down", None), ProviderError::RateLimited { retry_after_secs: None });
        assert_eq!(error_from_http(402, "", None), ProviderError::OutOfCredits);
    }

    #[::core::prelude::v1::test]
    fn rate_limit_carries_retry_after() {
        let error = error_from_http(429, "", Some(7));
        assert_eq!(error, ProviderError::RateLimited { retry_after_secs: Some(7) });
    }

    #[::core::prelude::v1::test]
    fn maps_credit_text_in_body() {
        let error = error_from_http(403, "{\"error\":\"Insufficient credits\"}", None);
        assert_eq!(error, ProviderError::OutOfCredits);
    }

    #[::core::prelude::v1::test]
    fn other_status_keeps_snippet() {
        let error = error_from_http(500, "boom", None);
        assert_eq!(error, ProviderError::Http { status: 500, body_snippet: "boom".into() });
    }

    #[::core::prelude::v1::test]
    fn stream_error_with_429_code_is_rate_limited() {
        let value = serde_json::json!({"code": 429, "message": "too many"});
        assert_eq!(error_from_stream_payload(&value), ProviderError::RateLimited { retry_after_secs: None });
    }
}
