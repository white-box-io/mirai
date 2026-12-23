//! The quick switch drawn over a dimmed window: a search field with "Ctrl+K", then THREADS, PROJECTS and
//! ACTIONS. The highlighted thread shows "↵ open".

use gpui_kit::component::input::{Escape, Input, MoveDown, MoveUp};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Entry, action_label};
use crate::MmwmWindow;
use crate::look;

const PALETTE_WIDTH: Pixels = px(600.);
const PALETTE_RADIUS: Pixels = px(12.);

fn group_of(entry: &Entry) -> &'static str {
    match entry {
        Entry::Thread { .. } => "THREADS",
        Entry::Project { .. } => "PROJECTS",
        _ => "ACTIONS",
    }
}

fn entry_icon(entry: &Entry) -> &'static str {
    match entry {
        Entry::Thread { .. } => "message",
        Entry::Project { .. } => "folder",
        Entry::AddToQueue { .. } => "queue",
        Entry::NewThreadIn { .. } => "plus",
        Entry::NeedsYou => "sparkle",
        Entry::OpenIde => "editor",
    }
}

/// The muted text after the label: the thread's project, or how many threads a project has.
fn entry_note(entry: &Entry) -> Option<String> {
    match entry {
        Entry::Thread { project, .. } => Some(project.clone()),
        Entry::Project { threads, .. } => Some(if *threads == 1 { "1 thread".into() } else { format!("{threads} threads") }),
        _ => None,
    }
}

impl MmwmWindow {
    pub(crate) fn render_quick_switch(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let quick_switch = self.quick_switch.as_ref()?;
        let highlight = quick_switch.highlight;
        let search = h_flex()
            .px(px(14.))
            .h(px(46.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .child(ui::mirai_icon("search").size(px(15.)).text_color(look::muted(cx)))
            .child(div().flex_1().child(Input::new(&quick_switch.input).appearance(false)))
            .child(look::mono_text("Ctrl+K", 11., look::muted(cx), cx));
        let entries = self.quick_switch_entries(cx);
        let mut list = v_flex().p(px(6.));
        let mut last_group = "";
        for (index, entry) in entries.into_iter().enumerate() {
            let group = group_of(&entry);
            if group != last_group {
                list = list.child(div().px(px(8.)).pt(px(8.)).pb(px(4.)).child(look::mono_text(group, 10.5, look::muted(cx), cx)));
                last_group = group;
            }
            list = list.child(self.palette_row(index, entry, index == highlight, cx));
        }
        let palette = v_flex()
            .id("mmwm-quick-switch")
            .w(PALETTE_WIDTH)
            .max_w(relative(0.9))
            .bg(look::card_bg(cx))
            .border_1()
            .border_color(look::hairline(cx))
            .rounded(PALETTE_RADIUS)
            .overflow_hidden()
            .shadow(ui::kit::tokens::dialog_shadow(cx))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_quick_switch(false, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_quick_switch(true, cx)))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| this.close_quick_switch(window, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(search)
            .child(list);
        Some(
            div()
                .id("mmwm-quick-switch-dim")
                .absolute()
                .inset_0()
                .bg(look::ink(cx).opacity(0.18))
                .flex()
                .justify_center()
                .pt(px(110.))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_quick_switch(window, cx)))
                .child(ui::motion::pop_enter(palette, "mmwm-quick-switch-in"))
                .into_any_element(),
        )
    }

    fn palette_row(&self, index: usize, entry: Entry, active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let right: Option<AnyElement> = match &entry {
            Entry::Thread { status, .. } => {
                let dot = look::status_color(*status, cx).map(|color| look::glow_dot(color).into_any_element());
                Some(h_flex().gap(px(8.)).items_center().children(dot).when(active, |row| row.child(look::mono_text("↵ open", 11., look::muted(cx), cx))).into_any_element())
            }
            Entry::AddToQueue { .. } => Some(look::mono_text("Ctrl+Q", 11., look::muted(cx), cx).into_any_element()),
            _ => None,
        };
        let label = action_label(&entry);
        let note = entry_note(&entry);
        let icon = entry_icon(&entry);
        h_flex()
            .id(("mmwm-palette-row", index))
            .h(px(32.))
            .px(px(10.))
            .gap(px(10.))
            .items_center()
            .cursor_pointer()
            .rounded(px(6.))
            .when(active, |row| row.bg(look::selected_fill(cx)))
            .child(ui::mirai_icon(icon).size(px(14.)).text_color(look::muted(cx)))
            .child(div().text_size(px(13.)).child(label))
            .children(note.map(|note| look::mono_text(note, 11., look::faint(cx), cx)))
            .child(div().flex_1())
            .children(right)
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if let Some(quick_switch) = &mut this.quick_switch
                    && quick_switch.highlight != index
                {
                    quick_switch.highlight = index;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_entry(entry.clone(), window, cx)))
    }
}
