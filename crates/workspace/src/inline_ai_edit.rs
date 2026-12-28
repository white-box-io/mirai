//! Ctrl+I on a selection: ask the model for replacement code, show it as a diff in the right drawer, Accept or Reject.
//! Without a saved API key the selection goes to the composer instead.

use editor_pane::AiEditRequest;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use office::side_by_side::align_lines;

use crate::diff_view::DiffView;
use crate::drawer::Drawer;
use crate::{MiraiWindow, NoticeExt as _};

const EDIT_TOKENS: u32 = 4000;
const NO_KEY_MARKER: &str = "no API key";
const COMPOSER_INSTRUCTION: &str = "Rewrite only the code below. Change nothing outside this range. Reply with the new code only, in one fenced block.\n\nInstruction: ";

fn edit_prompt(request: &AiEditRequest) -> String {
    format!(
        "Edit part of the file {path} (language: {language}).\n\
         Instruction: {instruction}\n\
         Reply with only the replacement for the selected code: no explanation, no code fences. Keep the indentation style.\n\n\
         Code before the selection:\n{before}\n\n\
         SELECTED CODE:\n{selection}\n\n\
         Code after the selection:\n{after}\n",
        path = request.path.display(),
        language = request.language,
        instruction = request.instruction,
        before = request.before,
        selection = request.selection,
        after = request.after,
    )
}

fn match_trailing_newline(selection: &str, replacement: String) -> String {
    match (selection.ends_with('\n'), replacement.ends_with('\n')) {
        (true, false) => format!("{replacement}\n"),
        (false, true) => replacement.trim_end_matches('\n').to_string(),
        _ => replacement,
    }
}

struct AcceptFooter {
    mirai: WeakEntity<MiraiWindow>,
    request: AiEditRequest,
    replacement: String,
}

impl Render for AcceptFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (accept_mirai, reject_mirai) = (self.mirai.clone(), self.mirai.clone());
        let (request, replacement) = (self.request.clone(), self.replacement.clone());
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Accept replaces the selection. Nothing is saved until you save."))
            .child(Button::new("ai-edit-reject").label("Reject").ghost().on_click(move |_, _, cx| {
                let _ = reject_mirai.update(cx, |mirai, cx| mirai.close_drawer(cx));
            }))
            .child(Button::new("ai-edit-accept").label("Accept").primary().on_click(move |_, window, cx| {
                let (request, replacement) = (request.clone(), replacement.clone());
                let _ = accept_mirai.update(cx, |mirai, cx| mirai.accept_ai_edit(request, replacement, window, cx));
            }))
    }
}

impl MiraiWindow {
    /// Called when the editor handed over a finished prompt: asks the model off the UI thread.
    pub(crate) fn run_pending_ai_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self.editor_pane.update(cx, |pane, _| pane.take_ai_request()) else { return };
        self.hub.read_notice("Asking the AI to edit the selection...".to_string());
        let prompt = edit_prompt(&request);
        cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { agent::api_keys::ask(&prompt, EDIT_TOKENS).map_err(|error| error.to_string()) }).await;
            this.update_in(cx, |this, window, cx| this.show_ai_edit(request, reply, window, cx)).ok();
        })
        .detach();
    }

    fn show_ai_edit(&mut self, request: AiEditRequest, reply: Result<String, String>, window: &mut Window, cx: &mut Context<Self>) {
        let reply = match reply {
            Ok(reply) => reply,
            Err(message) if message.contains(NO_KEY_MARKER) => return self.send_ai_edit_to_composer(request, window, cx),
            Err(message) => {
                self.hub.read_notice(format!("AI edit failed: {message}"));
                return;
            }
        };
        let replacement = match_trailing_newline(&request.selection, crate::git_ai::strip_fences(&reply));
        if replacement.trim().is_empty() || replacement == request.selection {
            self.hub.read_notice("The AI proposed no change".to_string());
            return;
        }
        let rows = align_lines(&request.selection, &replacement);
        let file_name = request.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let mirai = cx.entity().downgrade();
        let diff = cx.new(|cx| DiffView::local(rows, file_name.clone(), mirai.clone(), cx));
        let footer = cx.new(|_| AcceptFooter { mirai, request, replacement });
        let focus_handle = diff.read(cx).focus_handle();
        let drawer = Drawer::new("AI edit".to_string(), file_name, diff.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
        window.focus(&focus_handle, cx);
    }

    fn send_ai_edit_to_composer(&mut self, request: AiEditRequest, window: &mut Window, cx: &mut Context<Self>) {
        let block = format!("{}\n```{}\n{}\n```", request.path.display(), request.language, request.selection);
        self.put_in_composer(format!("{COMPOSER_INSTRUCTION}{}\n\n{block}", request.instruction), window, cx);
        self.hub.read_notice("No API key saved (Settings): the edit went to the composer instead".to_string());
    }

    fn accept_ai_edit(&mut self, request: AiEditRequest, replacement: String, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.editor_pane.update(cx, |pane, cx| pane.apply_ai_edit(&request.path, request.range.clone(), &request.selection, replacement, window, cx));
        match result {
            Ok(()) => {
                self.close_drawer(cx);
                self.hub.read_notice("Edit applied. Save to keep it.".to_string());
            }
            Err(message) => self.hub.read_notice(message),
        }
    }
}
