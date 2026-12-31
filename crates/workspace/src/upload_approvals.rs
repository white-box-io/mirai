//! An agent's upload waits for the user. A plan from a known thread is a card in that thread's chat
//! (`thread_view::upload_card`); only a plan with no thread opens this dialog.
//! Upload approves it; Cancel, Escape or closing refuses it (the agent is told nothing was sent).

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use office::upload_gate::{PlanAction, PlanRow, Waiting};

use crate::dialogs::{body_text, dialog_button, quiet_button};
use crate::{MiraiWindow, NoticeExt as _};

fn action_label(action: PlanAction) -> &'static str {
    match action {
        PlanAction::Overwrite => "overwrite",
        PlanAction::Create => "create",
        PlanAction::Skip => "skip",
    }
}

fn plan_row(row: &PlanRow, cx: &App) -> Div {
    let theme = cx.theme();
    let color = match row.action {
        PlanAction::Overwrite => theme.warning,
        PlanAction::Create => theme.success,
        PlanAction::Skip => theme.muted_foreground,
    };
    h_flex()
        .gap_2()
        .text_size(ui::kit::tokens::text_ui_sm(cx))
        .child(div().w(px(64.)).flex_none().text_color(color).child(action_label(row.action)))
        .child(v_flex().flex_1().min_w_0().child(div().font_family(theme.mono_font_family.clone()).child(row.file.clone())).child(div().text_color(theme.muted_foreground).child(row.reason.clone())))
}

impl MiraiWindow {
    /// A new plan from a known thread is a card in that thread's chat (`upload_card`); when that thread is not the
    /// open one, a notice says where it waits. A plan with no thread gets this dialog. Called on each hub change
    /// (at least twice a second).
    pub(crate) fn show_upload_approvals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for plan in office::upload_gate::waiting() {
            if !self.shown_upload_approvals.insert(plan.id) {
                continue;
            }
            let thread_title = plan.thread.as_deref().and_then(|thread_id| self.hub.read().thread(thread_id).map(|thread| thread.title.clone()));
            let card_in_view = plan.thread.as_deref() == self.selected_thread.as_deref() && self.page == crate::Page::Thread;
            match (thread_title, card_in_view) {
                (Some(_), true) => agent::sounds::play(agent::sounds::Sound::ApprovalNeeded),
                (Some(title), false) => {
                    agent::sounds::play(agent::sounds::Sound::ApprovalNeeded);
                    let files = plan.rows.iter().filter(|row| row.action != PlanAction::Skip).count();
                    self.hub.read_notice(format!("Upload of {files} file(s) waits for your OK in {title}"));
                    cx.notify();
                }
                (None, _) => open_approval_dialog(plan, window, cx),
            }
        }
    }
}

fn open_approval_dialog(plan: Waiting, window: &mut Window, cx: &mut Context<MiraiWindow>) {
    let going = plan.rows.iter().filter(|row| row.action != PlanAction::Skip).count();
    let mirai = cx.entity().downgrade();
    window.open_dialog(cx, move |dialog, _, cx| {
        let id = plan.id;
        let mirai_on_ok = mirai.clone();
        let mut rows = v_flex().gap_1p5().p_2().max_h(px(320.)).overflow_hidden().rounded(cx.theme().radius).bg(cx.theme().background);
        for row in &plan.rows {
            rows = rows.child(plan_row(row, cx));
        }
        dialog
            .title(format!("Upload {going} file(s) to the server?"))
            .overlay_closable(false)
            .child(
                v_flex()
                    .gap_2()
                    .child(body_text(format!("{} asks to upload to project {}.", plan.asked_by, plan.project), cx))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(cx.theme().mono_font_family.clone()).text_color(cx.theme().muted_foreground).child(plan.destination.clone()))
                    .child(rows)
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Each server copy is backed up first. Skipped files are not sent.")),
            )
            .footer(
                DialogFooter::new()
                    .child(DialogClose::new().child(quiet_button("agent-upload-cancel", "Cancel")))
                    .child(DialogAction::new().child(dialog_button("agent-upload-ok", "Upload files").danger())),
            )
            .on_ok(move |_, _, cx| {
                office::upload_gate::answer(id, true);
                mirai_on_ok.update(cx, |this, cx| {
                    this.hub.read_notice(format!("Upload approved: {going} file(s) going to the server"));
                    cx.notify();
                })
                .ok();
                true
            })
            .on_close(move |_, _, _| office::upload_gate::answer(id, false))
    });
}
