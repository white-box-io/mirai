//! Settings → Projects → Lessons: the short notes kept per project. The best ones go at the top of a new
//! thread's first message. The store lives in `context::lessons`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::settings::{LineTone, settings_card, settings_line, settings_list_row};

use super::templates::field;
use super::{ProjectRow, group_box, page_row, page_section};
use crate::MiraiWindow;
use crate::dialogs::{dialog_button, quiet_button};
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};

fn lesson_detail(lesson: &context::lessons::Lesson) -> String {
    let saved = agent::thread::time_label(lesson.created).unwrap_or_default();
    let used = match lesson.uses {
        0 => "not used yet".to_string(),
        1 => "used once".to_string(),
        times => format!("used {times} times"),
    };
    format!("Saved {saved} · {used}")
}

impl MiraiWindow {
    fn lessons_root_of(&self, row: &ProjectRow) -> std::path::PathBuf {
        std::path::PathBuf::from(self.hub.read().lessons_root(&row.folder))
    }

    pub(super) fn render_project_lessons(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let root = self.lessons_root_of(row);
        let lessons = context::lessons::load(&root);
        let switch = Switch::new("lessons-on").checked(agent::context_prefs::project_lessons_enabled()).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            agent::context_prefs::set_project_lessons_enabled(*on);
            cx.notify();
        }));
        let switch_card = group_box(cx).child(page_row("Add lessons to new threads", "Applies to every project. At most 10 lines: pinned first, then the most used.", switch, true, cx));

        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, lesson) in context::lessons::ranked(&lessons).into_iter().enumerate() {
            let (pin_root, pin_id, pinned) = (root.clone(), lesson.id.clone(), lesson.pinned);
            let pin = Button::new(("lesson-pin", index)).outline().h(CONTROL_HEIGHT).label(if pinned { "Unpin" } else { "Pin" }).icon(ui::mirai_icon("pin")).on_click(cx.listener(move |_, _, _, cx| {
                context::lessons::set_pinned(&pin_root, &pin_id, !pinned);
                cx.notify();
            }));
            let (edit_root, edit_lesson) = (root.clone(), lesson.clone());
            let edit = Button::new(("lesson-edit", index)).outline().h(CONTROL_HEIGHT).label("Edit").on_click(cx.listener(move |this, _, window, cx| this.open_lesson_editor(edit_root.clone(), Some(edit_lesson.clone()), window, cx)));
            let (delete_root, delete_id) = (root.clone(), lesson.id.clone());
            let delete = Button::new(("lesson-delete", index)).ghost().h(CONTROL_HEIGHT).text_color(cx.theme().danger).label("Delete").on_click(cx.listener(move |_, _, _, cx| {
                context::lessons::delete(&delete_root, &delete_id);
                cx.notify();
            }));
            let title = if pinned { format!("Pinned · {}", lesson.text) } else { lesson.text.clone() };
            let lines = vec![settings_line(lesson_detail(lesson), LineTone::Muted, cx)];
            rows.push(settings_list_row(None, title, lines, h_flex().gap_2().items_center().child(pin).child(edit).child(delete), cx).into_any_element());
        }
        let list_box = if rows.is_empty() {
            let first_root = root.clone();
            let write_one = Button::new("lesson-first").outline().h(CONTROL_HEIGHT).label("Write one").on_click(cx.listener(move |this, _, window, cx| this.open_lesson_editor(first_root.clone(), None, window, cx)));
            empty_list("pin", "No lessons yet. They are saved when a failed check gets fixed.", Some(write_one.into_any_element()), cx)
        } else {
            settings_card(rows, cx)
        };
        let add_root = root.clone();
        let add = Button::new("lesson-new").ghost().h(CONTROL_HEIGHT).label("New").icon(ui::mirai_icon("plus")).on_click(cx.listener(move |this, _, window, cx| this.open_lesson_editor(add_root.clone(), None, window, cx)));
        let list = page_section("Lessons", "One line each. Edit them so they stay short and true.", Some(add.into_any_element()), list_box, cx);
        v_flex().gap_5().child(page_section("Lessons in new threads", "", None, switch_card, cx)).child(list)
    }

    fn open_lesson_editor(&mut self, root: std::path::PathBuf, lesson: Option<context::lessons::Lesson>, window: &mut Window, cx: &mut Context<Self>) {
        let seed_text = lesson.as_ref().map(|lesson| lesson.text.clone()).unwrap_or_default();
        let text_input = cx.new(|cx| InputState::new(window, cx).placeholder("One short line, like: run php -l before saving").default_value(seed_text));
        let view = cx.entity();
        let lesson_id = lesson.map(|lesson| lesson.id);
        window.open_dialog(cx, move |dialog, _, cx| {
            let form = v_flex().gap_3().child(field("Lesson", Input::new(&text_input).h(CONTROL_HEIGHT), cx));
            let (save_view, save_root, save_id, save_input) = (view.clone(), root.clone(), lesson_id.clone(), text_input.clone());
            let footer = h_flex()
                .gap_2()
                .justify_end()
                .child(quiet_button("lesson-editor-cancel", "Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                .child(dialog_button("lesson-editor-save", "Save").primary().on_click(move |_, window, cx| {
                    let text = save_input.read(cx).value().trim().to_string();
                    if !text.is_empty() {
                        match &save_id {
                            Some(id) => context::lessons::edit(&save_root, id, &text),
                            None => {
                                context::lessons::add(&save_root, &text, "");
                            }
                        }
                    }
                    save_view.update(cx, |_, cx| cx.notify());
                    window.close_dialog(cx);
                }));
            dialog.title(if lesson_id.is_some() { "Edit lesson" } else { "New lesson" }).w(px(480.)).child(form).footer(footer)
        });
    }
}
