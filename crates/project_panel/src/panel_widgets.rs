use super::*;

/// Header buttons fill the header's height (less its bottom border), so the last one sits flush with the panel edge.
pub(super) const HEADER_BUTTON: Pixels = px(27.);

pub(super) fn header_icon(id: &'static str, icon: gpui_kit::component::Icon, tooltip: &'static str, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Button {
    Button::new(id).ghost().with_size(HEADER_BUTTON).rounded(ui::kit::tokens::button_radius()).icon(icon).tooltip(tooltip).on_click(on_click)
}

/// The placeholder row that carries the "new file / new folder" name box, first inside its folder.
pub(super) fn insert_new_row(entries: &mut Vec<Entry>, root: &Path, pending: &PendingEdit) {
    let (EditKind::NewFile(parent) | EditKind::NewFolder(parent)) = &pending.kind else { return };
    let is_dir = matches!(pending.kind, EditKind::NewFolder(_));
    let (index, depth) = if parent == root {
        (0, 0)
    } else {
        match entries.iter().position(|entry| &entry.path == parent) {
            Some(parent_index) => (parent_index + 1, entries[parent_index].depth + 1),
            None => return,
        }
    };
    entries.insert(index, Entry { path: pending.row_path(), depth, is_dir, ignored: false });
}

impl Render for ProjectPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let body = match self.root.clone() {
            Some(_) if self.upload_view.empty_note().is_some() => ui::muted_row(self.upload_view.empty_note().unwrap_or_default(), cx).into_any_element(),
            Some(root) => self.render_body(root, cx).into_any_element(),
            None => ui::muted_row("Open a thread in a project folder to see its files.", cx).into_any_element(),
        };
        let key_context = if self.pending.is_none() { KEY_CONTEXT } else { "ProjectPanelEditing" };
        v_flex()
            .size_full()
            .relative()
            .bg(theme.sidebar)
            .key_context(key_context)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::type_to_find_on_key))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::collapse_selected))
            .on_action(cx.listener(Self::expand_selected))
            .on_action(cx.listener(Self::open_selected))
            .on_action(cx.listener(Self::rename_selected))
            .on_action(cx.listener(Self::delete_selected))
            .on_action(cx.listener(Self::copy_selected))
            .on_action(cx.listener(Self::cut_selected))
            .on_action(cx.listener(Self::paste_selected))
            .on_action(cx.listener(Self::duplicate_selected))
            .on_action(cx.listener(Self::copy_path_selected))
            .on_action(cx.listener(Self::copy_relative_path_selected))
            .on_action(cx.listener(Self::cancel_edit_on_escape))
            .child(self.render_header(cx))
            .child(body)
            .when_some(self.render_type_to_find_chip(cx), |this, chip| this.child(chip))
    }
}
