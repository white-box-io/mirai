//! The top of the Search view: its header, the query field with the match options, the replace row and the filters.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::shell::icon_button::{held_icon_button, small_icon_button};

use crate::SearchPanel;
use crate::text_search::SearchOptions;

const FIELD_HEIGHT: Pixels = px(28.);
/// The replace row and the filters line up with the query field, past the replace chevron.
const FIELD_INDENT: Pixels = px(30.);

const NARROW_BELOW: f32 = 340.;
static PANEL_WIDTH: AtomicU32 = AtomicU32::new(0);

fn is_narrow() -> bool {
    let width = PANEL_WIDTH.load(Ordering::Relaxed) as f32;
    width > 0. && width < NARROW_BELOW
}

/// An invisible element that records the panel width, so the option toggles can move into the filters row.
fn width_probe() -> impl IntoElement {
    canvas(
        |bounds, window, cx| {
            let width = f32::from(bounds.size.width) as u32;
            let old = PANEL_WIDTH.swap(width, Ordering::Relaxed);
            if old == 0 || ((old as f32) < NARROW_BELOW) != ((width as f32) < NARROW_BELOW) {
                // A refresh asked for during paint is dropped; redraw this view right after the frame instead.
                let view = window.current_view();
                window.defer(cx, move |_, cx| cx.notify(view));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

impl SearchPanel {
    pub(crate) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        h_flex()
            .h(px(38.))
            .flex_none()
            .pl(px(14.))
            .pr(px(6.))
            .gap(px(2.))
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child("Search"))
            .child(held_icon_button("search-filters-toggle", "more", self.show_filters, cx).tooltip("Files to include and exclude").on_click(cx.listener(|this, _, _, cx| {
                this.show_filters = !this.show_filters;
                cx.notify();
            })))
    }

    fn render_option_button(&self, id: &'static str, icon: IconName, tooltip: &'static str, on: bool, change: fn(&mut SearchOptions), cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new(id)
            .small()
            .ghost()
            .icon(icon)
            .tooltip(tooltip)
            .selected(on)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_option(change, cx)))
    }

    pub(crate) fn render_inputs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let options = self.options;
        let toggles = h_flex()
            .gap_0p5()
            .child(self.render_option_button("search-case", IconName::CaseSensitive, "Match case", options.case_sensitive, |options| options.case_sensitive = !options.case_sensitive, cx))
            .child(self.render_option_button("search-word", IconName::WholeWord, "Match whole word", options.whole_word, |options| options.whole_word = !options.whole_word, cx))
            .child(self.render_option_button("search-regex", IconName::Regex, "Use regular expression", options.regex, |options| options.regex = !options.regex, cx));
        let can_replace = !self.searching && self.outcome.as_ref().is_some_and(|outcome| outcome.match_count > 0);
        let chevron = if self.show_replace { "chevron-down" } else { "chevron-right" };
        let replace_toggle = small_icon_button("search-replace-toggle", chevron, cx).tooltip("Toggle replace").on_click(cx.listener(|this, _, _, cx| {
            this.show_replace = !this.show_replace;
            cx.notify();
        }));
        let replace_row = self.show_replace.then(|| {
            h_flex().gap_1().items_center().pl(FIELD_INDENT).child(div().flex_1().min_w_0().child(Input::new(&self.replacement).h(FIELD_HEIGHT))).child(
                Button::new("search-replace-all")
                    .outline()
                    .h(FIELD_HEIGHT)
                    .icon(IconName::ReplaceAll)
                    .tooltip("Replace all")
                    .disabled(!can_replace)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_replace_all(window, cx))),
            )
        });
        let (suffix_toggles, filter_toggles) = if is_narrow() { (None, Some(toggles)) } else { (Some(toggles), None) };
        let filters = self.show_filters.then(|| {
            v_flex()
                .gap_1()
                .pl(FIELD_INDENT)
                .children(filter_toggles)
                .child(Input::new(&self.include).h(FIELD_HEIGHT))
                .child(Input::new(&self.exclude).h(FIELD_HEIGHT))
        });
        let query_input = Input::new(&self.query).h(FIELD_HEIGHT);
        let query_input = match suffix_toggles {
            Some(toggles) => query_input.suffix(toggles),
            None => query_input,
        };
        v_flex()
            .relative()
            .flex_none()
            .gap_1()
            .px(px(8.))
            .pb(px(8.))
            .child(width_probe())
            .child(h_flex().gap_1().items_center().child(replace_toggle).child(div().flex_1().min_w_0().child(query_input)))
            .children(replace_row)
            .children(filters)
    }
}
