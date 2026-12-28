use super::*;

/// Room above the first line of code.
pub(crate) const FIRST_LINE_GAP: Pixels = px(8.);

impl Render for EditorPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.reload_changed_markdown(window, cx);
        self.reload_changed_files(window, cx);
        self.ensure_split_mirror(window, cx);
        self.request_blame(cx);
        let background = cx.theme().background;
        let overlay = match &self.overlay {
            Some(Overlay::Rename(rename)) => Some(symbol_actions::render_rename_box(rename, cx).into_any_element()),
            Some(Overlay::References(list)) => Some(render_references(list, cx).into_any_element()),
            Some(Overlay::AiPrompt(prompt)) => Some(inline_ai::render_ai_prompt(prompt, cx)),
            Some(Overlay::Wrap(prompt)) => Some(emmet_wrap::render_wrap_box(prompt, cx)),
            None => None,
        };
        let active = self.active;
        let body = match self.files.get(active) {
            Some(file) if file.loading && !file.loading_note_shown => div().flex_1().into_any_element(),
            Some(file) if file.loading => render_file_loader(&file.path, cx),
            Some(file) if file.markdown_view => {
                let cached = self.markdown_text.borrow().as_ref().filter(|(editor_id, _)| *editor_id == file.editor.entity_id()).map(|(_, text)| text.clone());
                let text = cached.unwrap_or_else(|| {
                    let text = SharedString::from(file.editor.read(cx).value().to_string());
                    *self.markdown_text.borrow_mut() = Some((file.editor.entity_id(), text.clone()));
                    text
                });
                self.render_markdown_view("markdown-view", &text)
            }
            Some(file) if let Some(media) = &file.media => media.clone().into_any_element(),
            Some(file) => {
                let lines = if file.heavy || !self.minimap_on { Default::default() } else { self.minimap.lines_for(file.editor.entity_id().as_u64(), file.revision, file.editor.read(cx)) };
                let font_size = self.options.effective_font_size();
                let editor = Editor::new(&file.editor)
                    .disabled(file.read_only || file.large_readonly)
                    .bordered(false)
                    .p_0()
                    .h(relative(1.))
                    .font_family(self.options.effective_font_family())
                    .text_size(px(font_size))
                    .line_height(self.options.effective_line_height());
                let rulers = self.render_rulers(window, cx);
                let focus_handle = file.editor.read(cx).focus_handle(cx);
                let read_only = file.read_only;
                let menu_pane = cx.entity().downgrade();
                let body = div().id("editor-body");
                self.with_daily_actions(body, cx)
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .min_w_0()
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        if event.modifiers.control && this.options.mouse_wheel_zoom {
                            this.zoom_with_wheel(f32::from(event.delta.pixel_delta(window.line_height()).y), cx);
                            cx.stop_propagation();
                        }
                    }))
                    .on_action(cx.listener(|this, _: &DuplicateSelection, window, cx| this.duplicate_selection(window, cx)))
                    .on_action(cx.listener(|this, _: &crate::ToggleLineComment, window, cx| this.run_line_command(crate::line_commands::LineCommand::LineComment, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::ToggleBlockComment, window, cx| this.run_line_command(crate::line_commands::LineCommand::BlockComment, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::MoveLinesUp, window, cx| this.run_line_command(crate::line_commands::LineCommand::Move(true), window, cx)))
                    .on_action(cx.listener(|this, _: &crate::MoveLinesDown, window, cx| this.run_line_command(crate::line_commands::LineCommand::Move(false), window, cx)))
                    .on_action(cx.listener(|this, _: &crate::CopyLinesUp, window, cx| this.run_line_command(crate::line_commands::LineCommand::Copy(true), window, cx)))
                    .on_action(cx.listener(|this, _: &crate::CopyLinesDown, window, cx| this.run_line_command(crate::line_commands::LineCommand::Copy(false), window, cx)))
                    .on_action(cx.listener(|this, _: &crate::DeleteLines, window, cx| this.run_line_command(crate::line_commands::LineCommand::Delete, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::InsertLineAbove, window, cx| this.run_line_command(crate::line_commands::LineCommand::InsertAbove, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::JoinLines, window, cx| this.run_line_command(crate::line_commands::LineCommand::Join, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::SortLinesAscending, window, cx| this.run_line_command(crate::line_commands::LineCommand::Sort(false), window, cx)))
                    .on_action(cx.listener(|this, _: &crate::SortLinesDescending, window, cx| this.run_line_command(crate::line_commands::LineCommand::Sort(true), window, cx)))
                    .on_action(cx.listener(|this, _: &crate::TransformToUppercase, window, cx| this.run_line_command(crate::line_commands::LineCommand::Upper, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::TransformToLowercase, window, cx| this.run_line_command(crate::line_commands::LineCommand::Lower, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::TrimTrailingWhitespace, window, cx| this.run_line_command(crate::line_commands::LineCommand::TrimTrailing, window, cx)))
                    .on_action(cx.listener(|this, _: &AddNextOccurrence, window, cx| this.add_next_occurrence(window, cx)))
                    .on_action(cx.listener(|this, _: &SelectAllOccurrences, _, cx| this.select_all_occurrences(cx)))
                    .on_action(cx.listener(|this, _: &AddCursorAbove, _, cx| this.add_cursor_above(cx)))
                    .on_action(cx.listener(|this, _: &AddCursorBelow, _, cx| this.add_cursor_below(cx)))
                    .on_action(cx.listener(|this, _: &ExpandSelection, _, cx| this.expand_selection(cx)))
                    .on_action(cx.listener(|this, _: &ShrinkSelection, _, cx| this.shrink_selection(cx)))
                    .on_action(cx.listener(|this, _: &crate::GoBack, window, cx| this.go_back(window, cx)))
                    .on_action(cx.listener(|this, _: &crate::GoForward, window, cx| this.go_forward(window, cx)))
                    .on_action(cx.listener(|this, _: &crate::NextProblem, window, cx| this.jump_to_problem(true, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::PreviousProblem, window, cx| this.jump_to_problem(false, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::NextChange, window, cx| this.go_to_change(true, false, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::PreviousChange, window, cx| this.go_to_change(false, false, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::ShowNextChange, window, cx| this.go_to_change(true, true, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::ShowPreviousChange, window, cx| this.go_to_change(false, true, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::ShowChange, window, cx| this.show_change_at_cursor(window, cx)))
                    .on_action(cx.listener(|this, _: &crate::RevertChange, window, cx| this.revert_change_at_cursor(window, cx)))
                    .on_action(cx.listener(|this, _: &ToggleBreakpointAtCursor, _, cx| this.toggle_breakpoint_at_cursor(cx)))
                    .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                        if this.next_snippet_stop(cx) || this.expand_emmet(window, cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .child(
                        div().flex().flex_col().flex_1().min_w_0().h_full().pt(FIRST_LINE_GAP).child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| this.on_gutter_mouse_down(event, cx)))
                                .child(editor)
                                .children(rulers)
                                .children(self.render_paused_line(cx))
                                .children(self.render_test_marks(cx))
                                .children(self.render_breakpoint_dots(cx))
                                .children(self.render_breakpoint_gutter_input(cx))
                                .children(self.render_sticky_scroll(cx))
                                .child(self.text_area_probe())
                                .children(self.render_inline_blame(cx))
                                .children(self.render_code_action_bulb(cx))
                                .children(self.render_agent_caption(cx))
                                .children(self.render_change_peek(cx)),
                        ),
                    )
                    .when(self.minimap_on && !file.heavy, |body| body.child(minimap::minimap(file.editor.clone(), lines, cx)))
                    .context_menu(move |menu, _, cx| editor_menu(crate::test_gutter::test_menu_items(menu, menu_pane.clone(), cx), focus_handle.clone(), read_only))
                    .into_any_element()
            }
            None => div().into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(background)
            .on_key_down(cx.listener(|pane, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    pane.close_change_peek(cx);
                    pane.close_overlay(window, cx);
                    pane.signature = None;
                    if let Some(file) = pane.files.get(pane.active) {
                        file.editor.update(cx, |state, _| state.cancel_snippet());
                    }
                }
            }))
            .children(self.render_disk_conflict_bar(cx))
            .children(self.render_large_file_banner(cx))
            .child(self.with_side_preview(self.with_split(body, cx), cx))
            .children(overlay)
            .children(self.render_signature_help(cx))
    }
}

/// Spinner, file name and a quiet "Opening…" in the middle of the editor while a file is read.
fn render_file_loader(path: &std::path::Path, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .child(ui::spinner(theme.ring))
        .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.foreground).child(name))
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Opening\u{2026}"))
        .into_any_element()
}
