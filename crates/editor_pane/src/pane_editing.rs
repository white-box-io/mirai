use super::*;

impl EditorPane {
    /// Recolours (), [] and {} by depth after each edit (and when the file opens).
    pub(crate) fn color_brackets(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.large_readonly || file.heavy {
            return;
        }
        let text = file.editor.read(cx).value().to_string();
        let theme = cx.theme();
        let colors = bracket_colors::palette(theme.yellow, theme.magenta, theme.blue, theme.background);
        let decorations: Vec<gpui_component::input::TextDecoration> = bracket_colors::bracket_depths(&text)
            .into_iter()
            .map(|(range, depth)| gpui_component::input::TextDecoration::new(range, HighlightStyle { color: Some(colors[depth % colors.len()]), ..Default::default() }))
            .collect();
        match &file.bracket_colors {
            Some(collection) => collection.set(decorations, cx),
            None => {
                let collection = file.editor.update(cx, |state, cx| state.create_decorations_collection(decorations, cx));
                file.bracket_colors = Some(collection);
            }
        }
    }

    /// Tab in an HTML-like file: expand the Emmet abbreviation before the cursor. False = not one; Tab indents.
    /// Tab inside a just-inserted snippet jumps to its next placeholder, like VS Code.
    pub(super) fn next_snippet_stop(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(file) = self.files.get(self.active) else { return false };
        if !file.editor.read(cx).snippet_active() {
            return false;
        }
        file.editor.update(cx, |state, cx| state.next_snippet_stop(cx))
    }

    pub(super) fn expand_emmet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(file) = self.files.get(self.active) else { return false };
        if file.read_only || !emmet::is_markup_file(&file.path) {
            return false;
        }
        let state = file.editor.read(cx);
        let selection = state.selected_range();
        if !selection.is_empty() {
            return false;
        }
        let cursor = state.cursor();
        let (line_before, indent) = line_before_cursor(state.text(), cursor);
        let Some((replace_length, expansion)) = emmet::expand(&line_before, &indent) else { return false };
        let (expansion, cursor_offset) = emmet::place_cursor(&expansion);
        let start = cursor - replace_length;
        file.editor.update(cx, |state, cx| {
            state.set_selected_range(start..cursor, cx);
            state.replace(expansion, window, cx);
            state.set_selected_range(start + cursor_offset..start + cursor_offset, cx);
        });
        true
    }

    /// After `>` was typed in an HTML-like file, add the closing tag and keep the cursor between them.
    pub(super) fn close_typed_tag(&mut self, editor_id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        let state = file.editor.read(cx);
        let length = state.text().len();
        let typed_one = length == file.last_length + 1;
        file.last_length = length;
        if !typed_one || file.read_only || !emmet::is_markup_file(&file.path) {
            return;
        }
        let cursor = state.cursor();
        let (line_before, _) = line_before_cursor(state.text(), cursor);
        let Some(closing) = emmet::closing_tag(&line_before) else { return };
        file.last_length += closing.len();
        file.editor.update(cx, |state, cx| {
            state.insert(closing, window, cx);
            state.set_selected_range(cursor..cursor, cx);
        });
    }

    pub(super) fn duplicate_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active).filter(|file| !file.read_only) else { return };
        file.editor.update(cx, |state, cx| {
            let text = state.value().to_string();
            let range = state.selected_range();
            let (insert_at, copy, selection) = text_edits::duplicate(&text, range.start.min(range.end)..range.start.max(range.end));
            state.set_selected_range(insert_at..insert_at, cx);
            state.insert(copy, window, cx);
            state.set_selected_range(selection, cx);
        });
    }
}
