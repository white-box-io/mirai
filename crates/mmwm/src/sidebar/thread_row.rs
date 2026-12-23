//! One thread in the sidebar, in Claude Duet's task-list style: a status ring on the left (spinning while
//! it works), the title and its age on the first line, and the coloured status word with the latest step on
//! the second. On hover: archive and more buttons take the age's place, and the hover card shows beside it.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::data::projects::ThreadRowData;
use crate::data::thread_status::RowPhase;
use crate::look;
use crate::window::nav::Page;

/// Duet's rows are soft-cornered; the rest of mmwm stays square.
const ROW_RADIUS: Pixels = px(10.);
const RING: Pixels = px(16.);

/// The colour of the ring and of the status word.
pub(crate) fn phase_color(phase: RowPhase, cx: &App) -> Hsla {
    match phase {
        RowPhase::Question => look::amber(cx),
        RowPhase::Review | RowPhase::Done => look::green(cx),
        RowPhase::Working => look::working(cx),
        RowPhase::Failed => look::red(cx),
        RowPhase::New => look::muted(cx),
    }
}

/// A dashed ring that turns while the thread works; a plain ring otherwise.
pub(crate) fn status_ring(key: &str, phase: RowPhase, cx: &App) -> AnyElement {
    let color = phase_color(phase, cx);
    if phase == RowPhase::Working {
        let color = look::ink(cx).opacity(0.65);
        return svg()
            .path("icons/circle-dashed.svg")
            .size(RING)
            .flex_none()
            .text_color(color)
            .with_animation(SharedString::from(format!("mmwm-ring-{key}")), Animation::new(std::time::Duration::from_millis(1800)).repeat(), |ring, delta| {
                ring.with_transformation(Transformation::rotate(percentage(delta)))
            })
            .into_any_element();
    }
    svg().path("icons/circle.svg").size(RING).flex_none().text_color(color).into_any_element()
}

/// The small dot beside an unread thread's title.
pub(crate) fn unread_dot(cx: &App) -> Div {
    div().size(px(6.)).flex_none().rounded_full().bg(look::ink(cx))
}

impl MmwmWindow {
    pub(super) fn render_thread_row(&mut self, row: &ThreadRowData, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.page().thread_id() == Some(row.id.as_str());
        let hovered = self.hovered_thread.as_deref() == Some(row.id.as_str());
        let hover = look::hover_fill(cx);
        let (open_id, hover_id) = (row.id.clone(), row.id.clone());
        let unread = self.is_unread(&row.id) && !selected;
        let title = div().flex_1().min_w_0().truncate().text_size(px(13.5)).text_color(look::ink(cx)).when(unread, |title| title.font_weight(FontWeight::SEMIBOLD)).child(row.title.clone());
        let right = if hovered {
            self.render_row_actions(row, cx).into_any_element()
        } else {
            h_flex()
                .flex_none()
                .gap(px(6.))
                .items_center()
                .text_size(px(12.))
                .text_color(look::muted(cx))
                .when(unread, |right| right.child(unread_dot(cx)))
                .child(row.age.clone())
                .into_any_element()
        };
        let second_line = h_flex()
            .min_w_0()
            .gap(px(4.))
            .text_size(px(12.))
            .children(row.worktree.clone().map(|branch| {
                h_flex()
                    .flex_none()
                    .max_w(px(90.))
                    .gap(px(3.))
                    .items_center()
                    .child(ui::mirai_icon("branch").size(px(11.)).text_color(look::muted(cx)))
                    .child(div().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(11.)).text_color(look::muted(cx)).child(branch))
            }))
            .child(div().flex_none().text_color(phase_color(row.phase, cx)).child(row.phase.label()))
            .child(div().flex_none().text_color(look::faint(cx)).child("·"))
            .child(div().flex_1().min_w_0().truncate().text_color(look::muted(cx)).child(row.last_step.clone()));
        let text = v_flex().flex_1().min_w_0().gap(px(2.)).child(h_flex().gap(px(8.)).items_center().child(title).child(right)).child(second_line);
        // The card waits until the mouse rests on the row, so moving down the list does not flash cards.
        let card = (hovered && self.hover_card_for.as_deref() == Some(row.id.as_str())).then(|| self.render_hover_card(row, window, cx));
        h_flex()
            .id(SharedString::from(format!("mmwm-thread-{}", row.id)))
            .relative()
            .w_full()
            .px(px(10.))
            .py(px(7.))
            .gap(px(10.))
            .items_start()
            .rounded(ROW_RADIUS)
            .cursor_pointer()
            .when(selected, |line| line.bg(look::selected_fill(cx)))
            .when(!selected, move |line| line.hover(move |style| style.bg(hover)))
            .child(div().pt(px(1.)).child(status_ring(&row.id, row.phase, cx)))
            .child(text)
            .children(card)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.hovered_thread = Some(hover_id.clone());
                    let waiting_for = hover_id.clone();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(ui::motion::HOVER_DELAY).await;
                        let _ = this.update(cx, |this, cx| {
                            if this.hovered_thread.as_deref() == Some(waiting_for.as_str()) {
                                this.hover_card_for = Some(waiting_for);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                } else if this.hovered_thread.as_deref() == Some(hover_id.as_str()) {
                    this.hovered_thread = None;
                    this.hover_card_for = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.open_thread(open_id.clone(), window, cx)))
            .into_any_element()
    }

    /// Archive, and a menu with Open IDE, Archive and Delete.
    fn render_row_actions(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let archive_id = row.id.clone();
        let archive = look::icon_button(SharedString::from(format!("mmwm-archive-{}", row.id)), "archive", 20., cx)
            .bg(look::hover_fill(cx))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Archive").build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.hub.send(HubCall::ThreadArchive { thread_id: archive_id.clone(), archived: true });
                cx.stop_propagation();
            }));
        let view = cx.entity();
        let (thread_id, folder) = (row.id.clone(), row.folder.clone());
        let more = Button::new(SharedString::from(format!("mmwm-more-{}", row.id)))
            .ghost()
            .w(px(20.))
            .h(px(20.))
            .icon(ui::mirai_icon("more").size(px(14.)))
            .on_click(|_, _, cx| cx.stop_propagation())
            .dropdown_menu(move |menu, _, _| {
                let (open, archive, delete) = (view.clone(), view.clone(), view.clone());
                let (open_thread, open_folder) = (thread_id.clone(), folder.clone());
                let (archive_thread, delete_thread) = (thread_id.clone(), thread_id.clone());
                ui::picker_menu(
                    menu.item(PopupMenuItem::new("Open IDE").on_click(move |_, _, cx| {
                        let (folder, thread_id) = (Some(open_folder.clone()), Some(open_thread.clone()));
                        open.update(cx, |_, cx| cx.defer(move |cx| crate::open_ide(folder, thread_id, cx)));
                    }))
                    .item(PopupMenuItem::new("Archive").on_click(move |_, _, cx| archive.read(cx).hub.send(HubCall::ThreadArchive { thread_id: archive_thread.clone(), archived: true })))
                    .separator()
                    .item(PopupMenuItem::new("Delete").on_click(move |_, window, cx| delete.update(cx, |this, cx| this.delete_thread(delete_thread.clone(), window, cx)))),
                )
            });
        h_flex().flex_none().gap(px(2.)).items_center().child(archive).child(more)
    }

    fn delete_thread(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.page() == &Page::Thread(thread_id.clone()) {
            self.go_to(Page::Home, window, cx);
        }
        self.hub.send(HubCall::ThreadDelete { thread_id });
    }
}
