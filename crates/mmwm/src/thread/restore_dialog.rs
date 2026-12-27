//! How "Go back" looks: the dialog with the files to pick, and the line in the chat once it is done.

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::menu::{dialog_edge_shadow, popover_surface};

use super::restore::{RestoreDialog, RestoreFile};
use crate::MmwmWindow;
use crate::kit::{ghost_button, ink_button, outline_button, plural, state_note};
use crate::look;

const DIALOG_WIDTH: Pixels = px(540.);

impl MmwmWindow {
    pub(crate) fn render_restore_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.restore.as_ref()?;
        let head = v_flex()
            .px(px(20.))
            .pt(px(20.))
            .pb(px(12.))
            .gap(px(4.))
            .child(look::two_tone("Go back.", format!("Files as they were at {}", dialog.at), look::TEXT_QUESTION, cx))
            .child(look::small("The chat stays. Your files are saved first, so you can undo this.", cx));
        let panel = popover_surface(cx)
            .id("mmwm-restore")
            .occlude()
            .w(DIALOG_WIDTH)
            .shadow(dialog_edge_shadow(cx))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_restore(cx)))
            .child(head)
            .child(div().id("mmwm-restore-files").max_h(px(360.)).overflow_y_scroll().child(self.restore_body(dialog, cx)))
            .child(self.restore_foot(dialog, cx));
        let backdrop = div().absolute().inset_0().occlude().bg(theme::palette(cx).menu_shadow).flex().items_center().justify_center();
        Some(deferred(backdrop.child(ui::motion::pop_enter(panel, "mmwm-restore-in"))).with_priority(2).into_any_element())
    }

    fn restore_body(&self, dialog: &RestoreDialog, cx: &mut Context<Self>) -> Div {
        if let Some(problem) = &dialog.problem {
            let (thread_id, turn) = (dialog.thread_id.clone(), dialog.turn);
            let again = outline_button("mmwm-restore-again", "Try again", cx).on_click(cx.listener(move |this, _, _, cx| this.open_restore(thread_id.clone(), turn, cx)));
            return state_note("triangle-alert", problem.clone(), Some(again), cx);
        }
        let Some(files) = &dialog.files else { return state_note("loader", "Comparing files", None, cx) };
        if files.is_empty() {
            return state_note("file", "Nothing changed since then.", None, cx);
        }
        let mut body = v_flex();
        for (title, by_thread) in [("Changed by this thread", true), ("Changed by you or another thread", false)] {
            let rows: Vec<AnyElement> = files.iter().enumerate().filter(|(_, file)| file.by_thread == by_thread).map(|(index, file)| self.restore_row(index, file, cx)).collect();
            if !rows.is_empty() {
                body = body.child(look::small(title, cx).px(px(20.)).pt(px(12.)).pb(px(4.))).children(rows);
            }
        }
        body
    }

    fn restore_row(&self, index: usize, file: &RestoreFile, cx: &mut Context<Self>) -> AnyElement {
        let (word, color) = match (file.picked, file.deletes) {
            (false, _) => ("keep", look::muted(cx)),
            (true, false) => ("put back", look::ink(cx)),
            (true, true) => ("delete, new file", look::red(cx)),
        };
        let hover = look::hover_fill(cx);
        h_flex()
            .id(("mmwm-restore-file", index))
            .h(px(32.))
            .px(px(20.))
            .gap(px(10.))
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(Checkbox::new(("mmwm-restore-check", index)).checked(file.picked).on_click(cx.listener(move |this, _, _, cx| this.pick_restore_file(index, cx))))
            .child(look::code(file.path.clone(), look::ink(cx), cx).flex_1().min_w_0().truncate())
            .child(look::number(word, color, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.pick_restore_file(index, cx)))
            .into_any_element()
    }

    fn restore_foot(&self, dialog: &RestoreDialog, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (picked, all) = (dialog.picked().len(), dialog.files.iter().flatten().count());
        let label = if dialog.working { "Going back" } else { "Go back" };
        let cancel = outline_button("mmwm-restore-cancel", "Cancel", cx).border_color(transparent_black()).on_click(cx.listener(|this, _, _, cx| this.close_restore(cx)));
        let go = ink_button("mmwm-restore-go", label, cx).when(picked == 0, |button| button.opacity(0.4)).on_click(cx.listener(|this, _, _, cx| this.go_back_to_files(cx)));
        h_flex()
            .mt(px(12.))
            .h(px(60.))
            .px(px(20.))
            .gap(px(8.))
            .items_center()
            .border_t_1()
            .border_color(look::hairline(cx))
            .child(look::number(format!("{picked} of {}", plural(all, "file")), look::muted(cx), cx))
            .child(div().flex_1())
            .child(cancel)
            .child(go)
    }

    /// At the end of the chat after going back, while it can be undone.
    pub(super) fn render_went_back(&self, thread_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let went_back = self.went_back.as_ref().filter(|went_back| went_back.thread_id == thread_id && agent::checkpoints::can_undo_restore(thread_id))?;
        let thread_id = thread_id.to_string();
        let line = h_flex()
            .h(px(36.))
            .gap(px(12.))
            .items_center()
            .child(look::small(format!("Files as they were at {}", went_back.at), cx))
            .child(look::number(plural(went_back.files, "file"), look::muted(cx), cx))
            .child(ghost_button("mmwm-undo-going-back", "undo", "Undo", cx).on_click(cx.listener(move |this, _, _, cx| this.undo_going_back(thread_id.clone(), cx))));
        Some(ui::motion::row_enter(line, "mmwm-went-back"))
    }
}
