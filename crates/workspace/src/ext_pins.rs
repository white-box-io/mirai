//! Which extension view containers keep a button on the activity bar ("pinned"), by container id. The list is kept
//! in the preferences (`pinned_extensions`). Never chosen yet means every container counts as pinned, so the strip
//! looks as it did before the Extensions menu; the first pin or unpin writes the list down.

use gpui_kit::*;

use crate::MiraiWindow;

pub(crate) fn load_pinned() -> Option<Vec<String>> {
    agent::store::load_preferences().pinned_extensions
}

fn save_pinned(ids: &[String]) {
    let mut preferences = agent::store::load_preferences();
    preferences.pinned_extensions = Some(ids.to_vec());
    agent::store::save_preferences(&preferences);
}

fn is_pinned(pinned: Option<&[String]>, id: &str) -> bool {
    pinned.is_none_or(|ids| ids.iter().any(|pinned_id| pinned_id == id))
}

/// The list after pinning or unpinning `id`. `all_ids` stands in for a list never written down.
fn toggled(pinned: Option<Vec<String>>, all_ids: Vec<String>, id: &str) -> Vec<String> {
    let mut ids = pinned.unwrap_or(all_ids);
    match ids.iter().position(|pinned_id| pinned_id == id) {
        Some(at) => {
            ids.remove(at);
        }
        None => ids.push(id.to_string()),
    }
    ids
}

impl MiraiWindow {
    pub(crate) fn ext_pinned(&self, container_id: &str) -> bool {
        is_pinned(self.pinned_ext.as_deref(), container_id)
    }

    pub(crate) fn toggle_ext_pin(&mut self, container_id: &str, cx: &mut Context<Self>) {
        let all_ids = self.ext_containers(cx).into_iter().map(|(_, container)| container.id).collect();
        let ids = toggled(self.pinned_ext.take(), all_ids, container_id);
        save_pinned(&ids);
        self.pinned_ext = Some(ids);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{is_pinned, toggled};

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_list_never_chosen_pins_everything() {
        assert!(is_pinned(None, "claude"));
        assert!(!is_pinned(Some(&ids(&["cline"])), "claude"));
    }

    #[test]
    fn the_first_unpin_starts_from_every_container() {
        assert_eq!(toggled(None, ids(&["claude", "cline", "kilo"]), "cline"), ids(&["claude", "kilo"]));
    }

    #[test]
    fn pinning_adds_and_unpinning_removes() {
        assert_eq!(toggled(Some(ids(&["claude"])), ids(&["claude", "cline"]), "cline"), ids(&["claude", "cline"]));
        assert_eq!(toggled(Some(ids(&["claude", "cline"])), Vec::new(), "claude"), ids(&["cline"]));
    }
}
