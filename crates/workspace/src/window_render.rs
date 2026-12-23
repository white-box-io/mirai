use super::*;

impl Render for MiraiWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.remember_view();
        self.apply_settings_if_changed(window, cx);
        self.claude_panel.read(cx).page_thread.replace(None);
        let window_view = cx.entity();
        cx.defer(move |cx| window_view.update(cx, |this, cx| this.sync_page_thread(cx)));
        self.prune_thread_tabs();
        self.sync_project_root(window, cx);
        self.tick_project_focus();
        self.ensure_bottom_terminal(cx);
        self.toast_new_notice(window, cx);
        self.check_team_mentions();
        let theme = cx.theme().clone();
        let sidebar = self.render_side_bar(window, cx);
        let middle = self.render_middle_area(window, cx);
        let panels = self.visible_panels();
        let layout_id = Self::layout_id(&panels);
        let saved = |width: f32, default: Pixels| if width > 0.0 { width } else { f32::from(default) };
        let mut side_panels: Vec<(PanelKind, f32)> = panels
            .iter()
            .filter_map(|kind| match kind {
                PanelKind::Sidebar => Some((*kind, saved(self.sidebar_width, theme::sizes::SIDEBAR_WIDTH))),
                PanelKind::Dock => Some((*kind, saved(self.claude_panel_width, theme::sizes::CLAUDE_PANEL_WIDTH))),
                _ => None,
            })
            .collect();
        fit_side_panels(f32::from(window.viewport_size().width), &mut side_panels);
        self.sync_panel_sizes(&panels, &side_panels, window, cx);
        let fitted = |wanted: PanelKind| side_panels.iter().find(|(kind, _)| *kind == wanted).map(|(_, width)| px(*width));
        let squeezed = |kind: PanelKind| fitted(kind).is_some_and(|width| f32::from(width) < panel_min_width(kind));
        let sidebar_width = fitted(PanelKind::Sidebar).unwrap_or(theme::sizes::SIDEBAR_WIDTH);
        let dock_width = fitted(PanelKind::Dock).unwrap_or(theme::sizes::CLAUDE_PANEL_WIDTH);
        let middle = self.with_bottom_panel(middle, window, cx);
        self.sync_browser_visibility();
        if !panels.contains(&PanelKind::Middle) || !self.showing_file(cx) || self.drawer.is_some() {
            self.editor_pane.update(cx, |pane, cx| pane.hide_media_overlays(cx));
        }
        // The chat panel: the open thread with its tabs (chats and terminal threads).
        // Extension views moved to the right open as more tabs in the same row; the active one shows here instead.
        self.keep_dock_ext_tabs(cx);
        self.follow_dock_project(cx);
        let dock_ext = self.dock_ext;
        let dock = self.chat_open.then(|| match dock_ext {
            Some(id) => self.render_dock_ext(id, window, cx),
            None => self.render_thread_page(window, cx).into_any_element(),
        });
        let (mut sidebar, mut middle, mut dock) = (Some(sidebar), Some(middle), dock);
        // Panels already draw their own border; the handle stays invisible so the 3 px gap shows no extra line.
        let invisible_handle: std::rc::Rc<dyn Fn(&_, &mut Window, &mut App) -> Option<AnyElement>> = std::rc::Rc::new(|_, _, _| Some(div().into_any_element()));
        let mut layout = h_resizable(layout_id).with_handle_appearance(invisible_handle).with_state(&self.main_layout_state).on_resize(cx.listener({
            let panels = panels.clone();
            move |this, state: &Entity<gpui_kit::component::resizable::ResizableState>, window, cx| {
                let sizes = state.read(cx).sizes().clone();
                this.remember_panel_widths(&sizes, &panels, f32::from(window.viewport_size().width), cx);
            }
        }));
        for kind in &panels {
            let panel = match kind {
                PanelKind::Sidebar => resizable_panel().size(sidebar_width).fixed().child(Self::inset_card(sidebar.take(), cx)),
                PanelKind::Middle => resizable_panel().child(Self::inset_card(Some(div().size_full().min_w_0().overflow_hidden().probe("middle", "panel", "").children(middle.take()).into_any_element()), cx)),
                PanelKind::Dock => resizable_panel().size(dock_width).fixed().child(Self::inset_card(dock.take(), cx)),
            }
            .size_range(if squeezed(*kind) { px(SQUEEZED_PANEL_WIDTH)..Self::panel_size_range(*kind).end } else { Self::panel_size_range(*kind) });
            layout = layout.child(panel);
        }
        let ext_hosts = self.all_ext_hosts();
        let ext_notices: Vec<AnyElement> = ext_hosts.iter().flat_map(|host| host.update(cx, |host, cx| host.notice_cards(cx))).collect();
        let ext_quick_input = ext_hosts.iter().find_map(|host| host.update(cx, |host, cx| host.render_quick_input(window, cx)));
        v_flex()
            .id("mirai-window")
            .key_context(keymap::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_new_thread))
            .on_action(cx.listener(Self::on_open_settings))
            .on_action(cx.listener(Self::on_open_accounts))
            .on_action(cx.listener(Self::on_open_usage))
            .on_action(cx.listener(Self::on_open_database))
            .on_action(cx.listener(Self::on_record_window))
            .on_action(cx.listener(Self::on_stop_window_recording))
            .on_action(cx.listener(Self::on_open_todo))
            .on_action(cx.listener(Self::on_open_multi_work_mode))
            .on_action(cx.listener(Self::on_open_brain))
            .on_action(cx.listener(Self::on_open_extensions))
            .on_action(cx.listener(Self::on_queue_prompt))
            .on_action(cx.listener(Self::on_improve_prompt))
            .on_action(cx.listener(Self::on_open_command_palette))
            .on_action(cx.listener(Self::on_show_shortcuts))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_open_file_finder))
            .on_action(cx.listener(Self::on_go_to_line))
            .on_action(cx.listener(Self::on_toggle_problems))
            .on_action(cx.listener(Self::on_debug_continue))
            .on_action(cx.listener(Self::on_debug_pause))
            .on_action(cx.listener(Self::on_debug_step_over))
            .on_action(cx.listener(Self::on_debug_step_in))
            .on_action(cx.listener(Self::on_debug_step_out))
            .on_action(cx.listener(Self::on_debug_restart))
            .on_action(cx.listener(Self::on_debug_stop))
            .on_action(cx.listener(Self::on_open_recent_projects))
            .on_action(cx.listener(Self::on_go_to_definition_at_cursor))
            .on_action(cx.listener(Self::on_find_references))
            .on_action(cx.listener(Self::on_find_all_references))
            .on_action(cx.listener(Self::on_show_callers))
            .on_action(cx.listener(Self::on_show_type_hierarchy))
            .on_action(cx.listener(Self::on_rename_symbol))
            .on_action(cx.listener(Self::on_quick_fix))
            .on_action(cx.listener(Self::on_format_document))
            .on_action(cx.listener(Self::on_ask_ai_about_selection))
            .on_action(cx.listener(Self::on_inline_ai_edit))
            .on_action(cx.listener(Self::on_focus_project_search))
            .on_action(cx.listener(Self::on_project_replace))
            .on_action(cx.listener(Self::on_go_to_symbol))
            .on_action(cx.listener(Self::on_go_to_workspace_symbol))
            .on_action(cx.listener(Self::on_toggle_outline))
            .on_action(cx.listener(Self::on_focus_composer))
            .on_action(cx.listener(Self::on_toggle_claude_panel))
            .on_action(cx.listener(Self::on_toggle_chat_panel))
            .on_action(cx.listener(Self::on_show_source_control))
            .on_action(cx.listener(Self::on_open_server_terminal))
            .on_action(cx.listener(Self::on_deploy_changes))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_toggle_project_panel))
            .on_action(cx.listener(Self::on_save_file))
            .on_action(cx.listener(Self::on_close_file))
            .on_action(cx.listener(Self::on_reopen_closed_tab))
            .on_action(cx.listener(Self::on_cycle_recent_file))
            .on_action(cx.listener(Self::on_toggle_split))
            .on_action(cx.listener(Self::on_split_down))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_reload_keybindings))
            .on_action(cx.listener(Self::on_open_keybindings_file))
            .on_action(cx.listener(Self::on_run_task))
            .on_action(cx.listener(Self::on_run_build_task))
            .on_action(cx.listener(Self::on_stop_task))
            .on_action(cx.listener(Self::on_start_from_issue))
            .on_action(cx.listener(Self::on_show_thread))
            .on_action(cx.listener(Self::on_previous_thread_tab))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.save_layout_if_changed()))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.take_focus_from_browsers()))
            .relative()
            .size_full()
            .bg(ui::synara::shell_bg(cx))
            .text_color(theme.foreground)
            .child(self.render_title_bar(self.show_sidebar.then(|| theme::sizes::ACTIVITY_BAR_WIDTH + sidebar_width), window, cx))
            .child(
                // One layout state per panel set (see layout_id): hiding a panel must not hand its width to another.
                div().flex().flex_row().flex_1().min_h_0().child(self.render_activity_bar(cx)).child(div().flex_1().min_w_0().h_full().child(layout)),
            )
            .child(self.render_status_bar(window, cx))
            .children(super::agent_cursor::render_agent_cursor())
            .when(self.notice_center.is_open(), |root| root.child(self.render_notification_panel(cx)))
            .children(self.render_mention_toast(cx))
            .children(ext_host_ui::notice_stack(ext_notices))
            .children(ext_quick_input)
            .children(self.render_drawer(window, cx))
            .children(self.render_settings_modal(window, cx))
            .children(self.render_onboarding(window, cx))
            .children(self.render_splash(cx))
            .children(self.render_ext_drop_zones(cx))
            .child(browser_overlay::sentinel(cx.entity().downgrade()))
    }
}
