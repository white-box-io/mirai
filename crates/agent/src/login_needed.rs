//! Tells when an agent failed because its account is not signed in, from the agent's error text.

/// ACP's `auth_required` error code (`session/new` before the user logged in).
pub const ACP_AUTH_REQUIRED_CODE: i64 = -32000;

const LOGIN_PHRASES: [&str; 12] = [
    "sign in needed",
    "authentication required",
    "auth_required",
    "auth required",
    "not authenticated",
    "not logged in",
    "please log in",
    "please login",
    "login required",
    "please sign in",
    "sign in required",
    "not signed in",
];

/// Phrases of the agents' own auth failures (an API answering 401, an expired token).
const PROVIDER_AUTH_PHRASES: [&str; 8] = [
    "401 unauthorized",
    "http 401",
    "status 401",
    "invalid api key",
    "invalid_api_key",
    "token expired",
    "refresh token",
    "unauthorized: please",
];

/// Lines about a tool server or a proxy fail for reasons that are not the account's login.
const FOREIGN_SOURCES: [&str; 3] = ["mcp", "proxy", "tool server"];

/// True when the text says the account must log in first.
pub fn is_login_error(text: &str) -> bool {
    let lower = text.to_lowercase();
    if FOREIGN_SOURCES.iter().any(|source| lower.contains(source)) {
        return false;
    }
    LOGIN_PHRASES.iter().chain(PROVIDER_AUTH_PHRASES.iter()).any(|phrase| lower.contains(phrase))
}

/// A down account whose last log lines say it must log in.
pub fn status_needs_sign_in(status: &crate::pool::AgentStatus) -> bool {
    status.state == crate::pool::AgentState::Down && recent_login_line(status).is_some()
}

/// The newest of the last few log lines that asks for a login, if any.
pub fn recent_login_line(status: &crate::pool::AgentStatus) -> Option<String> {
    status.recent_logs.iter().rev().take(5).find(|line| is_login_error(line)).cloned()
}

/// The message for a JSON-RPC error reply. An ACP `auth_required` reply always reads as a login error,
/// even when the agent's own message is vague.
pub fn reply_error_message(code: Option<i64>, message: &str, is_acp: bool) -> String {
    if is_acp && code == Some(ACP_AUTH_REQUIRED_CODE) && !is_login_error(message) && message.to_lowercase().contains("auth") {
        return format!("authentication required: {message}");
    }
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn login_phrases_are_found() {
        assert!(is_login_error("Authentication required"));
        assert!(is_login_error("agent did not start: Not logged in. Run `codex login`"));
        assert!(is_login_error("401 Unauthorized"));
        assert!(!is_login_error("the agent did not answer in 60 seconds"));
    }

    #[::core::prelude::v1::test]
    fn unauthorized_alone_is_not_a_login_error() {
        assert!(!is_login_error("Unauthorized"));
        assert!(!is_login_error("tool call failed: unauthorized"));
    }

    #[::core::prelude::v1::test]
    fn provider_auth_failures_are_login_errors() {
        assert!(is_login_error("request failed: 401 Unauthorized"));
        assert!(is_login_error("Invalid API key provided"));
        assert!(is_login_error("OAuth token expired"));
    }

    #[::core::prelude::v1::test]
    fn mcp_and_proxy_lines_are_ignored() {
        assert!(!is_login_error("MCP server mirai: 401 Unauthorized"));
        assert!(!is_login_error("proxy returned 401 Unauthorized"));
        assert!(!is_login_error("mcp: authentication required"));
    }

    #[::core::prelude::v1::test]
    fn acp_auth_code_reads_as_login() {
        assert!(is_login_error(&reply_error_message(Some(-32000), "Auth failed", true)));
        assert_eq!(reply_error_message(Some(-32000), "Internal error", true), "Internal error");
        assert_eq!(reply_error_message(Some(-32000), "Auth failed", false), "Auth failed");
    }
}
