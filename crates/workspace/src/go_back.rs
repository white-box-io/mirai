//! "Go back" in the main window, the same as work mode (`mmwm/src/thread/restore.rs`): you pick which files go back
//! to how they were before one of your messages, the thread's own files start picked, and the files are saved
//! first, so a line above the message box offers Undo afterwards.

use agent::checkpoints::{self, RestorePlan};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use mmwm::data::restore_files::{RestoreFile, files_of, picked_paths};

use crate::MiraiWindow;

/// Shown above the message box while the last going back of that thread can be undone.
pub(crate) struct WentBack {
    pub thread_id: String,
    pub files: usize,
}

struct Picks {
    files: Vec<RestoreFile>,
}

fn file_word(count: usize) -> String {
    if count == 1 { "1 file".into() } else { format!("{count} files") }
}

/// What happens to a file when you go back: "keep", "put back" or "delete".
fn what_happens(file: &RestoreFile) -> &'static str {
    match (file.picked, file.deletes) {
        (false, _) => "keep",
        (true, false) => "put back",
        (true, true) => "delete, new file",
    }
}

impl MiraiWindow {
    /// Compares the files off the drawing path, then asks which to put back.
    pub(crate) fn go_back_to(&mut self, thread_id: String, turn: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (busy, touched) = {
            let hub = self.hub.read();
            let Some(thread) = hub.thread(&thread_id) else { return };
            let touched: Vec<String> = thread.files_touched.iter().cloned().chain(thread.changes.iter().map(|change| change.path.clone())).collect();
            (thread.is_busy(), touched)
        };
        if busy {
            agent::sounds::play(agent::sounds::Sound::Error);
            self.hub.read().notice.replace("Stop the agent first, then go back.".to_string());
            return;
        }
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let plan_thread = thread_id.clone();
            let plan = cx.background_executor().spawn(async move { checkpoints::plan_restore(&plan_thread, turn) }).await;
            let problem = match plan {
                Ok(plan) if !plan.is_empty() => {
                    let _ = this.update_in(cx, |this, window, cx| this.ask_which_files(thread_id, turn, plan, touched, window, cx));
                    return;
                }
                Ok(_) => "Nothing changed since then.".to_string(),
                Err(problem) => format!("Could not go back: {problem:#}"),
            };
            hub.read().notice.replace(problem);
        })
        .detach();
    }

    fn ask_which_files(&mut self, thread_id: String, turn: usize, plan: RestorePlan, touched: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let picks = cx.new(|_| Picks { files: files_of(plan, &touched) });
        let view = cx.entity();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let files = picks.read(cx).files.clone();
            let picked = picked_paths(&files);
            let (view, thread_id, ok_picks) = (view.clone(), thread_id.clone(), picked.clone());
            let go = Button::new("go-back-ok").primary().label("Go back").disabled(picked.is_empty()).on_click(move |_, window, cx| {
                window.close_dialog(cx);
                let (thread_id, paths) = (thread_id.clone(), ok_picks.clone());
                view.update(cx, |this, cx| this.put_files_back(thread_id, turn, paths, cx));
            });
            let footer = h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(div().flex_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(format!("{} of {}", picked.len(), file_word(files.len()))))
                .child(Button::new("go-back-cancel").outline().label("Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                .child(go);
            dialog
                .title("Go back to before this message?")
                .w(px(540.))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("The chat stays. Your files are saved first, so you can undo this."))
                .child(file_list(&picks, &files, cx))
                .footer(footer)
        });
    }

    fn put_files_back(&mut self, thread_id: String, turn: usize, paths: Vec<String>, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let restore_thread = thread_id.clone();
            let done = cx.background_executor().spawn(async move { checkpoints::restore_files(&restore_thread, turn, &paths) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(done) => {
                        agent::sounds::play(agent::sounds::Sound::Confirm);
                        this.went_back = Some(WentBack { thread_id, files: done.count() });
                    }
                    Err(problem) => {
                        agent::sounds::play(agent::sounds::Sound::Error);
                        hub.read().notice.replace(format!("Could not go back: {problem:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn undo_going_back(&mut self, thread_id: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { checkpoints::undo_restore(&thread_id) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(_) => {
                        agent::sounds::play(agent::sounds::Sound::Confirm);
                        this.went_back = None;
                    }
                    Err(problem) => {
                        agent::sounds::play(agent::sounds::Sound::Error);
                        hub.read().notice.replace(format!("Could not undo: {problem:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Above the message box after going back, while it can be undone.
    pub(crate) fn render_went_back(&self, thread_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let went_back = self.went_back.as_ref().filter(|went_back| went_back.thread_id == thread_id && checkpoints::can_undo_restore(thread_id))?;
        let theme = cx.theme().clone();
        let thread_id = thread_id.to_string();
        let undo = Button::new("went-back-undo").primary().small().label("Undo").on_click(cx.listener(move |this, _, _, cx| this.undo_going_back(thread_id.clone(), cx)));
        let line = h_flex()
            .w_full()
            .px(px(10.))
            .py(px(6.))
            .gap_2()
            .items_center()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(theme.muted_foreground)
            .child(ui::mirai_icon("undo"))
            .child(div().flex_1().min_w_0().truncate().child(format!("Went back: {} as they were before your message", file_word(went_back.files))))
            .child(undo);
        Some(ui::chat_card(cx).child(line).into_any_element())
    }
}

fn file_list(picks: &Entity<Picks>, files: &[RestoreFile], cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let mut list = v_flex().id("go-back-files").mt_2().max_h(px(360.)).overflow_y_scroll();
    for (title, by_thread) in [("Changed by this thread", true), ("Changed by you or another thread", false)] {
        let rows: Vec<AnyElement> = files.iter().enumerate().filter(|(_, file)| file.by_thread == by_thread).map(|(index, file)| file_row(picks, index, file, cx)).collect();
        if !rows.is_empty() {
            list = list.child(div().pt_2().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(title)).children(rows);
        }
    }
    list
}

fn file_row(picks: &Entity<Picks>, index: usize, file: &RestoreFile, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let word_color = if file.picked && file.deletes { theme.danger } else if file.picked { theme.foreground } else { theme.muted_foreground };
    let picks = picks.clone();
    h_flex()
        .h(px(28.))
        .gap_2()
        .items_center()
        .child(Checkbox::new(("go-back-file", index)).checked(file.picked).on_click(move |checked, window, cx| {
            picks.update(cx, |picks, _| picks.files[index].picked = *checked);
            window.refresh();
        }))
        .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_family(theme.mono_font_family.clone()).child(file.path.clone()))
        .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(word_color).child(what_happens(file)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn each_file_says_what_happens_to_it() {
        let file = |picked: bool, deletes: bool| RestoreFile { path: "a.rs".into(), deletes, by_thread: true, picked };
        assert_eq!(what_happens(&file(false, true)), "keep");
        assert_eq!(what_happens(&file(true, false)), "put back");
        assert_eq!(what_happens(&file(true, true)), "delete, new file");
        assert_eq!(file_word(1), "1 file");
        assert_eq!(file_word(3), "3 files");
    }
}
