//! The Activity item at the left of the status bar and its popover: agents, running threads, memory, language
//! server, version. The popover takes focus and closes on Escape or a press outside.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;

use super::{APP_VERSION, status_segment};
use crate::MiraiWindow;

const WIDTH: Pixels = px(260.);
/// From the top of the button (inside the bar's 1 px hairline) to the popover's bottom: a 4 px gap above the bar.
const LIFT: Pixels = px(-5.);
const ROW_HEIGHT: Pixels = px(30.);
const SUB_ROW_HEIGHT: Pixels = px(22.);
const REFRESH_EVERY: Duration = Duration::from_secs(2);

/// What the rows show about the agents and memory, read on a timer and not on each render.
#[derive(Clone, Copy, Default)]
struct ActivityFacts {
    totals: agent::pool::PoolTotals,
    at_limit: usize,
    own_ram_mb: u64,
}

pub(crate) struct ActivityPopover {
    open: bool,
    focus: FocusHandle,
    /// Where the button was last painted, so a press on it is not taken as a press outside the popover.
    button: Rc<RefCell<Option<Bounds<Pixels>>>>,
    facts: ActivityFacts,
    /// Runs only while the popover is open; dropping it stops the timer.
    refresh: Option<Task<()>>,
}

impl ActivityPopover {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { open: false, focus: cx.focus_handle(), button: Rc::default(), facts: ActivityFacts::default(), refresh: None }
    }
}

fn memory_label(megabytes: u64) -> String {
    if megabytes < 1024 { format!("{megabytes} MB") } else { format!("{:.1} GB", megabytes as f64 / 1024.) }
}

/// "2 ready, 1 busy", naming only the counts that are not zero.
fn agents_label(counts: &[(usize, &str)]) -> String {
    let shown: Vec<String> = counts.iter().filter(|(count, _)| *count > 0).map(|(count, name)| format!("{count} {name}")).collect();
    if shown.is_empty() { "Idle".to_string() } else { shown.join(", ") }
}

fn popover_row(id: &'static str, icon: AnyElement, name: impl Into<SharedString>, value: String, cx: &App) -> Stateful<Div> {
    let palette = theme::palette(cx);
    let hover = palette.menu_hover;
    h_flex()
        .id(id)
        .w_full()
        .h(ROW_HEIGHT)
        .flex_none()
        .px(px(8.))
        .gap(px(10.))
        .items_center()
        .rounded(ui::kit::tokens::radius_lg())
        .hover(move |row| row.bg(hover))
        .child(div().flex_none().size(px(18.)).flex().items_center().justify_center().child(icon))
        .child(div().flex_1().min_w_0().truncate().child(name.into()))
        .child(div().flex_none().text_color(palette.text).child(value))
}

fn popover_icon(name: &'static str, cx: &App) -> AnyElement {
    ui::mirai_icon(name).text_color(theme::palette(cx).text_muted).into_any_element()
}

fn memory_sub_row(name: &'static str, megabytes: u64, mono: SharedString, cx: &App) -> Div {
    h_flex()
        .w_full()
        .h(SUB_ROW_HEIGHT)
        .flex_none()
        .pl(px(36.))
        .pr(px(8.))
        .items_center()
        .text_size(px(11.5))
        .text_color(theme::palette(cx).text_muted)
        .child(div().flex_1().child(name))
        .child(div().font_family(mono).child(memory_label(megabytes)))
}

