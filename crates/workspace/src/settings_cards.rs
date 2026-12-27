//! The item card of the Servers and Databases settings pages, in the Accounts / API keys look:
//! name and mono sub line, a state word at the top right, mono key/value lines, then a footer.

use crate::settings_list::{Health, health_of};

pub(crate) use ui::kit::accounts::card_grid;
pub(crate) use ui::kit::item_card::{CardFacts, StateTone, item_card};

/// "connected", "failed" or "not tested" for the last remembered test of `key`, and how to colour it.
pub(crate) fn test_state(key: &str) -> (&'static str, StateTone) {
    match health_of(key) {
        Health::Connected => ("connected", StateTone::Quiet),
        Health::Failed => ("failed", StateTone::Failed),
        Health::Untested => ("not tested", StateTone::Quiet),
    }
}
