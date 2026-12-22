use super::*;

const PANEL_SYNC_TRIES: u32 = 30;
/// A dropped edge this close to a snap point lands on it; anywhere else it stays where it was dropped.
const SNAP_DISTANCE: f32 = 12.;

fn snap_width(width: f32, snap_points: &[f32]) -> f32 {
    snap_points.iter().copied().find(|point| (width - point).abs() <= SNAP_DISTANCE).unwrap_or(width)
}

impl MiraiWindow {
    /// Puts the live split at the widths the window fits. A resizable panel keeps the size it was first given,
    /// so a width fitted to an early, smaller window would stick at the wrong size after the window grows.
    /// Only when the fitted widths change (window resize, panel shown, width saved), so a drag is not snapped back.
    pub(super) fn sync_panel_sizes(&self, panels: &[PanelKind], fitted: &[(PanelKind, f32)], window: &mut Window, cx: &mut Context<Self>) {
        let applied: Vec<(PanelKind, f32)> = panels.iter().filter_map(|kind| fitted.iter().find(|(fitted_kind, _)| fitted_kind == kind).copied()).collect();
        if *self.applied_panel_widths.borrow() != applied {
            *self.applied_panel_widths.borrow_mut() = applied;
            self.panel_sync_tries.set(0);
        }
        // A few frames to settle (the window is maximized after the first frame); then a drag is left alone.
        if self.panel_sync_tries.get() >= PANEL_SYNC_TRIES {
            return;
        }
        self.panel_sync_tries.set(self.panel_sync_tries.get() + 1);
        let mut corrections = Vec::new();
        {
            let live = self.main_layout_state.read(cx);
            for (index, kind) in panels.iter().enumerate() {
                let Some((_, wanted)) = fitted.iter().find(|(wanted_kind, _)| wanted_kind == kind) else { continue };
                let Some(current) = live.sizes().get(index) else { continue };
                if (f32::from(*current) - wanted).abs() > 1.0 {
                    corrections.push((index, *wanted));
                }
            }
        }
        for (index, wanted) in corrections {
            self.main_layout_state.update(cx, |state, cx| state.resize_panel(index, px(wanted), window, cx));
        }
    }

    /// Called after a panel edge moves: keeps the widths for next time. Panels never close on their own;
    /// each stops at its smallest width (see `panel_min_width`).
    pub(super) fn remember_panel_widths(&mut self, sizes: &[Pixels], panels: &[PanelKind], window_width: f32, cx: &mut Context<Self>) {
        if self.dock.maximized && self.page == Page::Thread {
            return;
        }
        for (kind, size) in panels.iter().zip(sizes) {
            let width = f32::from(*size);
            match kind {
                PanelKind::Sidebar => self.sidebar_width = snap_width(width, &[f32::from(theme::sizes::SIDEBAR_WIDTH)]),
                PanelKind::Dock => self.claude_panel_width = snap_width(width, &[f32::from(theme::sizes::CLAUDE_PANEL_WIDTH), window_width / 2., window_width / 3., window_width * 2. / 3.]),
                PanelKind::Middle => {}
            }
        }
        self.layout_unsaved = true;
        self.schedule_layout_save(cx);
    }

