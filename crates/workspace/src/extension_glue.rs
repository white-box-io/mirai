//! VS Code extensions in the window (see the `ext_host_ui` crate): an activity bar icon per contributed view
//! container, its webview views in the side bar, webview panels as tabs, and what extensions ask the window to do.

use std::cell::RefCell;
use std::path::PathBuf;

use ext_host_ui::{ExtHost, ExtHostEvent, HostStatus, ViewContainer};
use gpui_kit::*;

use crate::drawer::{loading_note, side_header, state_note};
use crate::{MiraiWindow, Page};

thread_local! {
    /// (noted version, first folder, folders) per first folder (the window's project, each dock tab's): worked out
    /// again only when the noted folders change, not every frame.
    static IDE_FOLDERS: RefCell<Vec<(u64, String, Vec<PathBuf>)>> = const { RefCell::new(Vec::new()) };
}

/// `first`, then each project where Mirai's agents and terminals work (`paths::ide`), newest first.
/// The Claude Code extension lists these folders in its lock file, and a `claude` working in one of them then opens
/// files in Mirai instead of a VS Code that has the project open. Folders of no known project (a home folder, a
/// drive) stay out, because extensions index every workspace folder.
fn folders_with_agent_projects(hub: &hub::HubHandle, first: &str) -> Vec<PathBuf> {
    let (version, noted) = paths::ide::noted_folders();
    IDE_FOLDERS.with(|cache| {
        if let Some((_, _, folders)) = cache.borrow().iter().find(|(cached_version, cached_first, _)| *cached_version == version && cached_first == first) {
            return folders.clone();
        }
        let mut projects: Vec<String> = vec![first.to_string()];
        {
            let hub = hub.read();
            for folder in &noted {
                let Some((project, _)) = hub.project_for_folder(&folder.to_string_lossy()) else { continue };
                if !projects.iter().any(|known| agent::projects::same_folder(known, &project)) {
                    projects.push(project);
                }
            }
        }
        let folders: Vec<PathBuf> = projects.into_iter().map(PathBuf::from).collect();
        let mut cache = cache.borrow_mut();
        cache.retain(|(cached_version, cached_first, _)| *cached_version == version && cached_first != first);
        cache.push((version, first.to_string(), folders.clone()));
        folders
    })
}

impl MiraiWindow {
    /// The open project first: it names the workspace and keeps the extensions' storage (`workspace_id`).
    fn project_folders(&self) -> Vec<PathBuf> {
        if self.project_root.is_empty() { Vec::new() } else { folders_with_agent_projects(&self.hub, &self.project_root) }
    }

    /// Each render: the shared host runs for the open project, and only the webviews in sight show, of every host.
    pub(crate) fn sync_ext_webviews(&mut self, window: &Window, cx: &mut Context<Self>) {
        let folders = self.project_folders();
        // Native webviews draw above everything, so they hide while something covers them. They stay "visible" to
        // their extensions meanwhile (as in VS Code, where the settings or a quick pick don't hide an editor); the
        // hidden flag only keeps the native window down when its pane paints.
        let covered = self.settings_modal_open() || self.drawer.is_some() || self.all_ext_hosts().iter().any(|host| host.read(cx).quick_input_open()) || self.ext_drag_active(cx);
        let views: Vec<String> = self.ext_views_in_sight(cx).into_iter().filter_map(|index| self.ext_container(index as usize, cx)).flat_map(|container| shown_view_ids(&self.ext_host, &container, cx)).collect();
        let panel = match self.page {
            Page::ExtPanel(index) => self.ext_panel(index).cloned(),
            _ => None,
        };
        let panels_of = |host: &Entity<ExtHost>| -> Vec<String> { panel.iter().filter(|(owner, _)| owner == host).map(|(_, handle)| handle.clone()).collect() };
        let dock_shows = self.visible_panels().contains(&crate::PanelKind::Dock);
        for tab in &self.dock_ext_tabs {
            let Some(host) = &tab.host else { continue };
            // A tab's host (the Claude Code panel) writes a lock file too: it gets the agents' projects after its own.
            if !tab.folder.is_empty() && matches!(host.read(cx).status, HostStatus::Running | HostStatus::Starting) {
                let folders = folders_with_agent_projects(&self.hub, &tab.folder);
                host.update(cx, |host_state, cx| host_state.ensure_started(folders, cx));
            }
            let in_sight = dock_shows && self.dock_ext == Some(tab.id);
            let container = host.read(cx).contributions.containers.iter().find(|container| in_sight && container.id == tab.container).cloned();
            let views = container.map(|container| shown_view_ids(host, &container, cx)).unwrap_or_default();
            host.update(cx, |host_state, _| host_state.keep_showing(&views, &panels_of(host)));
        }
        let panels = panels_of(&self.ext_host);
        let window_id = window.window_handle().window_id();
        self.ext_host.update(cx, |host, cx| {
            host.ensure_started(folders, cx);
            host.set_hidden(window_id, covered);
            host.keep_showing(&views, &panels);
        });
    }

