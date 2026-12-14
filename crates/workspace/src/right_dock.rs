//! The right dock: Explorer (file tree + editor), Terminal, Git, Side chats and Search as tabs, like Synara's
//! RightDock. With no tabs it shows the launcher. State is saved in preferences.

use claude_panel::{ClaudePanel, LeaderTab};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser_pane::BrowserState;
use crate::dock_tabs::{DockPane, DockTab};
use crate::keymap::FocusProjectSearch;

const LAUNCHER_WIDTH: Pixels = px(280.);
/// The first Terminal tab shows the main terminal panel (the one that restores its sessions).
pub(crate) const MAIN_TERMINAL_ID: u32 = 0;
const URL_SEPARATOR: char = '|';
/// Saved after the pane key of a pinned tab, e.g. `browser+pinned|https://example.com`.
const PINNED_SUFFIX: &str = "+pinned";

/// Splits a saved tab into its pane key, pinned flag and address. Old files have no suffix.
pub(crate) fn parse_saved_tab(saved: &str) -> (&str, bool, &str) {
    let (key, url) = saved.split_once(URL_SEPARATOR).unwrap_or((saved, ""));
    let key = strip_old_group_suffix(key);
    match key.strip_suffix(PINNED_SUFFIX) {
        Some(plain_key) => (plain_key, true, url),
        None => (key, false, url),
    }
}

