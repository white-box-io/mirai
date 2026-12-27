//! The item card of the Servers and Databases settings pages, in the Accounts / API keys look:
//! name and mono sub line, a state word at the top right, mono key/value lines, then a footer.

use crate::settings_list::{Health, health_of};

pub(crate) use ui::kit::accounts::card_grid;
pub(crate) use ui::kit::item_card::{CardFacts, item_card};

/// "connected", "failed" or "not tested" for the last remembered test of `key`. The flag would paint the word
/// green; status stays muted, so it is never set.
pub(crate) fn test_state(key: &str) -> (&'static str, bool) {
    match health_of(key) {
        Health::Connected => ("connected", false),
        Health::Failed => ("failed", false),
        Health::Untested => ("not tested", false),
    }
}