    /// The contributed containers whose `when` holds and that have a view to show.
    pub(crate) fn ext_containers(&self, cx: &App) -> Vec<(usize, ViewContainer)> {
        // Worked out by the host when context keys change; this runs every frame.
        let host = self.ext_host.read(cx);
        host.visible_containers().iter().filter_map(|&index| host.contributions.containers.get(index).map(|container| (index, container.clone()))).collect()
    }

    fn ext_container(&self, index: usize, cx: &App) -> Option<ViewContainer> {
        self.ext_host.read(cx).contributions.containers.get(index).cloned()
    }

    /// A container in the side bar or the bottom panel: its title with the move menu, then each view.
    pub(crate) fn render_ext_container(&mut self, index: u16, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(container) = self.ext_container(index as usize, cx) else { return div().into_any_element() };
        let header = side_header(container.title.clone(), cx).child(self.ext_place_menu(index, cx));
        let body = self.render_ext_container_body(index, window, cx);
        div().size_full().flex().flex_col().child(header).child(div().flex_1().min_h_0().child(body)).into_any_element()
    }

    pub(crate) fn render_ext_container_body(&mut self, index: u16, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(container) = self.ext_container(index as usize, cx) else { return div().into_any_element() };
        let host = self.ext_host.clone();
        self.render_container_views(&host, &container, window, cx)
    }

    /// Each view of a container in `host`, sharing the height (a webview fills its share).
    pub(crate) fn render_container_views(&self, host: &Entity<ExtHost>, container: &ViewContainer, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let context = host.read(cx).context_keys();
        let views: Vec<_> = container.views.iter().filter(|view| ext_host_ui::when::holds(&view.when, &context)).cloned().collect();
        if views.is_empty() {
            // The extension sets the context its views wait for once it runs.
            return match &host.read(cx).status {
                ext_host_ui::HostStatus::Off(reason) => state_note("warning", format!("{} is not running: {reason}.", container.title), None, cx).into_any_element(),
                _ => loading_note(format!("Loading {}…", container.title), cx).into_any_element(),
            };
        }
        let muted = ::theme::palette(cx).text_muted;
        let bodies: Vec<AnyElement> = views
            .iter()
            .map(|view| {
                let body = if view.webview {
                    host.update(cx, |host, cx| host.render_view_body(&view.id, &view.name, window, cx))
                } else {
                    div().p_3().text_size(ui::kit::tokens::text_ui(cx)).text_color(muted).child(format!("{} (tree views come later)", view.name)).into_any_element()
                };
                div().flex_1().min_h_0().w_full().child(body).into_any_element()
            })
            .collect();
        div().size_full().flex().flex_col().children(bodies).into_any_element()
    }

    /// The open webview panel `index`: its host and handle.
    fn ext_panel(&self, index: u32) -> Option<&(Entity<ExtHost>, String)> {
        self.ext_panels.get(index as usize)?.as_ref()
    }

    /// A webview panel's tab body.
    pub(crate) fn render_ext_panel(&mut self, index: u32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((host, handle)) = self.ext_panel(index).cloned() else { return div().into_any_element() };
        host.update(cx, |host, cx| host.render_panel_body(&handle, window, cx))
    }

    /// The title of a panel's tab.
    pub(crate) fn ext_panel_title(&self, index: u32, cx: &App) -> String {
        self.ext_panel(index).and_then(|(host, handle)| host.read(cx).panel_title(handle)).filter(|title| !title.is_empty()).unwrap_or_else(|| "Extension".to_string())
    }

    /// The user closed a panel's tab.
    pub(crate) fn close_ext_panel(&mut self, index: u32, cx: &mut Context<Self>) {
        if let Some((host, handle)) = self.ext_panel(index).cloned() {
            host.update(cx, |host, cx| host.close_panel(&handle, cx));
        }
    }

    /// An extension tab closed: its panels' tabs go with it.
    pub(crate) fn close_panels_of(&mut self, host: &Entity<ExtHost>, cx: &mut Context<Self>) {
        for index in 0..self.ext_panels.len() {
            if self.ext_panels[index].as_ref().is_some_and(|(owner, _)| owner == host) {
                self.drop_ext_panel(index, cx);
            }
        }
    }

    fn drop_ext_panel(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_pages.retain(|page| *page != Page::ExtPanel(index as u32));
        if self.page == Page::ExtPanel(index as u32) {
            self.show_page(Page::Thread, cx);
        }
        // Keep the index taken, so other panel tabs keep theirs.
        self.ext_panels[index] = None;
    }

    fn ext_panel_index(&self, host: &Entity<ExtHost>, handle: &str) -> Option<usize> {
        self.ext_panels.iter().position(|panel| panel.as_ref().is_some_and(|(owner, open)| owner == host && open == handle))
    }