/// Older saved keys end in `+g<number>` (a removed tab group); the suffix is ignored.
fn strip_old_group_suffix(key: &str) -> &str {
    match key.rsplit_once("+g") {
        Some((plain, number)) if number.parse::<u32>().is_ok() => plain,
        _ => key,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_saved_tab;

    #[::core::prelude::v1::test]
    fn old_saved_tabs_load_unpinned() {
        assert_eq!(parse_saved_tab("browser|https://a.com/x"), ("browser", false, "https://a.com/x"));
        assert_eq!(parse_saved_tab("terminal"), ("terminal", false, ""));
    }

    #[::core::prelude::v1::test]
    fn pinned_suffix_is_read() {
        assert_eq!(parse_saved_tab("browser+pinned|https://a.com/"), ("browser", true, "https://a.com/"));
    }

    #[::core::prelude::v1::test]
    fn group_suffix_does_not_hide_the_pane_or_pin() {
        assert_eq!(parse_saved_tab("browser+pinned+g4|https://a.com/"), ("browser", true, "https://a.com/"));
        assert_eq!(parse_saved_tab("browser+g4"), ("browser", false, ""));
    }
}

pub(crate) struct RightDock {
    pub open: bool,
    pub tabs: Vec<DockTab>,
    pub active: usize,
    pub maximized: bool,
    next_id: u32,
    /// Browser tabs read from preferences: their saved addresses, applied once the window exists.
    pub restored_urls: Vec<(u32, String)>,
}

impl RightDock {
    pub(crate) fn from_preferences(preferences: &agent::store::Preferences) -> Self {
        let mut dock = Self { open: !preferences.claude_panel_hidden, tabs: Vec::new(), active: 0, maximized: false, next_id: 0, restored_urls: Vec::new() };
        for saved in &preferences.dock_tabs {
            let (key, pinned, url) = parse_saved_tab(saved);
            let Some(pane) = DockPane::from_key(key) else { continue };
            if !pane.allows_many() && dock.tabs.iter().any(|tab| tab.pane == pane) {
                continue;
            }
            let mut tab = dock.new_tab(pane);
            tab.pinned = pinned && pane == DockPane::Browser;
            if pane == DockPane::Browser && !url.is_empty() {
                dock.restored_urls.push((tab.id, url.to_string()));
            }
            dock.tabs.push(tab);
        }
        dock.active = preferences.dock_active.min(dock.tabs.len().saturating_sub(1));
        dock
    }

    /// A tab for `pane` with a fresh id and the next number for its kind; not added yet.
    pub(crate) fn new_tab(&mut self, pane: DockPane) -> DockTab {
        let number = self.tabs.iter().filter(|tab| tab.pane == pane).map(|tab| tab.number).max().unwrap_or(0) + 1;
        let main_terminal_free = pane == DockPane::Terminal && !self.tabs.iter().any(|tab| tab.pane == pane && tab.id == MAIN_TERMINAL_ID);
        let id = if main_terminal_free {
            MAIN_TERMINAL_ID
        } else {
            self.next_id += 1;
            self.next_id
        };
        DockTab { pane, id, number, pinned: false }
    }

    pub(crate) fn active_tab(&self) -> Option<DockTab> {
        self.tabs.get(self.active).copied()
    }

    pub(crate) fn active_pane(&self) -> Option<DockPane> {
        self.active_tab().map(|tab| tab.pane)
    }

    /// True while `pane` is what the open dock shows.
    pub(crate) fn shows(&self, pane: DockPane) -> bool {
        self.open && self.active_pane() == Some(pane)
    }

    /// The id of the browser the open dock shows.
    pub(crate) fn shown_browser_id(&self) -> Option<u32> {
        self.active_tab().filter(|tab| self.open && tab.pane == DockPane::Browser).map(|tab| tab.id)
    }
}

impl MiraiWindow {
    pub(crate) fn save_dock(&self) {
        self.save_layout_now();
    }

    pub(crate) fn dock_tab_keys(&self) -> Vec<String> {
        self.dock.tabs.iter().map(|tab| self.dock_tab_key(tab)).collect()
    }

    pub(crate) fn dock_tab_key(&self, tab: &DockTab) -> String {
        let url = if tab.pane == DockPane::Browser { self.browsers.get(&tab.id).filter(|browser| !browser.agent_profile).map(|browser| browser.saved_url()).unwrap_or_default() } else { String::new() };
        let key = if tab.pinned { format!("{}{PINNED_SUFFIX}", tab.pane.key()) } else { tab.pane.key().to_string() };
        if url.is_empty() { key } else { format!("{key}{URL_SEPARATOR}{url}") }
    }

    /// The terminal panel of a Terminal tab.
    pub(crate) fn terminal_panel(&self, id: u32) -> Entity<ClaudePanel> {
        self.extra_terminals.get(&id).cloned().unwrap_or_else(|| self.claude_panel.clone())
    }

    /// Every terminal panel, main one first.
    pub(crate) fn all_terminal_panels(&self) -> Vec<Entity<ClaudePanel>> {
        std::iter::once(self.claude_panel.clone()).chain(self.extra_terminals.values().cloned()).collect()
    }

    /// Creates what a new tab needs: a blank browser, or an extra terminal panel.
    pub(crate) fn create_tab_instance(&mut self, tab: DockTab, cx: &mut Context<Self>) {
        match tab.pane {
            DockPane::Browser => {
                self.browsers.entry(tab.id).or_insert_with(|| BrowserState::blank(None));
            }
            DockPane::Terminal if tab.id != MAIN_TERMINAL_ID => {
                let hub = self.hub.clone();
                let folder = self.project_root.clone();
                self.extra_terminals.insert(tab.id, cx.new(|cx| ClaudePanel::new_extra(hub, folder, cx)));
            }
            _ => {}
        }
    }

    /// Makes the instances of tabs read from preferences. Called once at start.
    pub(crate) fn restore_dock_instances(&mut self, cx: &mut Context<Self>) {
        let urls = std::mem::take(&mut self.dock.restored_urls);
        for tab in self.dock.tabs.clone() {
            self.create_tab_instance(tab, cx);
            if let Some((_, url)) = urls.iter().find(|(id, _)| *id == tab.id) {
                if let Some(browser) = self.browsers.get_mut(&tab.id) {
                    browser.pending_url = Some(url.clone());
                }
            }
        }
    }

    /// Tells the shared views which pane is in front, so hidden ones stop working.
    pub(crate) fn sync_dock(&mut self, cx: &mut Context<Self>) {
        let git_shown = self.dock.shows(DockPane::Git);
        self.git_panel.update(cx, |panel, cx| panel.set_visible(git_shown, cx));
        if let Some(tab) = self.dock.active_tab().filter(|tab| tab.pane == DockPane::Terminal) {
            self.terminal_panel(tab.id).update(cx, |panel, cx| panel.show_tab(LeaderTab::Terminal, cx));
        }
        if let Some(tab) = self.dock.active_tab().filter(|tab| tab.pane == DockPane::Browser) {
            self.browser_shared.last_active = Some(tab.id);
        }
        self.sync_browser_visibility();
        cx.notify();
    }

    /// Opens `pane`: the open tab of its kind, or a new one.
    pub(crate) fn open_dock_pane(&mut self, pane: DockPane, cx: &mut Context<Self>) {
        match self.dock.tabs.iter().position(|tab| tab.pane == pane) {
            Some(index) => self.select_dock_index(index, cx),
            None => self.add_dock_pane(pane, cx),
        }
    }

    /// The "+" menu: Terminal and Browser always get a new tab; the others switch to their open tab.
    pub(crate) fn add_dock_pane(&mut self, pane: DockPane, cx: &mut Context<Self>) {
        if pane == DockPane::Browser && self.restore_browser_session(cx) {
            return;
        }
        let existing = self.dock.tabs.iter().position(|tab| tab.pane == pane);
        if let (Some(index), false) = (existing, pane.allows_many()) {
            return self.select_dock_index(index, cx);
        }
        let tab = self.dock.new_tab(pane);
        self.create_tab_instance(tab, cx);
        self.dock.tabs.push(tab);
        self.select_dock_index(self.dock.tabs.len() - 1, cx);
    }

    pub(crate) fn select_dock_index(&mut self, index: usize, cx: &mut Context<Self>) {
        self.dock.open = true;
        self.dock.active = index;
        self.save_dock();
        self.sync_dock(cx);
    }

    /// A shortcut or rail button: open the pane, or close the dock when that pane is already in front.
    pub(crate) fn toggle_dock_pane(&mut self, pane: DockPane, cx: &mut Context<Self>) {
        if self.dock.shows(pane) {
            self.toggle_dock(cx);
        } else {
            if !self.dock.open {
                agent::sounds::play(agent::sounds::Sound::PanelOpen);
            }
            self.open_dock_pane(pane, cx);
        }
    }

    pub(crate) fn toggle_dock(&mut self, cx: &mut Context<Self>) {
        self.dock.open = !self.dock.open;
        agent::sounds::play(if self.dock.open { agent::sounds::Sound::PanelOpen } else { agent::sounds::Sound::PanelClose });
        if !self.dock.open {
            self.dock.maximized = false;
        }
        self.save_dock();
        self.sync_dock(cx);
    }

    pub(crate) fn toggle_dock_maximized(&mut self, cx: &mut Context<Self>) {
        self.dock.maximized = !self.dock.maximized;
        self.save_dock();
        cx.notify();
    }

    pub(crate) fn select_dock_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::TabSwitch);
        self.dock.active = index;
        self.save_dock();
        self.sync_dock(cx);
    }

    pub(crate) fn close_dock_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.dock.tabs.len() {
            return;
        }
        let closed = self.dock.tabs.remove(index);
        match closed.pane {
            DockPane::Browser => {
                // Hide the native WebView2 before dropping it, or its window stays on screen.
                if let Some(browser) = self.browsers.remove(&closed.id) {
                    self.browser_shared.pending_image_drops.extend(browser.snapshot);
                    if let Some(engine) = browser.engine {
                        engine.set_visible(false);
                    }
                }
            }
            DockPane::Terminal => {
                self.extra_terminals.remove(&closed.id);
            }
            _ => {}
        }
        if self.dock.active > index || self.dock.active >= self.dock.tabs.len() {
            self.dock.active = self.dock.active.saturating_sub(1);
        }
        self.save_dock();
        self.sync_dock(cx);
    }

    pub(crate) fn on_focus_project_search(&mut self, _: &FocusProjectSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dock_pane(DockPane::Search, cx);
        self.search_panel.update(cx, |panel, cx| panel.focus_query(window, cx));
    }

    pub(crate) fn on_project_replace(&mut self, _: &crate::keymap::ProjectReplace, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dock_pane(DockPane::Search, cx);
        self.search_panel.update(cx, |panel, cx| panel.show_replace_and_focus(window, cx));
    }

    pub(crate) fn render_right_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = match self.dock.active_tab() {
            Some(DockTab { pane: DockPane::Explorer, .. }) => self.render_explorer(cx),
            Some(DockTab { pane: DockPane::Terminal, id, .. }) => {
                let server_notice = self.render_server_notice(cx).map(|notice| div().absolute().left_0().right_0().bottom_0().child(notice));
                div().relative().size_full().child(self.terminal_panel(id)).children(server_notice).into_any_element()
            }
            Some(DockTab { pane: DockPane::Browser, id, .. }) => self.render_browser_pane(id, window, cx),
            Some(DockTab { pane: DockPane::Git, .. }) => self.render_git_pane(cx),
            Some(DockTab { pane: DockPane::Search, .. }) => div().size_full().child(self.search_panel.clone()).into_any_element(),
            None => self.render_dock_launcher(window, cx),
        };
        v_flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .child(self.render_dock_strip(cx))
            .child(div().flex_1().min_h_0().w_full().overflow_hidden().child(body))
            .into_any_element()
    }

    fn render_dock_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let launcher_rows = [(DockPane::Terminal, "Terminal"), (DockPane::Explorer, "Files"), (DockPane::Git, "Source control"), (DockPane::Browser, "Browser")];
        let rows: Vec<AnyElement> = launcher_rows
            .into_iter()
            .map(|(pane, label)| {
                ui::kit::sidebar::sidebar_row(format!("dock-launch-{}", pane.key()), ui::kit::sidebar::SidebarRowSize::Default, false, window, cx)
                    .text_color(muted)
                    .child(pane.icon().text_color(muted))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_dock_pane(pane, cx)))
                    .into_any_element()
            })
            .collect();
        v_flex().size_full().items_center().justify_center().child(v_flex().w(LAUNCHER_WIDTH).gap_0p5().children(rows)).into_any_element()
    }

    /// Synara's editor view: the file tree on the left, the editor on the right with its breadcrumb and actions.
    fn render_explorer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tree = self.project_panel.clone().into_any_element();
        let editor_column = self.render_editor_column(cx);
        self.render_side_by_editor("explorer-row", tree, editor_column, cx)
    }

    /// Git pane: the changes list alone, or beside the open diff like Zed's git panel and editor.
    fn render_git_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.git_diffs.is_showing() {
            return div().size_full().child(self.git_panel.clone()).into_any_element();
        }
        let panel = self.git_panel.clone().into_any_element();
        let editor_column = self.render_editor_column(cx);
        self.render_side_by_editor("git-row", panel, editor_column, cx)
    }

    fn render_side_by_editor(&mut self, id: &'static str, side: AnyElement, editor_column: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .id(id)
            .relative()
            .size_full()
            .child(crate::explorer_resize::row_probe())
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag_tree_width(event.position.x, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.stop_tree_drag()))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.stop_tree_drag()))
            .child(div().w(crate::explorer_resize::tree_width()).flex_none().h_full().overflow_hidden().child(side))
            .child(self.render_tree_divider(cx))
            .child(div().flex_1().min_w_0().h_full().overflow_hidden().child(editor_column))
            .into_any_element()
    }

    fn render_editor_column(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let has_files = self.editor_pane.read(cx).has_files();
        let editor_column = if let Some(diff) = self.git_diffs.active_view().filter(|_| self.git_diffs.is_showing()) {
            v_flex().size_full().child(self.render_file_strip(cx)).child(div().flex_1().min_h_0().w_full().overflow_hidden().child(diff)).into_any_element()
        } else if has_files {
            let path_row = self.render_path_row(cx);
            let outline = self.render_outline_column(cx);
            let live_banner = self.render_live_banner(cx);
            let editor_with_outline = h_flex().flex_1().min_h_0().w_full().child(div().flex_1().min_w_0().h_full().overflow_hidden().child(self.editor_pane.clone())).children(outline);
            v_flex()
                .relative()
                .size_full()
                .child(crate::editor_header::editor_width_probe())
                .child(self.render_file_strip(cx))
                .children(path_row)
                .children(live_banner)
                .child(editor_with_outline)
                .into_any_element()
        } else if !self.git_diffs.is_empty() {
            v_flex().size_full().child(self.render_file_strip(cx)).into_any_element()
        } else {
            v_flex()
                .size_full()
                .child(div().flex_1().flex().items_center().justify_center().child(ui::muted_row("Pick a file in the tree to open it.", cx)))
                .into_any_element()
        };
        editor_column
    }
}
