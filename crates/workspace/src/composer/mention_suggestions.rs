//! The `@` list above the message box: files, tables, symbols and team members, and picking one.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::menu::{MenuItem, popover_surface};
use ui::kit::tokens::PickerDensity;

use crate::MiraiWindow;
use crate::file_picker::{self, Suggestion};
use crate::symbol_mentions;
use crate::table_mentions;

impl MiraiWindow {
    pub(super) fn render_file_suggestions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut list = popover_surface(cx).w_full().p(px(6.));
        let highlighted = self.file_highlight.min(self.file_suggestions.len().saturating_sub(1));
        for (position, suggestion) in self.file_suggestions.iter().enumerate() {
            let chosen = suggestion.clone();
            let is_table = suggestion.path.starts_with(table_mentions::PREFIX) && !suggestion.is_folder;
            let is_indexing = suggestion.path == symbol_mentions::INDEXING_ROW;
            let is_symbol = suggestion.path.starts_with(symbol_mentions::PREFIX);
            let icon = ui::mirai_icon(if is_table { "database" } else if is_symbol { "code" } else if suggestion.is_folder { "folder" } else { "file" });
            let is_current = position == highlighted && !is_indexing;
            let mut row = MenuItem::new(format!("file-suggestion-{position}"), suggestion.path.clone()).icon(icon).highlighted(is_current).disabled(is_indexing);
            if is_current {
                row = row.shortcut("Enter");
            }
            list = list.child(row.render(PickerDensity::Normal, cx).when(!is_indexing, |row| row.on_click(cx.listener(move |this, _, window, cx| this.choose_file(chosen.clone(), window, cx)))));
        }
        list
    }

    /// The folder `@` paths are relative to: the open thread's, else where new threads open.
    pub(crate) fn mention_folder(&self) -> String {
        let hub = self.hub.read();
        self.selected_thread.as_deref().and_then(|thread_id| hub.thread(thread_id)).map(|thread| thread.cwd.clone()).unwrap_or_else(|| hub.working_folder.clone())
    }

    pub(crate) fn update_file_suggestions(&mut self, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        if self.open_team_room().is_some() {
            let members = self.team_mention_suggestions(&text).filter(|_| !self.file_suggestions_dismissed).unwrap_or_default();
            if members != self.file_suggestions {
                self.file_suggestions = members;
                cx.notify();
            }
            return;
        }
        let query = file_picker::active_query(&text).filter(|_| !self.file_suggestions_dismissed);
        let suggestions = match query {
            Some(query) => {
                let folder = self.mention_folder();
                if folder.is_empty() {
                    Vec::new()
                } else if let Some(filter) = table_mentions::table_filter(query) {
                    self.table_suggestions(&folder, filter, cx)
                } else if let Some(filter) = symbol_mentions::symbol_filter(query) {
                    self.symbol_suggestions(&folder, filter, cx)
                } else {
                    if !query.is_empty() && !query.contains(['/', '\\']) {
                        self.list_project_files(&folder, cx);
                    }
                    let files = self.file_picker.suggestions(&folder, query);
                    self.with_tables_entry(files, query)
                }
            }
            None => Vec::new(),
        };
        if suggestions != self.file_suggestions {
            self.file_suggestions = suggestions;
            cx.notify();
        }
    }

    /// Adds the "Tables" and "Symbols" entries (`table:`, `fn:`; they stay open) when the typed text could still become them.
    fn with_tables_entry(&self, mut suggestions: Vec<Suggestion>, query: &str) -> Vec<Suggestion> {
        for prefix in [symbol_mentions::PREFIX, table_mentions::PREFIX] {
            let entry = Suggestion { path: prefix.to_string(), is_folder: true };
            if query.is_empty() {
                suggestions.insert(0, entry);
            } else if prefix.starts_with(&query.to_lowercase()) {
                suggestions.push(entry);
            }
        }
        suggestions
    }

    fn symbol_suggestions(&mut self, folder: &str, filter: &str, cx: &mut Context<Self>) -> Vec<Suggestion> {
        match symbol_mentions::cached_map(folder) {
            Some((map, stale)) => {
                if stale {
                    self.index_project(folder, cx);
                }
                symbol_mentions::suggestions(&map, filter)
            }
            None => {
                self.index_project(folder, cx);
                vec![Suggestion { path: symbol_mentions::INDEXING_ROW.to_string(), is_folder: false }]
            }
        }
    }

    fn table_suggestions(&mut self, folder: &str, filter: &str, cx: &mut Context<Self>) -> Vec<Suggestion> {
        if let Some(tables) = table_mentions::cached_tables(folder) {
            return table_mentions::table_suggestions(&tables, filter);
        }
        if table_mentions::start_loading(folder) {
            let folder = folder.to_string();
            let loading = cx.background_spawn(async move { table_mentions::load_tables(&folder) });
            cx.spawn(async move |this, cx| {
                loading.await;
                this.update(cx, |this, cx| this.update_file_suggestions(cx)).ok();
            })
            .detach();
        }
        Vec::new()
    }

    fn list_project_files(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.file_picker.start_listing(folder) {
            return;
        }
        let folder = folder.to_string();
        let listing = cx.background_spawn({
            let folder = folder.clone();
            async move { file_picker::list_files(&folder) }
        });
        cx.spawn(async move |this, cx| {
            let files = listing.await;
            this.update(cx, |this, cx| {
                this.file_picker.finish_listing(&folder, files);
                this.update_file_suggestions(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn choose_file(&mut self, choice: Suggestion, window: &mut Window, cx: &mut Context<Self>) {
        if choice.path == symbol_mentions::INDEXING_ROW {
            return;
        }
        let text = self.composer.read(cx).value().to_string();
        let new_text = file_picker::input_with_choice(&text, &choice);
        self.set_composer_text(new_text, window, cx);
        self.update_file_suggestions(cx);
    }
}
