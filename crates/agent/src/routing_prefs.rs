//! Settings for smart routing (Settings → Models and defaults → Smart routing).

use crate::store::{load_preferences, save_preferences};

/// Provider kinds from cheapest to dearest, used until you reorder them in Settings.
pub const DEFAULT_COST_ORDER: [&str; 9] = ["opencode", "freebuff", "mirai-opencode", "qwen", "kiro", "qoder", "codex", "mirai-codex", "claude"];

pub fn smart_routing_enabled() -> bool {
    load_preferences().smart_routing
}

pub fn set_smart_routing_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.smart_routing = enabled;
    save_preferences(&preferences);
}

pub fn strong_account() -> String {
    load_preferences().routing_strong_account
}

pub fn set_strong_account(account_id: &str) {
    let mut preferences = load_preferences();
    preferences.routing_strong_account = account_id.to_string();
    save_preferences(&preferences);
}

pub fn review_final_enabled() -> bool {
    load_preferences().routing_review_final
}

pub fn set_review_final_enabled(enabled: bool) {
    let mut preferences = load_preferences();
    preferences.routing_review_final = enabled;
    save_preferences(&preferences);
}

pub fn cost_order() -> Vec<String> {
    effective_cost_order(&load_preferences().routing_cost_order)
}

pub fn set_cost_order(order: Vec<String>) {
    let mut preferences = load_preferences();
    preferences.routing_cost_order = order;
    save_preferences(&preferences);
}

/// Your order first, then the built-in kinds you did not list, so a new provider never drops out of the list.
pub fn effective_cost_order(saved: &[String]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    for provider in saved.iter().map(String::as_str).chain(DEFAULT_COST_ORDER) {
        if !order.iter().any(|known| known.eq_ignore_ascii_case(provider)) {
            order.push(provider.to_string());
        }
    }
    order
}

/// Moves `provider` one place up (cheaper) or down in the list. Unknown names leave it as it was.
pub fn moved_in_order(order: &[String], provider: &str, up: bool) -> Vec<String> {
    let mut moved = order.to_vec();
    let Some(position) = moved.iter().position(|known| known == provider) else { return moved };
    let target = if up { position.checked_sub(1) } else { Some(position + 1).filter(|next| *next < moved.len()) };
    if let Some(target) = target {
        moved.swap(position, target);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_order_comes_first_and_defaults_fill_in() {
        let order = effective_cost_order(&["codex".to_string(), "kiro".to_string()]);
        assert_eq!(&order[..2], ["codex", "kiro"]);
        assert!(order.contains(&"opencode".to_string()));
        assert_eq!(order.iter().filter(|provider| *provider == "codex").count(), 1);
    }

    #[test]
    fn empty_saved_order_is_the_default() {
        assert_eq!(effective_cost_order(&[]), DEFAULT_COST_ORDER.iter().map(|provider| provider.to_string()).collect::<Vec<_>>());
    }

    #[test]
    fn moving_swaps_neighbours_and_stops_at_the_ends() {
        let order: Vec<String> = ["a", "b", "c"].iter().map(|name| name.to_string()).collect();
        assert_eq!(moved_in_order(&order, "b", true), ["b", "a", "c"]);
        assert_eq!(moved_in_order(&order, "b", false), ["a", "c", "b"]);
        assert_eq!(moved_in_order(&order, "a", true), order);
        assert_eq!(moved_in_order(&order, "c", false), order);
    }
}
