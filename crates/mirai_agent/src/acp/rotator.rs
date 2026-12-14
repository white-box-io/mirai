use crate::provider::{ProviderConfig, ProviderError};
use crate::turn::KeyRotator;

/// One worker uses one key. The user picks another worker to use another key.
pub struct SingleKeyRotator;

impl KeyRotator for SingleKeyRotator {
    fn next(&mut self, _failed: &ProviderError) -> Option<ProviderConfig> {
        None
    }
}

pub fn pick_another_key_message(label: &str, message: &str) -> String {
    let limit_reasons = [ProviderError::OutOfCredits.to_string(), ProviderError::RateLimited { retry_after_secs: None }.to_string()];
    if limit_reasons.iter().any(|reason| reason == message) {
        return format!("{label}: {message} — pick another key");
    }
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn never_rotates() {
        assert!(SingleKeyRotator.next(&ProviderError::RateLimited { retry_after_secs: None }).is_none());
        assert!(SingleKeyRotator.next(&ProviderError::OutOfCredits).is_none());
    }

    #[::core::prelude::v1::test]
    fn limit_errors_name_the_key() {
        assert_eq!(pick_another_key_message("Nvidia 2", "out of credits"), "Nvidia 2: out of credits — pick another key");
        assert_eq!(pick_another_key_message("Nvidia 2", "rate limited"), "Nvidia 2: rate limited — pick another key");
        assert_eq!(pick_another_key_message("Nvidia 2", "boom"), "boom");
    }
}
