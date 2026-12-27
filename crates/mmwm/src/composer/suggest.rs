//! The composer's pickers, as in the main window: `/` lists the agent's commands, `@` lists the project's files
//! (fuzzy, or folder by folder once a `\` or `/` is typed). Up/Down move, Enter or Tab picks, Esc closes.

use composer_input::file_picker::{self, FilePicker, Suggestion};
use gpui_kit::component::input::{MoveDown, MoveUp};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::menu::popover_surface;
use ui::kit::tokens;

use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::look;
use crate::window::regions::Region;

const MAX_COMMANDS: usize = 8;

#[derive(Default)]
pub struct Suggest {
    pub file_picker: FilePicker,
    files: Vec<Suggestion>,
    /// (name, description).
    commands: Vec<(String, String)>,
    highlight: usize,
    /// Esc closed the list for this text; it opens again once the text changes.
    dismissed_for: Option<String>,
}

impl Suggest {
    fn count(&self) -> usize {
        if self.commands.is_empty() { self.files.len() } else { self.commands.len() }
    }

    pub fn is_open(&self) -> bool {
        self.count() > 0
    }
}

/// The word after `/` while the box holds only that word.
pub fn command_query(text: &str) -> Option<&str> {
    let query = text.strip_prefix('/')?;
    (!query.contains(char::is_whitespace)).then_some(query)
}

/// Commands whose name starts with the query come first, then those that contain it.
pub fn matching_commands(all: &[(String, String)], query: &str) -> Vec<(String, String)> {
    let query = query.to_lowercase();
    let mut scored: Vec<(u8, &(String, String))> = all
        .iter()
        .filter_map(|command| {
            let name = command.0.to_lowercase();
            if name.starts_with(&query) {
                Some((0, command))
            } else {
                name.contains(&query).then_some((1, command))
            }
        })
        .collect();
    scored.sort_by_key(|(rank, command)| (*rank, command.0.len()));
    scored.into_iter().take(MAX_COMMANDS).map(|(_, command)| command.clone()).collect()
}

