//! Browser tab order and the tab right-click menu actions: drag to reorder, pin, duplicate, close others.

use super::*;
use crate::dock_tabs::DockTab;

fn browser_slots(tabs: &[DockTab]) -> Vec<usize> {
    tabs.iter().enumerate().filter(|(_, tab)| tab.pane == DockPane::Browser).map(|(index, _)| index).collect()
}

/// Moves the browser tab at browser position `from` to browser position `to`; other dock tabs stay put.
fn move_browser_tab(tabs: &mut Vec<DockTab>, from: usize, to: usize) {
    let slots = browser_slots(tabs);
    let (Some(&from_slot), Some(&to_slot)) = (slots.get(from), slots.get(to)) else { return };
    let tab = tabs.remove(from_slot);
    tabs.insert(to_slot, tab);
}

/// Pinned browser tabs first, each group keeping its order, inside the slots browser tabs already use.
fn pinned_browser_tabs_first(tabs: &mut [DockTab]) {
    let slots = browser_slots(tabs);
    let mut browsers: Vec<DockTab> = slots.iter().map(|&slot| tabs[slot]).collect();
    browsers.sort_by_key(|tab| !tab.pinned);
    for (slot, tab) in slots.into_iter().zip(browsers) {
        tabs[slot] = tab;
    }
}

impl MiraiWindow {
    fn rearrange_browser_tabs(&mut self, change: impl FnOnce(&mut Vec<DockTab>), cx: &mut Context<Self>) {
        let active_tab = self.dock.active_tab();
        change(&mut self.dock.tabs);
        pinned_browser_tabs_first(&mut self.dock.tabs);
        if let Some(index) = active_tab.and_then(|active| self.dock.tabs.iter().position(|tab| tab.pane == active.pane && tab.id == active.id)) {
            self.dock.active = index;
        }
        self.save_dock();
        cx.notify();
    }

    pub(crate) fn reorder_browser_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from != to {
            self.rearrange_browser_tabs(|tabs| move_browser_tab(tabs, from, to), cx);
        }
    }

    pub(crate) fn browser_tab_is_pinned(&self, id: u32) -> bool {
        self.dock.tabs.iter().any(|tab| tab.pane == DockPane::Browser && tab.id == id && tab.pinned)
    }

    pub(crate) fn toggle_browser_tab_pin(&mut self, id: u32, cx: &mut Context<Self>) {
        self.rearrange_browser_tabs(
            |tabs| {
                if let Some(tab) = tabs.iter_mut().find(|tab| tab.pane == DockPane::Browser && tab.id == id) {
                    tab.pinned = !tab.pinned;
                }
            },
            cx,
        );
    }

    pub(crate) fn reload_browser_tab(&mut self, id: u32) {
        if let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.clone()) {
            engine.reload();
        }
    }

    pub(crate) fn duplicate_browser_tab(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(url) = self.browsers.get(&id).map(|browser| browser.saved_url()).filter(|url| !url.is_empty()) else { return };
        self.new_browser_tab(Some(url), window, cx);
    }

    pub(crate) fn close_other_browser_tabs(&mut self, id: u32, cx: &mut Context<Self>) {
        let to_close: Vec<u32> = self.browser_tab_ids().into_iter().filter(|other| *other != id && !self.browser_tab_is_pinned(*other)).collect();
        for other in to_close {
            self.close_browser_tab(other, cx);
        }
    }

    pub(crate) fn close_browser_tabs_to_right(&mut self, id: u32, cx: &mut Context<Self>) {
        let ids = self.browser_tab_ids();
        let Some(position) = ids.iter().position(|tab_id| *tab_id == id) else { return };
        let to_close: Vec<u32> = ids.into_iter().skip(position + 1).filter(|other| !self.browser_tab_is_pinned(*other)).collect();
        for other in to_close {
            self.close_browser_tab(other, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(pane: DockPane, id: u32, pinned: bool) -> DockTab {
        DockTab { pane, id, number: 1, pinned }
    }

    fn ids(tabs: &[DockTab]) -> Vec<u32> {
        tabs.iter().map(|tab| tab.id).collect()
    }

    #[::core::prelude::v1::test]
    fn move_uses_browser_positions_and_leaves_other_tabs() {
        let mut tabs = vec![tab(DockPane::Browser, 1, false), tab(DockPane::Terminal, 2, false), tab(DockPane::Browser, 3, false), tab(DockPane::Browser, 4, false)];
        move_browser_tab(&mut tabs, 2, 0);
        assert_eq!(ids(&tabs), vec![4, 1, 2, 3]);
    }

    #[::core::prelude::v1::test]
    fn pinned_tabs_go_first_in_browser_slots() {
        let mut tabs = vec![tab(DockPane::Browser, 1, false), tab(DockPane::Terminal, 2, false), tab(DockPane::Browser, 3, true)];
        pinned_browser_tabs_first(&mut tabs);
        assert_eq!(ids(&tabs), vec![3, 2, 1]);
    }
}
