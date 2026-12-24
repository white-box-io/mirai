use super::*;

impl MiraiWindow {
    pub(super) fn is_thread_list_expanded(&self, folder: &str) -> bool {
        self.expanded_thread_lists.iter().any(|expanded| agent::projects::same_folder(expanded, folder))
    }

    /// How many of a project's threads to draw: all when expanded or searching, else the first few.
    pub(super) fn shown_thread_count(&self, project: &ProjectRow, searching: bool) -> usize {
        if self.is_thread_list_expanded(&project.folder) || searching { project.threads.len() } else { THREADS_BEFORE_SHOW_MORE }
    }

    pub(super) fn toggle_thread_list_expanded(&mut self, folder: &str, cx: &mut Context<Self>) {
        match self.expanded_thread_lists.iter().position(|expanded| agent::projects::same_folder(expanded, folder)) {
            Some(position) => {
                self.expanded_thread_lists.remove(position);
            }
            None => self.expanded_thread_lists.push(folder.to_string()),
        }
        self.save_sidebar_preferences();
        cx.notify();
    }

    pub(crate) fn toggle_pinned_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        let Some(pinned) = self.hub.read().thread(thread_id).map(|thread| thread.pinned) else { return };
        self.hub.send(HubCall::ThreadPin { thread_id: thread_id.to_string(), pinned: !pinned });
        cx.notify();
    }

    pub(super) fn set_sort_by_name(&mut self, by_name: bool, cx: &mut Context<Self>) {
        self.sort_projects_by_name = by_name;
        self.save_sidebar_preferences();
        cx.notify();
    }

    pub(super) fn set_detailed_threads(&mut self, detailed: bool, cx: &mut Context<Self>) {
        self.detailed_threads = detailed;
        self.save_sidebar_preferences();
        cx.notify();
    }

    pub(super) fn save_sidebar_preferences(&self) {
        let mut preferences = agent::store::load_preferences();
        preferences.expanded_thread_lists = self.expanded_thread_lists.clone();
        preferences.sort_projects_by_name = self.sort_projects_by_name;
        preferences.sidebar_show_all_projects = self.show_all_projects;
        preferences.sidebar_detailed_threads = self.detailed_threads;
        agent::store::save_preferences(&preferences);
    }
}

/// Pins this window saved before pins moved to the hub are handed over once. Each one leaves the
/// preferences only after the hub has answered, so a failed call is tried again at the next start.
pub(crate) fn move_window_pins_to_hub(hub: hub::HubHandle, cx: &mut App) {
    let window_pins = agent::store::load_preferences().pinned_threads;
    if window_pins.is_empty() {
        return;
    }
    cx.spawn(async move |_| {
        let mut moved = Vec::new();
        for thread_id in window_pins {
            if hub.call(HubCall::ThreadPin { thread_id: thread_id.clone(), pinned: true }).await.is_ok() {
                moved.push(thread_id);
            }
        }
        forget_window_pins(&moved);
    })
    .detach();
}

fn forget_window_pins(moved: &[String]) {
    let mut preferences = agent::store::load_preferences();
    preferences.pinned_threads.retain(|thread_id| !moved.contains(thread_id));
    agent::store::save_preferences(&preferences);
}
