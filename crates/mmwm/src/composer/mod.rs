//! The composer: the v2 message box. Waiting messages sit above it; in the box are attached pictures, the text,
//! then plus, model, access, context, mic and send; on its frame the project, branch and what is going on. On Home
//! it starts a thread; on a thread it writes to it, also while it works.

mod access_menu;
mod attachments;
mod context_meter;
mod pickers;
mod send;
mod send_button;
mod strip;
mod suggest;
mod waiting;

pub(crate) use access_menu::AccessMenu;
pub(crate) use attachments::{split_references, thumb};
pub(crate) use suggest::Suggest;

use std::path::PathBuf;

use gpui_kit::component::input::Textarea;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size, v_flex};
use gpui_kit::*;
use ui::kit::composer::{add_button, composer_frame, control_row};
use ui::kit::tokens;

use crate::MmwmWindow;
use crate::look;

const FIELD_GROUP: &str = "mmwm-field";

/// An unsent message: its text and the files that go with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    pub text: String,
    pub files: Vec<PathBuf>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }
}

/// Covers the box while files are dragged over it.
fn drop_hint(cx: &App) -> Div {
    div()
        .absolute()
        .inset_0()
        .invisible()
        .group_drag_over::<ExternalPaths>(FIELD_GROUP, |style| style.visible())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .rounded(tokens::radius_3xl())
        .border_1()
        .border_color(look::accent(cx))
        .bg(look::card_bg(cx))
        .child(ui::mirai_icon("image").text_color(look::ink(cx)))
        .child(div().font_weight(FontWeight::MEDIUM).child("Drop files here"))
        .child(look::small("They go in with your next message", cx))
}

impl MmwmWindow {
    pub(crate) fn render_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let message_box = self.render_box(window, cx);
        let keyed = v_flex()
            .relative()
            .w_full()
            .gap(px(6.))
            .capture_action(cx.listener(Self::on_suggest_up))
            .capture_action(cx.listener(Self::on_suggest_down))
            .capture_key_down(cx.listener(Self::on_access_key))
            .on_key_down(cx.listener(Self::on_composer_key))
            .children(self.render_waiting(cx))
            .child(message_box)
            .children(self.render_access_menu(cx));
        v_flex().w_full().gap(px(6.)).children(self.render_suggestions(cx)).child(keyed)
    }

    fn render_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let text = Textarea::new(&self.composer)
            .appearance(false)
            .bordered(false)
            .with_size(Size::Small)
            .p(px(0.))
            .min_h(px(22.))
            .text_size(look::TEXT_READING)
            .line_height(px(22.))
            .on_paste(move |item, _, cx| {
                let files = composer_input::composer_paste::files_in_clipboard(item);
                let taken = !files.is_empty();
                if taken {
                    view.update(cx, |this, cx| this.attach(files, cx));
                }
                taken
            });
        let focused = self.composer.focus_handle(cx).is_focused(window);
        let mut inside: Vec<AnyElement> = Vec::new();
        inside.extend(self.render_attachments(cx));
        inside.push(div().child(text).into_any_element());
        inside.push(self.render_controls(cx).into_any_element());
        let context = self.render_context_row(cx);
        div()
            .relative()
            .w_full()
            .group(FIELD_GROUP)
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, window, cx| {
                this.attach(dropped.paths().to_vec(), cx);
                this.focus_composer(window, cx);
            }))
            .child(composer_frame(focused, inside, Some(context), cx))
            .child(drop_hint(cx))
    }

    fn render_controls(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let plus = add_button("mmwm-attach", cx).tooltip("Attach files").on_click(cx.listener(|this, _, window, cx| this.pick_files(window, cx)));
        control_row(&self.composer_row_width)
            .child(div().flex_none().child(plus))
            .child(div().flex_none().child(self.render_access_chip(cx)))
            .child(div().flex_1())
            .children(self.render_context_meter(cx))
            .children(composer_input::composer_mic::mic_button(&self.composer, cx.theme()))
            .child(div().min_w_0().flex_shrink(1.).child(self.render_model_picker(cx)))
            .child(div().flex_none().child(self.render_send(cx)))
    }

    /// Tab and Esc for the open list; Esc in an empty box stops the agent.
    fn on_composer_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let used = self.on_suggest_key(key, window, cx) || (key == "escape" && self.restore.is_none() && self.draft_is_empty(cx) && self.stop_shown_thread());
        if used {
            cx.stop_propagation();
        }
    }

    pub(crate) fn draft_is_empty(&self, cx: &App) -> bool {
        self.attached.is_empty() && self.composer.read(cx).value().trim().is_empty()
    }
}