    /// Saves the layout shortly after the last change, so a drag writes once.
    pub(crate) fn schedule_layout_save(&mut self, cx: &mut Context<Self>) {
        self.layout_save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
            let _ = this.update(cx, |this, _| this.save_layout_if_changed());
        }));
    }

    pub(crate) fn save_layout_if_changed(&mut self) {
        if !self.layout_unsaved {
            return;
        }
        self.layout_unsaved = false;
        self.save_layout_now();
    }

    /// Writes everything except the window frame (the bounds observer owns that).
    pub(crate) fn save_layout_now(&self) {
        layout_state::LayoutState::update(|state| {
            state.sidebar_width = self.sidebar_width;
            state.sidebar_hidden = !self.show_sidebar;
            state.dock_width = self.claude_panel_width;
            state.dock_hidden = false;
            state.dock_maximized = self.dock.maximized;
            state.dock_tabs = self.dock_tab_keys();
            state.dock_active = self.saved_dock_active();
            state.problems_open = false;
            state.problems_height = self.problems_height;
            state.thread_info_open = self.show_thread_info;
            state.side_view = self.side_view.key().to_string();
            state.bottom_open = self.bottom_open;
            state.bottom_tab = self.bottom_tab.key().to_string();
            state.bottom_terminal = self.bottom_terminal;
            state.chat_hidden = !self.chat_open;
        });
    }

    pub(super) fn panel_size_range(kind: PanelKind) -> std::ops::Range<Pixels> {
        px(panel_min_width(kind))..px(if kind == PanelKind::Dock { 2400. } else if kind == PanelKind::Middle { 10_000. } else { 900. })
    }

    /// Side bar, editor area, chat. `PanelKind::Dock` is the chat panel; `dock_on_left` puts it left of the editor.
    pub(super) fn visible_panels(&self) -> Vec<PanelKind> {
        if self.dock.maximized && self.page == Page::Thread {
            return vec![PanelKind::Middle];
        }
        let mut panels = Vec::new();
        if self.show_sidebar {
            panels.push(PanelKind::Sidebar);
        }
        let chat_on_left = self.dock_on_left;
        if self.chat_open && chat_on_left {
            panels.push(PanelKind::Dock);
        }
        panels.push(PanelKind::Middle);
        if self.chat_open && !chat_on_left {
            panels.push(PanelKind::Dock);
        }
        panels
    }

    pub(super) fn layout_id(panels: &[PanelKind]) -> String {
        let names: Vec<&str> = panels
            .iter()
            .map(|kind| match kind {
                PanelKind::Sidebar => "side",
                PanelKind::Middle => "middle",
                PanelKind::Dock => "dock",
            })
            .collect();
        format!("mirai-layout-{}", names.join("-"))
    }

    /// One panel as an inset card: content surface, hairline border, small radius, a 3 px gap to its neighbours.
    pub(super) fn inset_card(content: Option<AnyElement>, cx: &App) -> Div {
        div().size_full().min_w_0().pr(ui::synara::INSET_GAP).pb(ui::synara::INSET_GAP).child(
            div()
                .size_full()
                .min_w_0()
                .overflow_hidden()
                .rounded(ui::synara::INSET_RADIUS)
                .border_1()
                .border_color(ui::synara::inset_border(cx))
                .bg(cx.theme().background)
                .children(content),
        )
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        agent::sounds::play(if self.show_sidebar { agent::sounds::Sound::PanelOpen } else { agent::sounds::Sound::PanelClose });
        self.save_layout_now();
        cx.notify();
    }

    /// Saves the open page and thread when they change, so the next start opens the same view.
    pub(super) fn remember_view(&mut self) {
        if self.new_terminal_page_selected() || self.new_team_page_selected() {
            return;
        }
        let view = (page_name(self.page).to_string(), self.selected_thread.clone().unwrap_or_default());
        if view == self.remembered_view {
            return;
        }
        let mut preferences = agent::store::load_preferences();
        (preferences.open_page, preferences.open_thread) = view.clone();
        agent::store::save_preferences(&preferences);
        self.remembered_view = view;
    }

    /// The editor area: the editor, a browser or a page, under one strip of tabs (shown once there is more
    /// than the editor to switch to).
    pub(super) fn middle(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.note_open_page();
        self.sync_ext_webviews(window, cx);
        let body = match self.page {
            Page::Thread => self.render_right_dock(window, cx),
            Page::Usage => self.render_usage_page(cx).into_any_element(),
            Page::Database => self.render_database_page(window, cx).into_any_element(),
            Page::Todo => self.todo.clone().into_any_element(),
            Page::Extensions => self.extensions.clone().into_any_element(),
            Page::Git => self.git_graph.clone().into_any_element(),
            Page::Brain => self.brain_view.clone().into_any_element(),
            Page::Settings(_) => div().into_any_element(),
            Page::ExtPanel(number) => self.render_ext_panel(number, window, cx),
        };
        // The strip with Editor, + and maximize always shows, even with only files open.
        gpui_kit::component::v_flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .child(self.render_dock_strip(cx))
            .child(div().flex_1().min_h_0().w_full().overflow_hidden().child(ui::motion::page_enter(
                div().size_full().child(body),
                ElementId::Name(format!("middle-page-{}", super::window_pages::page_name(self.page)).into()),
            )))
            .into_any_element()
    }
}
