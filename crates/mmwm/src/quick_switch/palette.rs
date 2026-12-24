//! The quick switch drawn over a dimmed window: a search field with "Ctrl K", then threads, projects and
//! actions. The highlighted row shows "Enter".

use gpui_kit::component::input::{Escape, Input, MoveDown, MoveUp};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Entry, action_label};
use crate::MmwmWindow;
use crate::kit::{provider_logo, status_ring};
use crate::look;
use crate::window::regions::Region;

const PALETTE_WIDTH: Pixels = px(600.);

fn group_of(entry: &Entry) -> &'static str {
    match entry {
        Entry::Thread { .. } => "Threads",
        Entry::Project { .. } => "Projects",
        _ => "Actions",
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
            .px(px(16.))
            .h(px(48.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .child(ui::mirai_icon("search").size(px(15.)).text_color(look::muted(cx)))
            .child(div().flex_1().child(Input::new(&quick_switch.input).appearance(false)))
            .child(look::number("Ctrl K", look::muted(cx), cx));
        let entries = self.quick_switch_entries(cx);
        let mut list = v_flex().py(px(8.));
        let mut last_group = "";
        for (index, entry) in entries.into_iter().enumerate() {
            let group = group_of(&entry);
            if group != last_group {
                list = list.child(div().px(px(16.)).pt(px(8.)).pb(px(4.)).child(look::small(group, cx)));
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
            .border_color(look::box_edge(cx))
            .overflow_hidden()
            .shadow(look::float_shadow(cx))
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
        let hint = match &entry {
            _ if active => Some("Enter"),
            Entry::AddToQueue { .. } => Some("Ctrl Q"),
            _ => None,
        };
        let mark = match &entry {
            Entry::Thread { phase, .. } => status_ring(*phase, 0, cx).into_any_element(),
            other => ui::mirai_icon(entry_icon(other)).size(px(14.)).text_color(look::muted(cx)).into_any_element(),
        };
        let logo = match &entry {
            Entry::Thread { provider, .. } => Some(provider_logo(provider, px(13.), cx)),
            _ => None,
        };
        let label = action_label(&entry);
        let note = entry_note(&entry);
        h_flex()
            .id(("mmwm-palette-row", index))
            .h(px(36.))
            .px(px(16.))
            .gap(px(10.))
            .items_center()
            .cursor_pointer()
            .when(active, |row| row.bg(look::selected_fill(cx)))
            .child(mark)
            .child(div().min_w_0().truncate().child(label))
            .children(note.map(|note| look::small(note, cx).flex_none()))
            .child(div().flex_1())
            .children(logo)
            .children(hint.map(|hint| look::number(hint, look::muted(cx), cx)))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if let Some(quick_switch) = &mut this.quick_switch
                    && quick_switch.highlight != index
                {
                    quick_switch.highlight = index;
                    this.redraw(Region::Frame, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_entry(entry.clone(), window, cx)))
    }
}