impl MiraiWindow {
    pub(super) fn render_activity_item(&self, running: usize, cx: &mut Context<Self>) -> Div {
        let muted = theme::palette(cx).text_muted;
        let label = if running == 0 { "Idle".to_string() } else { format!("{running} running") };
        let bounds = self.activity_popover.button.clone();
        let tracker = canvas(move |painted, _, _| *bounds.borrow_mut() = Some(painted), |_, _, _, _| {}).absolute().top_0().left_0().size_full();
        let button = status_segment("status-activity", cx)
            .child(ui::mirai_icon("activity").size(ui::kit::tokens::ICON_14).text_color(muted))
            .child(label)
            .tooltip(|window, cx| Tooltip::new("Activity").build(window, cx))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_activity_popover(window, cx)));
        let floating = self.activity_popover.open.then(|| self.float_activity_popover(running, cx));
        div().relative().h_full().flex_none().child(button).child(tracker).children(floating)
    }

    fn toggle_activity_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.activity_popover.open {
            self.close_activity_popover(cx);
            return;
        }
        self.activity_popover.open = true;
        self.refresh_activity_while_open(cx);
        window.focus(&self.activity_popover.focus, cx);
        cx.notify();
    }

    fn close_activity_popover(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.activity_popover.open) {
            self.activity_popover.refresh = None;
            cx.notify();
        }
    }

    fn refresh_activity_while_open(&mut self, cx: &mut Context<Self>) {
        self.activity_popover.facts = self.read_activity_facts();
        self.activity_popover.refresh = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_EVERY).await;
                let updated = this.update(cx, |this, cx| {
                    this.activity_popover.facts = this.read_activity_facts();
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        }));
    }

    fn read_activity_facts(&self) -> ActivityFacts {
        let hub = self.hub.read();
        let at_limit = hub.pool.all_agents().iter().filter(|slot| slot.status.lock().map(|status| status.limit.is_some()).unwrap_or(false)).count();
        ActivityFacts { totals: hub.pool.totals(), at_limit, own_ram_mb: agent::winproc::own_ram_bytes() / 1_048_576 }
    }

    fn float_activity_popover(&self, running: usize, cx: &mut Context<Self>) -> AnyElement {
        let bounds = self.activity_popover.button.clone();
        let panel = ui::kit::menu::popover_surface(cx)
            .id("activity-popover")
            .relative()
            .occlude()
            .w(WIDTH)
            .p(px(6.))
            .text_size(px(12.5))
            .text_color(theme::palette(cx).text_soft)
            .track_focus(&self.activity_popover.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_activity_popover(cx);
                }
            }))
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                // A press on the popover's own button is left to the button, which closes it.
                let on_button = bounds.borrow().is_some_and(|button| button.contains(&event.position));
                if !on_button {
                    this.close_activity_popover(cx);
                }
            }))
            .child(div().px(px(8.)).pt(px(6.)).pb(px(8.)).text_size(px(11.5)).text_color(theme::palette(cx).text_muted).child("Activity"))
            .children(self.render_activity_rows(running, cx))
            .child(self.render_activity_foot(cx))
            // Native webviews (extension views, the browser) step aside so the popover shows above them.
            .child(crate::browser_overlay::overlay_probe());
        div().absolute().top(LIFT).left_0().child(deferred(anchored().anchor(Anchor::BottomLeft).child(panel)).with_priority(1)).into_any_element()
    }

    fn render_activity_rows(&self, running: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ActivityFacts { totals, at_limit, own_ram_mb } = self.activity_popover.facts;
        let agents_ram_mb = totals.ram_bytes / 1_048_576;
        let mono = cx.theme().mono_font_family.clone();

        let counts = agents_label(&[(totals.ready, "ready"), (totals.busy, "busy"), (totals.starting, "starting"), (totals.frozen, "frozen"), (totals.down, "down"), (at_limit, "at limit")]);
        let summary = SharedString::from(format!("{} ready · {} busy · {} frozen · {} off · {} warm · agents {} MB", totals.ready, totals.busy, totals.frozen, totals.stopped, totals.warm, agents_ram_mb));
        let agents = popover_row("pool-status", popover_icon("threads", cx), "Agents", counts, cx)
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(summary.clone()).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_activity_popover(cx);
                this.open_accounts(cx);
            }));
        let mut rows = vec![agents.into_any_element()];

        if running > 0 {
            let spinner = ui::spinner(theme::palette(cx).text_muted).into_any_element();
            let threads = if running == 1 { "1 thread".to_string() } else { format!("{running} threads") };
            rows.push(popover_row("status-running", spinner, "Running", threads, cx).into_any_element());
        }

        let detail = SharedString::from(format!("Memory: agents {agents_ram_mb} MB · Mirai {own_ram_mb} MB"));
        let memory = popover_row("status-memory", popover_icon("cpu", cx), "Memory", String::new(), cx)
            .child(div().flex_none().font_family(mono.clone()).text_color(theme::palette(cx).text).child(memory_label(agents_ram_mb + own_ram_mb)))
            .tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx));
        rows.push(memory.into_any_element());
        rows.push(memory_sub_row("Agents", agents_ram_mb, mono.clone(), cx).into_any_element());
        rows.push(memory_sub_row("Mirai", own_ram_mb, mono, cx).into_any_element());

        if self.showing_file(cx) {
            let label = self.editor_pane.read(cx).lsp_label();
            let server = label.trim_start_matches("LSP: ");
            let (name, state) = if server == "none" { ("Language server", "None") } else { (server, "Ready") };
            rows.push(popover_row("status-lsp", popover_icon("code", cx), name.to_string(), state.to_string(), cx).into_any_element());
        }
        rows
    }

    fn render_activity_foot(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let (line, muted, link) = (palette.menu_line, palette.text_muted, palette.link);
        let version = APP_VERSION.get().map(|version| {
            let credit = SharedString::from(format!("Mirai v{version} · Developed by White"));
            div().id("status-version").child(format!("Mirai v{version}")).tooltip(move |window, cx| Tooltip::new(credit.clone()).build(window, cx))
        });
        h_flex()
            .w_full()
            .mt(px(6.))
            .px(px(8.))
            .pt(px(8.))
            .pb(px(4.))
            .items_center()
            .border_t_1()
            .border_color(line)
            .text_size(px(11.5))
            .text_color(muted)
            .child(div().flex_1().children(version))
            .child(div().id("activity-accounts").cursor_pointer().text_color(link).child("Accounts").on_click(cx.listener(|this, _, _, cx| {
                this.close_activity_popover(cx);
                this.open_accounts(cx);
            })))
    }
}
