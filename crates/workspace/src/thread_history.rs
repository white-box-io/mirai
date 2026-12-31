//! Thread history, opened from the clock at the top of the chat panel: search, filters, threads grouped by day.
//! Up and Down move, Enter opens, Esc closes.

use std::time::{Duration, SystemTime};

use agent::thread::ThreadState;
use chrono::{DateTime, Datelike as _, Local};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubHandle;
use ui::kit::menu::picker_surface;

use crate::MiraiWindow;

const WIDTH: f32 = 380.;
const LIST_HEIGHT: f32 = 380.;
const SHOWN: usize = 80;
const HUB_READ_GAP: Duration = Duration::from_millis(150);
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    ThisProject,
    NeedsYou,
    Archived,
}

impl Filter {
    const EVERY: [Filter; 4] = [Filter::All, Filter::ThisProject, Filter::NeedsYou, Filter::Archived];

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::ThisProject => "This project",
            Filter::NeedsYou => "Needs you",
            Filter::Archived => "Archived",
        }
    }
}

struct Row {
    id: String,
    title: String,
    project: String,
    agent: String,
    when: SystemTime,
    working: bool,
    needs_you: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Day {
    Today,
    Yesterday,
    Earlier,
}

impl Day {
    fn of(when: SystemTime, now: DateTime<Local>) -> Day {
        let day = DateTime::<Local>::from(when).date_naive();
        let today = now.date_naive();
        if day >= today {
            Day::Today
        } else if Some(day) == today.pred_opt() {
            Day::Yesterday
        } else {
            Day::Earlier
        }
    }

    fn label(self) -> &'static str {
        match self {
            Day::Today => "Today",
            Day::Yesterday => "Yesterday",
            Day::Earlier => "Earlier",
        }
    }
}

/// "now", "12m" and "3h" today; the date before that.
fn time_label(when: SystemTime, now: DateTime<Local>) -> String {
    let at = DateTime::<Local>::from(when);
    if Day::of(when, now) == Day::Today {
        let minutes = now.signed_duration_since(at).num_minutes().max(0);
        return match minutes {
            0 => "now".to_string(),
            1..=59 => format!("{minutes}m"),
            _ => format!("{}h", minutes / 60),
        };
    }
    format!("{} {}", MONTHS[at.month0() as usize], at.day())
}

/// The popover on the clock button. The button is the trigger.
pub(crate) fn thread_history_popover(trigger: gpui_kit::component::button::Button, view: Entity<MiraiWindow>, hub: HubHandle) -> Popover {
    Popover::new("thread-history-popover").anchor(Anchor::TopRight).offset(px(6.)).appearance(false).trigger(trigger).content(move |_, window, cx| {
        let history = window.use_keyed_state(SharedString::from("thread-history-state"), cx, |window, cx| ThreadHistory::new(view.clone(), hub.clone(), window, cx));
        let popover_handle = cx.entity().downgrade();
        history.update(cx, |history, _| {
            history.close_popover = Some(Box::new(move |window, cx| {
                let _ = popover_handle.update(cx, |popover, cx| popover.dismiss(window, cx));
            }));
        });
        history
    })
}

pub(crate) struct ThreadHistory {
    view: Entity<MiraiWindow>,
    hub: HubHandle,
    search: Entity<InputState>,
    filter: Filter,
    highlight: usize,
    shown: Vec<String>,
    scroll: ScrollHandle,
    close_popover: Option<Box<dyn Fn(&mut Window, &mut App)>>,
    _hub_watch: Task<()>,
}

impl ThreadHistory {
    fn new(view: Entity<MiraiWindow>, hub: HubHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search threads"));
        search.update(cx, |search, cx| search.focus(window, cx));
        let mut changes = hub.clone();
        let watch = cx.spawn(async move |this, cx| {
            while changes.changed().await {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                cx.background_executor().timer(HUB_READ_GAP).await;
            }
        });
        Self { view, hub, search, filter: Filter::All, highlight: 0, shown: Vec::new(), scroll: ScrollHandle::new(), close_popover: None, _hub_watch: watch }
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        let root = self.view.read(cx).project_root.clone();
        let query = self.search.read(cx).value().trim().to_lowercase();
        let hub = self.hub.read();
        hub.recent_threads()
            .into_iter()
            .filter_map(|id| hub.thread(&id))
            .filter(|thread| match self.filter {
                Filter::All => !thread.archived,
                Filter::ThisProject => !thread.archived && agent::projects::same_folder(&thread.cwd, &root),
                Filter::NeedsYou => !thread.archived && thread.pending_permission.is_some(),
                Filter::Archived => thread.archived,
            })
            .map(|thread| Row {
                id: thread.id.clone(),
                title: if thread.title.trim().is_empty() { "New thread".to_string() } else { thread.title.clone() },
                project: crate::short_folder_name(&thread.cwd),
                agent: hub.agent_name(thread.agent_index),
                when: thread.last_active_at,
                working: thread.state == ThreadState::Running,
                needs_you: thread.pending_permission.is_some(),
            })
            .filter(|row| query.is_empty() || row.title.to_lowercase().contains(&query) || row.project.to_lowercase().contains(&query) || row.agent.to_lowercase().contains(&query))
            .take(SHOWN)
            .collect()
    }

    fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(close) = &self.close_popover {
            close(window, cx);
        }
    }

    fn open(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.view.update(cx, |this, cx| this.open_thread(thread_id, cx));
        self.close(window, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.shown.len();
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.highlight = (self.highlight + 1) % count,
            "up" if count > 0 => self.highlight = (self.highlight + count - 1) % count,
            "enter" => {
                if let Some(thread_id) = self.shown.get(self.highlight).cloned() {
                    self.open(thread_id, window, cx);
                }
            }
            "escape" => self.close(window, cx),
            _ => return,
        }
        self.scroll.scroll_to_item(self.highlight);
        cx.stop_propagation();
        cx.notify();
    }

    fn render_search(&self, cx: &App) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        h_flex()
            .h(px(44.))
            .flex_none()
            .px(px(14.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(palette.menu_line)
            .child(ui::mirai_icon("search").text_color(palette.text_muted))
            .child(div().flex_1().min_w_0().child(Input::new(&self.search).appearance(false).text_size(px(14.))))
            .child(div().flex_none().font_family(mono).font_weight(FontWeight::MEDIUM).text_size(px(11.5)).text_color(palette.text_muted).child("Esc"))
    }

    fn render_filters(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let (hover, foreground, muted) = (cx.theme().list_hover, cx.theme().foreground, palette.text_muted);
        h_flex().flex_none().px(px(10.)).py(px(8.)).gap(px(4.)).children(Filter::EVERY.into_iter().map(|filter| {
            let on = filter == self.filter;
            div()
                .id(SharedString::from(format!("history-filter-{}", filter.label())))
                .h(px(26.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(13.))
                .text_size(px(12.5))
                .cursor_pointer()
                .when(on, |chip| chip.bg(hover).text_color(foreground).font_weight(FontWeight::MEDIUM))
                .when(!on, |chip| chip.text_color(muted).hover(move |style| style.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filter = filter;
                    this.highlight = 0;
                    cx.notify();
                }))
                .child(filter.label())
        }))
    }

    fn render_row(&self, index: usize, row: Row, selected: Option<&str>, now: DateTime<Local>, cx: &Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let (hover, ring, muted) = (cx.theme().list_hover, cx.theme().ring, palette.text_muted);
        let active = selected == Some(row.id.as_str());
        let state = if row.needs_you {
            Some("Needs you")
        } else if row.working {
            Some("Working")
        } else {
            None
        };
        let thread_id = row.id.clone();
        div()
            .id(SharedString::from(format!("history-row-{index}")))
            .w_full()
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(index == self.highlight, |item| item.bg(hover))
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| this.open(thread_id.clone(), window, cx)))
            .child(
                h_flex()
                    .w_full()
                    .gap(px(10.))
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(div().w_full().truncate().text_size(px(13.5)).when(active, |title| title.font_weight(FontWeight::MEDIUM)).child(row.title))
                            .child(div().w_full().truncate().text_size(px(12.)).text_color(muted).child(format!("{} · {}", row.project, row.agent))),
                    )
                    .child(
                        v_flex()
                            .flex_none()
                            .items_end()
                            .gap(px(2.))
                            .child(div().text_size(px(12.)).text_color(muted).child(time_label(row.when, now)))
                            .children(state.map(|label| div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(ring).child(label))),
                    ),
            )
            .into_any_element()
    }

    fn render_footer(&self, cx: &App) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let hint = |keys: &'static str, does: &'static str| h_flex().flex_none().gap(px(6.)).child(div().font_weight(FontWeight::MEDIUM).text_color(palette.text_soft).child(keys)).child(div().text_color(palette.text_muted).child(does));
        h_flex()
            .h(px(32.))
            .flex_none()
            .px(px(14.))
            .gap(px(16.))
            .items_center()
            .font_family(mono)
            .text_size(px(11.5))
            .border_t_1()
            .border_color(palette.menu_line)
            .child(hint("Up, Down", "move"))
            .child(div().flex_1())
            .child(hint("Enter", "open"))
    }
}

impl Render for ThreadHistory {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx);
        self.shown = rows.iter().map(|row| row.id.clone()).collect();
        if self.highlight >= self.shown.len() {
            self.highlight = 0;
        }
        let palette = ::theme::palette(cx);
        let selected = self.view.read(cx).selected_thread.clone();
        let now = Local::now();
        let empty = rows.is_empty();
        let mut list = v_flex().id("thread-history-list").w_full().max_h(px(LIST_HEIGHT)).overflow_y_scroll().track_scroll(&self.scroll).px(px(6.)).pb(px(6.));
        let mut last_day = None;
        for (index, row) in rows.into_iter().enumerate() {
            let day = Day::of(row.when, now);
            if last_day != Some(day) {
                list = list.child(div().px(px(10.)).pt(px(10.)).pb(px(4.)).text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(palette.text_muted).child(day.label()));
                last_day = Some(day);
            }
            list = list.child(self.render_row(index, row, selected.as_deref(), now, cx));
        }
        if empty {
            list = list.child(div().px(px(10.)).py(px(18.)).text_size(px(13.)).text_color(palette.text_muted).child("No threads"));
        }
        picker_surface(cx)
            .w(px(WIDTH))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(self.render_search(cx))
            .child(self.render_filters(cx))
            .child(list)
            .child(self.render_footer(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn days_and_times() {
        let now = Local::now();
        let at = SystemTime::now();
        assert!(Day::of(at, now) == Day::Today);
        assert_eq!(time_label(at, now), "now");
        let two_days = at - Duration::from_secs(2 * 24 * 3600);
        assert!(Day::of(two_days, now) == Day::Earlier);
    }
}