    pub(crate) fn on_ext_host_event(&mut self, host: &Entity<ExtHost>, event: &ExtHostEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_ext_terminal_event(event, window, cx) || self.on_ext_task_event(host, event, window, cx) || self.on_ext_debug_event(host, event, cx) {
            return;
        }
        match event {
            ExtHostEvent::OpenFile { path, line, .. } => self.open_file_at(path.clone(), *line, window, cx),
            ExtHostEvent::OpenDiff { left, right, title } => {
                let (Ok(left_text), Ok(right_text)) = (std::fs::read_to_string(left), std::fs::read_to_string(right)) else { return };
                let rows = office::side_by_side::align_lines(&left_text, &right_text);
                self.open_git_diff_tab(title.clone(), rows, window, cx);
            }
            ExtHostEvent::RevealContainer(id) => {
                let index = self.ext_host.read(cx).contributions.containers.iter().position(|container| &container.id == id);
                if let Some(index) = index {
                    self.reveal_ext_container(index as u16, cx);
                }
            }
            ExtHostEvent::OpenPanel(handle) => {
                let index = match self.ext_panel_index(host, handle) {
                    Some(index) => index,
                    None => {
                        self.ext_panels.push(Some((host.clone(), handle.clone())));
                        self.ext_panels.len() - 1
                    }
                };
                self.show_page(Page::ExtPanel(index as u32), cx);
            }
            ExtHostEvent::ClosePanel(handle) => {
                if let Some(index) = self.ext_panel_index(host, handle) {
                    self.drop_ext_panel(index, cx);
                }
            }
            ExtHostEvent::CreateTerminal { .. } | ExtHostEvent::TerminalSendText { .. } | ExtHostEvent::TerminalShow(_) | ExtHostEvent::TerminalDispose(_) => {}
            ExtHostEvent::FetchTasks { .. } | ExtHostEvent::RunTask { .. } | ExtHostEvent::StopTask { .. } => {}
            ExtHostEvent::StartDebugging { .. } | ExtHostEvent::StopDebugging { .. } => {}
            ExtHostEvent::ApplyTextEdits { req, edit } => {
                let applied = self.editor_pane.update(cx, |pane, cx| pane.apply_extension_edit(edit, window, cx));
                host.read(cx).answer_workspace_edit(*req, applied);
            }
            ExtHostEvent::Changed => {
                self.run_ext_test_hooks(cx);
                self.refresh_extension_tasks_if_new(cx);
                self.merge_extension_tests(cx);
                cx.notify();
            }
        }
    }

    /// For testing without clicks: `MIRAI_EXT_REVEAL=<container id>` shows that container once it is there, and
    /// `MIRAI_EXT_RUN=<command id>` runs that command once extensions registered it.
    fn run_ext_test_hooks(&mut self, cx: &mut Context<Self>) {
        static REVEALED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(id) = std::env::var("MIRAI_EXT_REVEAL")
            && !REVEALED.load(std::sync::atomic::Ordering::SeqCst)
            && let Some(index) = self.ext_host.read(cx).contributions.containers.iter().position(|container| container.id == id)
        {
            REVEALED.store(true, std::sync::atomic::Ordering::SeqCst);
            self.reveal_ext_container(index as u16, cx);
        }
        if let Ok(command) = std::env::var("MIRAI_EXT_RUN") {
            let registered = self.ext_host.read(cx).command_registered(&command);
            if registered && !RAN.swap(true, std::sync::atomic::Ordering::SeqCst) {
                self.ext_host.update(cx, |host, cx| host.run_command(&command, Vec::new(), cx));
            }
        }
    }
}

/// The webview views of `container` whose `when` holds in `host`.
fn shown_view_ids(host: &Entity<ExtHost>, container: &ViewContainer, cx: &App) -> Vec<String> {
    let context = host.read(cx).context_keys();
    container.views.iter().filter(|view| view.webview && ext_host_ui::when::holds(&view.when, &context)).map(|view| view.id.clone()).collect()
}

/// An extension container's icon at `size`: its own SVG in `color`, its picture as a mask in `color` (as VS Code
/// draws activity bar icons), the picture itself when it has no transparency, or the blocks icon.
pub(crate) fn ext_activity_icon(path: Option<&std::path::Path>, color: Hsla, size: Pixels) -> AnyElement {
    let tinted = |path: &std::path::Path| svg().path(SharedString::from(format!("disk:{}", path.display()))).size(size).text_color(color).flex_shrink_0().into_any_element();
    match path {
        Some(path) if is_svg(path) => tinted(path),
        Some(path) => match crate::ext_icon_mask::mask_for(path) {
            Some(mask) => tinted(&mask),
            None => img(path.to_path_buf()).size(size).into_any_element(),
        },
        None => ui::mirai_icon("zed-blocks").size(size).text_color(color).into_any_element(),
    }
}

fn is_svg(path: &std::path::Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}