impl MmwmWindow {
    /// Reads the box and refreshes both lists. Runs on every change of the text.
    pub(crate) fn update_suggestions(&mut self, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        if self.suggest.dismissed_for.as_ref().is_some_and(|dismissed| *dismissed != text) {
            self.suggest.dismissed_for = None;
        }
        let dismissed = self.suggest.dismissed_for.is_some();
        let commands = match command_query(&text).filter(|_| !dismissed) {
            Some(query) => {
                let all: Vec<(String, String)> = {
                    let hub = self.hub.read();
                    self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)).map(|thread| thread.commands.iter().map(|command| (command.name.clone(), command.description.clone())).collect()).unwrap_or_default()
                };
                matching_commands(&all, query)
            }
            None => Vec::new(),
        };
        let files = match file_picker::active_query(&text).filter(|_| !dismissed && commands.is_empty()) {
            Some(query) => {
                let folder = self.current_folder();
                if !query.is_empty() && !query.contains(['/', '\\']) {
                    self.list_project_files(&folder, cx);
                }
                self.suggest.file_picker.suggestions(&folder, query)
            }
            None => Vec::new(),
        };
        if commands != self.suggest.commands || files != self.suggest.files {
            self.suggest.commands = commands;
            self.suggest.files = files;
            self.suggest.highlight = 0;
            self.redraw(Region::Frame, cx);
        }
    }

    fn list_project_files(&mut self, folder: &str, cx: &mut Context<Self>) {
        if folder.is_empty() || !self.suggest.file_picker.start_listing(folder) {
            return;
        }
        let folder = folder.to_string();
        let listing = cx.background_spawn({
            let folder = folder.clone();
            async move { file_picker::list_files(&folder) }
        });
        cx.spawn(async move |this, cx| {
            let files = listing.await;
            let _ = this.update(cx, |this, cx| {
                this.suggest.file_picker.finish_listing(&folder, files);
                this.update_suggestions(cx);
            });
        })
        .detach();
    }

    /// Enter: picks the highlighted row when a list is open; true when it did.
    pub(crate) fn pick_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.suggest.is_open() {
            return false;
        }
        play(Sound::Mention);
        let highlight = self.suggest.highlight.min(self.suggest.count() - 1);
        let text = self.composer.read(cx).value().to_string();
        let new_text = match self.suggest.commands.get(highlight) {
            Some((name, _)) => format!("/{name} "),
            None => file_picker::input_with_choice(&text, &self.suggest.files[highlight]),
        };
        self.composer.update(cx, |composer, cx| {
            composer.set_value(new_text, window, cx);
            composer.focus(window, cx);
        });
        self.update_suggestions(cx);
        true
    }

    fn move_highlight(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.suggest.count();
        if count == 0 {
            return;
        }
        let highlight = self.suggest.highlight.min(count - 1);
        self.suggest.highlight = if down { (highlight + 1) % count } else { (highlight + count - 1) % count };
        cx.stop_propagation();
        self.redraw(Region::Frame, cx);
    }

    /// Up and Down are the text box's cursor moves, so they are caught before it while a list is open.
    pub(crate) fn on_suggest_up(&mut self, _: &MoveUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_highlight(false, cx);
    }

    pub(crate) fn on_suggest_down(&mut self, _: &MoveDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_highlight(true, cx);
    }

    /// Tab picks, Esc closes the list. True when the key was used.
    pub(crate) fn on_suggest_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.suggest.is_open() {
            return false;
        }
        match key {
            "tab" => {
                self.pick_suggestion(window, cx);
            }
            "escape" => {
                self.suggest.dismissed_for = Some(self.composer.read(cx).value().to_string());
                self.suggest.commands.clear();
                self.suggest.files.clear();
                self.redraw(Region::Frame, cx);
            }
            _ => return false,
        }
        true
    }

    /// The open list, drawn above the composer.
    pub(crate) fn render_suggestions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.suggest.is_open() {
            return None;
        }
        let highlight = self.suggest.highlight.min(self.suggest.count() - 1);
        let rows: Vec<(String, Option<String>, &'static str)> = if self.suggest.commands.is_empty() {
            self.suggest.files.iter().map(|file| (file.path.clone(), None, if file.is_folder { "folder" } else { "file" })).collect()
        } else {
            self.suggest.commands.iter().map(|(name, description)| (format!("/{name}"), Some(description.clone()).filter(|text| !text.is_empty()), "terminal")).collect()
        };
        let palette = theme::palette(cx);
        let hover = palette.menu_hover;
        let list = popover_surface(cx).p(px(6.));
        let list = list.children(rows.into_iter().enumerate().map(|(index, (label, description, icon))| {
            div()
                .id(("mmwm-suggestion", index))
                .h(look::NAV_ROW_HEIGHT)
                .px(px(10.))
                .flex()
                .gap(px(8.))
                .items_center()
                .rounded(tokens::radius_picker_option())
                .cursor_pointer()
                .when(index == highlight, |row| row.bg(palette.menu_selected))
                .when(index != highlight, move |row| row.hover(move |style| style.bg(hover)))
                .child(ui::mirai_icon(icon).text_color(look::muted(cx)))
                .child(div().flex_none().max_w(px(320.)).truncate().font_family(look::mono(cx)).text_size(look::TEXT_CODE).text_color(look::ink(cx)).child(label))
                .children(description.map(|text| div().flex_1().min_w_0().truncate().text_size(look::TEXT_SMALL).text_color(look::muted(cx)).child(text)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.suggest.highlight = index;
                    this.pick_suggestion(window, cx);
                }))
        }));
        let key = if self.suggest.commands.is_empty() { "mmwm-suggest-files" } else { "mmwm-suggest-commands" };
        Some(ui::motion::pop_enter(list, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn commands_match_what_follows_the_slash() {
        assert_eq!(command_query("/rev"), Some("rev"));
        assert_eq!(command_query("/review now"), None);
        assert_eq!(command_query("hi /x"), None);
        let all = vec![("compact".to_string(), String::new()), ("review".to_string(), String::new()), ("pr-review".to_string(), String::new())];
        let names: Vec<String> = matching_commands(&all, "rev").into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["review", "pr-review"]);
        assert_eq!(matching_commands(&all, "").len(), 3);
    }
}
