pub const DEFAULT_MAX_TOKENS: u32 = 4096;
const MIN_MAX_TOKENS: u32 = 256;
const CONTEXT_MARGIN_TOKENS: u32 = 512;

pub fn estimate_tokens(byte_count: usize) -> u32 {
    u32::try_from(byte_count / 4).unwrap_or(u32::MAX)
}

pub fn pick_max_tokens(context_window: u32, used_estimate: u32, wanted_default: u32) -> u32 {
    let remaining = context_window
        .saturating_sub(used_estimate)
        .saturating_sub(CONTEXT_MARGIN_TOKENS);
    wanted_default.min(remaining).max(MIN_MAX_TOKENS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn keeps_default_when_plenty_of_room() {
        assert_eq!(pick_max_tokens(128_000, 10_000, DEFAULT_MAX_TOKENS), 4096);
    }

    #[::core::prelude::v1::test]
    fn cuts_to_what_is_left_minus_margin() {
        assert_eq!(pick_max_tokens(10_000, 8_000, 4096), 1488);
    }

    #[::core::prelude::v1::test]
    fn never_below_minimum() {
        assert_eq!(pick_max_tokens(10_000, 9_900, 4096), 256);
        assert_eq!(pick_max_tokens(1_000, 5_000, 4096), 256);
    }

    #[::core::prelude::v1::test]
    fn estimates_bytes_over_four() {
        assert_eq!(estimate_tokens(4000), 1000);
        assert_eq!(estimate_tokens(3), 0);
    }
}
