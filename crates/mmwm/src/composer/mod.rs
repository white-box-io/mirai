//! The composer: a soft ring with the project strip (or the waiting messages) on top and the field inside. In the
//! field: attached pictures, the text, then plus, model, access, context, mic and send. The one rounded thing in
//! mmwm beside the sidebar rows. On Home it starts a thread; on a thread it writes to it, also while it works.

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
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::kit::icon_button;
use crate::look;

const OUTER_RADIUS: Pixels = px(18.);
const FIELD_RADIUS: Pixels = px(14.);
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

fn field_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow { color: black().opacity(0.06), offset: point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.), inset: false }]
}

/// Covers the field while files are dragged over it.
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
        .rounded(FIELD_RADIUS)
        .border_1()
        .border_color(look::ink(cx))
        .bg(look::card_bg(cx))
        .child(ui::mirai_icon("image").size(px(18.)).text_color(look::ink(cx)))
        .child(div().font_weight(FontWeight::MEDIUM).child("Drop files here"))
        .child(look::small("They go in with your next message", cx))
}

impl MmwmWindow {
    pub(crate) fn render_composer(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let field = self.render_field(cx);
        let top = self.render_waiting(cx).unwrap_or_else(|| self.render_strip(cx).into_any_element());
        let ring = v_flex()
            .relative()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(OUTER_RADIUS)
            .bg(look::ring_fill(cx))
            .capture_action(cx.listener(Self::on_suggest_up))
            .capture_action(cx.listener(Self::on_suggest_down))
            .capture_key_down(cx.listener(Self::on_access_key))
            .on_key_down(cx.listener(Self::on_composer_key))
            .child(top)
            .child(field)
            .children(self.render_access_menu(cx));
        v_flex().w_full().gap(px(6.)).children(self.render_suggestions(cx)).child(ring)
    }

    fn render_field(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let text = Textarea::new(&self.composer).appearance(false).on_paste(move |item, _, cx| {
            let files = composer_input::composer_paste::files_in_clipboard(item);
            let taken = !files.is_empty();
            if taken {
                view.update(cx, |this, cx| this.attach(files, cx));
            }
            taken
        });
        v_flex()
            .relative()
            .group(FIELD_GROUP)
            .rounded(FIELD_RADIUS)
            .bg(look::card_bg(cx))
            .border_1()
            .border_color(look::hairline(cx))
            .shadow(field_shadow())
            .px(px(8.))
            .pt(px(10.))
            .pb(px(8.))
            .gap(px(10.))
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, window, cx| {
                this.attach(dropped.paths().to_vec(), cx);
                this.focus_composer(window, cx);
            }))
            .children(self.render_attachments(cx))
            .child(div().text_size(look::TEXT_READING).child(text))
            .child(self.render_controls(cx))
            .child(drop_hint(cx))
    }

    fn render_controls(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let plus = icon_button("mmwm-attach", "plus", "Attach files", 30., cx).rounded_full().on_click(cx.listener(|this, _, window, cx| this.pick_files(window, cx)));
        h_flex()
            .w_full()
            .gap(px(4.))
            .items_center()
            .child(plus)
            .child(self.render_model_picker(cx))
            .children(self.render_place_picker(cx))
            .child(self.render_access_chip(cx))
            .child(div().flex_1())
            .children(self.render_context_meter(cx))
            .children(composer_input::composer_mic::mic_button(&self.composer, cx.theme()))
            .child(self.render_send(cx))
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
