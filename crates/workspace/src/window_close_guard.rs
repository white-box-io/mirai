//! Closing the window (or Quit) with unsaved editor files: with hot exit (default) their text is backed up and
//! comes back on the next start; with hot exit off it asks first: Save all, Don't save or Cancel.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::*;

use crate::{MiraiWindow, NoticeExt as _};

fn unsaved_summary(file_names: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut lines: Vec<String> = file_names.iter().take(SHOWN).cloned().collect();
    if file_names.len() > SHOWN {
        lines.push(format!("and {} more", file_names.len() - SHOWN));
    }
    lines.join(", ")
}

impl MiraiWindow {
    fn unsaved_file_names(&self, cx: &App) -> Vec<String> {
        let pane = self.editor_pane.read(cx);
        let files = pane.files();
        pane.dirty_indexes().into_iter().filter_map(|index| files.get(index)).map(|file| file.path().file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()).collect()
    }

    /// The window close hook. True = close now. False = a dialog is open; it closes the window itself.
    pub(crate) fn allow_window_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let names = self.unsaved_file_names(cx);
        if names.is_empty() {
            return true;
        }
        if !agent::store::load_preferences().hot_exit_off {
            self.editor_pane.update(cx, |pane, cx| pane.back_up_unsaved_now(cx));
            return true;
        }
        self.ask_before_closing_window(names, window, cx);
        false
    }

    /// Menu Quit: same guard, then the app ends.
    pub(crate) fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.allow_window_close(window, cx) {
            cx.quit();
        }
    }

    fn ask_before_closing_window(&mut self, names: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let title = if names.len() == 1 { format!("Save changes to {}?", names[0]) } else { format!("Save changes to {} files?", names.len()) };
        let summary = unsaved_summary(&names);
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let view_for_save = view.clone();
            let view_for_discard = view.clone();
            dialog
                .title(title.clone())
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child(format!("{summary}. Your changes are lost if you don't save them.")))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("close-window-cancel").label("Cancel").outline()))
                        .child(Button::new("close-window-discard").label("Don't save").outline().on_click(move |_, window, cx| {
                            let _ = view_for_discard.update(cx, |this, cx| this.editor_pane.update(cx, |pane, _| pane.discard_unsaved_backups()));
                            window.close_dialog(cx);
                            window.remove_window();
                        }))
                        .child(DialogAction::new().child(Button::new("close-window-save").label("Save all").primary())),
                )
                .on_ok(move |_, window, cx| {
                    let _ = view_for_save.update(cx, |this, cx| this.save_all_then_close(window, cx));
                    true
                })
        });
    }

    /// Closes only when every file saved; a failed save keeps the window open and shows why.
    fn save_all_then_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let indexes = self.editor_pane.read(cx).dirty_indexes();
        for index in indexes {
            let saved = self.editor_pane.update(cx, |pane, cx| pane.save_index(index, window, cx));
            if let Err(message) = saved {
                self.hub.read_notice(message);
                return;
            }
        }
        window.remove_window();
    }
}

#[cfg(test)]
mod tests {
    use super::unsaved_summary;

    #[::core::prelude::v1::test]
    fn summary_lists_few_names() {
        assert_eq!(unsaved_summary(&["a.rs".into(), "b.rs".into()]), "a.rs, b.rs");
    }

    #[::core::prelude::v1::test]
    fn summary_cuts_long_lists() {
        let names: Vec<String> = (1..=8).map(|number| format!("f{number}")).collect();
        assert_eq!(unsaved_summary(&names), "f1, f2, f3, f4, f5, and 3 more");
    }
}
