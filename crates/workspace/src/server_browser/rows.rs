use super::*;
use crate::drawer::{list_row, meta_text};
use ui::kit::shell::icon_button::small_icon_button;

impl ServerBrowser {
    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .items_center()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(::theme::palette(cx).text_muted)
            .child(div().flex_1().min_w_0().truncate().child(self.index_status()))
            .child(
                Button::new("server-code-only")
                    .map(|button| if self.code_only { button.primary() } else { button.ghost() })
                    .label("Code only")
                    .tooltip("Hide images, media, archives and fonts")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.code_only = !this.code_only;
                        this.rebuild_rows();
                        cx.notify();
                    })),
            )
            .child(small_icon_button("server-refresh", "refresh", cx).tooltip("Refresh folders and the index").on_click(cx.listener(|this, _, _, cx| this.refresh(cx))))
    }

    /// A folder opens or closes (from search: shows it in the tree); a file downloads and opens.
    pub(super) fn activate_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index) else { return };
        let (path, is_folder) = (row.path.clone(), row.is_folder);
        if is_folder && !self.query.is_empty() {
            self.reveal_folder(&path, window, cx);
        } else if is_folder {
            self.toggle_folder(path, cx);
        } else {
            cx.emit(ServerBrowserEvent::DownloadFile(self.connection.local_path(&path)));
        }
    }

    /// Up/Down move the highlight, Enter opens it, Esc clears the search. Works while the search box has focus.
    pub(super) fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }
        let last = self.rows.len().saturating_sub(1);
        match keystroke.key.as_str() {
            "down" => self.highlighted = Some(self.highlighted.map_or(0, |index| (index + 1).min(last))),
            "up" => self.highlighted = Some(self.highlighted.map_or(0, |index| index.saturating_sub(1))),
            "enter" => {
                if let Some(index) = self.highlighted.or((!self.rows.is_empty()).then_some(0)) {
                    self.activate_row(index, window, cx);
                }
            }
            "escape" if !self.query.is_empty() => {
                self.search.update(cx, |search, cx| search.set_value("", window, cx));
                self.run_search(String::new(), cx);
            }
            _ => return,
        }
        if let Some(index) = self.highlighted {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted = ::theme::palette(cx).text_muted;
        range
            .filter_map(|index| {
                let row = self.rows.get(index)?;
                let is_folder = row.is_folder;
                let download_local = self.connection.local_path(&row.path);
                let chevron = match (row.is_folder, row.open) {
                    (false, _) => None,
                    (true, true) => Some(ui::mirai_icon("chevron-down")),
                    (true, false) => Some(ui::mirai_icon("chevron-right")),
                };
                let icon = match (row.is_folder, row.open) {
                    (true, true) => ui::mirai_icon("folder-open"),
                    (true, false) => ui::mirai_icon("folder"),
                    _ => ui::mirai_icon("file"),
                };
                Some(
                    list_row(("server-row", index), self.highlighted == Some(index), cx)
                        .pl(px(4. + INDENT * row.depth as f32))
                        .pr_1()
                        .gap_1()
                        .child(div().w(px(14.)).flex_none().when_some(chevron, |slot, chevron| slot.child(Icon::new(chevron).xsmall().text_color(muted))))
                        .child(Icon::new(icon).small().text_color(muted))
                        .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
                        .when(row.loading, |line| line.child(meta_text("loading…", cx)))
                        .when(row.exists_locally, |line| line.child(meta_text("local", cx)))
                        .child(
                            small_icon_button(("server-download", index), "download", cx)
                                .tooltip(if is_folder { "Download this folder" } else { "Download and open" })
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(if is_folder { ServerBrowserEvent::DownloadFolder(download_local.clone()) } else { ServerBrowserEvent::DownloadFile(download_local.clone()) });
                                })),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.highlighted = Some(index);
                            this.activate_row(index, window, cx);
                        }))
                        .into_any_element(),
                )
            })
            .collect()
    }

    pub(super) fn empty_message(&self) -> Option<String> {
        if let Some(error) = &self.connect_error {
            return Some(error.clone());
        }
        if !self.rows.is_empty() {
            return None;
        }
        Some(match (self.query.is_empty(), &self.index) {
            (true, _) if self.loading.contains("") => "Connecting to the server…".into(),
            (true, _) => "Nothing here.".into(),
            (false, Index::Building) => "Search starts when the index is ready…".into(),
            (false, _) => "No code file matches.".into(),
        })
    }
}
