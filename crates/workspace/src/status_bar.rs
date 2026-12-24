//! Bottom bar, like Zed's: agent pool health on the left, running work and editor status on the right.

use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use ui_probe::ProbeExt as _;

use crate::MiraiWindow;

mod host_status;

static APP_VERSION: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// The app crate owns the version number; it hands it over once at start.
pub fn set_app_version(version: &'static str) {
    APP_VERSION.get_or_init(|| version);
}

pub(crate) fn app_version() -> Option<&'static str> {
    APP_VERSION.get().copied()
}

impl MiraiWindow {
    pub(crate) fn render_status_bar(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        // Notices show as a toast and in the bell's history, so the bar stays one quiet line.
        let (totals, limited, running) = {
            let hub = self.hub.read();
            let limited = hub.pool.all_agents().iter().filter(|slot| slot.status.lock().map(|status| status.limit.is_some()).unwrap_or(false)).count();
            (hub.pool.totals(), limited, hub.running_thread_count())
        };
        let lsp_label = self.showing_file(cx).then(|| self.editor_pane.read(cx).lsp_label());
        let editor_status = self.showing_file(cx).then(|| self.render_editor_status(cx)).flatten();
        let transfer_status = self.render_transfer_status(cx);
        // Notify mode downloads only when asked, so both pills finish through restart_to_update.
        let update_label = {
            let update = self.update_status.read(cx);
            match update.event {
                Some(updater::UpdateEvent::Downloaded { .. }) => Some("Restart to update"),
                Some(updater::UpdateEvent::UpdateAvailable { .. }) if update.mode == updater::UpdateMode::Notify => Some("Update and restart"),
                _ => None,
            }
        };
        let own_ram_mb = agent::winproc::own_ram_bytes() / 1_048_576;
        let agents_ram_mb = totals.ram_bytes / 1_048_576;
        // A small round light and its words: the bar reads as calm text, the colour lives in the dot.
        let light = |color: Hsla, label: String| {
            h_flex().gap_1p5().items_center().child(div().flex_none().size(px(6.)).rounded_full().bg(color)).child(label)
        };
        let quiet = theme.muted_foreground.opacity(0.45);
        h_flex()
            .probe("status-bar", "panel", "")
            .h(ui::kit::tokens::space(6.))
            .pl(theme::sizes::ACTIVITY_BAR_WIDTH)
            .pr_1()
            .items_center()
            .border_t_1()
            .border_color(theme.border)
            .text_size(ui::synara::ui_xs_size(cx))
            .text_color(theme.muted_foreground)
            .bg(ui::synara::shell_bg(cx))
            .when(ui_probe::agent_busy(), |row| row.child(status_segment("status-screen", cx).child(light(theme.primary, "Agent is using the screen".to_string()))))
            .child(
                // Only the counts that are not zero; "off" is the normal resting state, so it stays out.
                status_segment("pool-status", cx)
                    .gap_3()
                    .tooltip({
                        let summary = SharedString::from(format!("{} ready · {} busy · {} frozen · {} off · {} warm · agents {} MB", totals.ready, totals.busy, totals.frozen, totals.stopped, totals.warm, agents_ram_mb));
                        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(summary.clone()).build(window, cx)
                    })
                    .when(totals.ready > 0, |row| row.child(light(theme.success, format!("{} ready", totals.ready))))
                    .when(totals.busy > 0, |row| row.child(light(theme.primary, format!("{} busy", totals.busy))))
                    .when(totals.frozen > 0, |row| row.child(light(theme.muted_foreground, format!("{} frozen", totals.frozen))))
                    .when(totals.ready + totals.busy + totals.frozen + totals.starting + totals.down == 0, |row| row.child(light(quiet, "Agents idle".to_string())))
                    .when(totals.starting > 0, |row| row.child(light(theme.warning, format!("{} starting", totals.starting))))
                    .when(totals.down > 0, |row| row.child(light(theme.danger, format!("{} down", totals.down))))
                    .when(limited > 0, |row| row.child(light(theme.warning, format!("{limited} at limit"))))
                    .on_click(cx.listener(|this, _, _, cx| this.open_accounts(cx))),
            )
            .child(
                status_segment("status-memory", cx)
                    .cursor_default()
                    .child(ui::mirai_icon("cpu").xsmall().text_color(quiet))
                    .child(format!("{} MB", agents_ram_mb + own_ram_mb))
                    .tooltip({
                        let detail = SharedString::from(format!("Memory: agents {agents_ram_mb} MB · Mirai {own_ram_mb} MB"));
                        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(detail.clone()).build(window, cx)
                    }),
            )
            .when(running > 0, |row| {
                row.child(status_segment("status-running", cx).cursor_default().child(ui::spinner(theme.primary)).child(format!("{running} running")))
            })
            .child(div().flex_1())
            .child(self.ext_host.update(cx, |host, cx| host.render_status_items(cx)))
            .children(self.ext_host.read(cx).progress_texts().into_iter().take(1).map(|text| status_segment("status-ext-progress", cx).cursor_default().child(ui::spinner(theme.primary)).child(text)))
            .children(self.render_host_status(cx))
            .children(transfer_status)
            .when_some(update_label, |row, label| row.child(status_segment("status-update", cx).child(label).on_click(|_, _, _| updater::restart_to_update())))
            .when_some(lsp_label, |row, label| row.child(status_segment("status-lsp", cx).cursor_default().child(label)))
            .child(self.render_problem_counts(cx))
            .children(editor_status)
            .when_some(APP_VERSION.get(), |row, version| {
                let credit = SharedString::from(format!("Mirai v{version} · Developed by White"));
                row.child(
                    status_segment("status-version", cx)
                        .cursor_default()
                        .text_color(quiet)
                        .child(format!("v{version}"))
                        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(credit.clone()).build(window, cx)),
                )
            })
    }
}

/// One item of the bar: full height, roomy sides, and a fill that reaches the bar's edges on hover.
pub(crate) fn status_segment(id: &'static str, cx: &App) -> Stateful<gpui::Div> {
    let (hover, foreground) = (cx.theme().list_hover, cx.theme().foreground);
    h_flex()
        .id(id)
        .h_full()
        .px_2()
        .gap_1()
        .items_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover).text_color(foreground))
}
