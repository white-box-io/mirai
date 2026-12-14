//! Bottom bar, like Zed's: agent pool health on the left, running work and editor status on the right.

use ui::kit::hover::ClickableHover as _;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use ui_probe::ProbeExt as _;

use crate::MiraiWindow;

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
        let git_branch = self.render_git_branch(cx);
        let editor_status = self.showing_file(cx).then(|| self.render_editor_status(cx)).flatten();
        let transfer_status = self.render_transfer_status(cx);
        let own_ram_mb =agent::winproc::own_ram_bytes() / 1_048_576;
        let dot = |color: Hsla, label: String| div().text_color(color).child(label);
        h_flex()
            .probe("status-bar", "panel", "")
            .h(ui::kit::tokens::space(6.))
            .pl(theme::sizes::ACTIVITY_BAR_WIDTH + px(8.))
            .pr_2()
            .gap_3()
            .items_center()
            .text_size(ui::synara::ui_xs_size(cx))
            .text_color(theme.muted_foreground)
            .bg(ui::synara::shell_bg(cx))
            .when(ui_probe::agent_busy(), |row| row.child(dot(theme.primary, "Agent is using the screen".to_string())))
            .children(git_branch)
            .child(
                // Only the counts that are not zero; "off" is the normal resting state, so it stays out.
                h_flex()
                    .id("pool-status")
                    .gap_3()
                    .clickable_row(cx)
                    .tooltip({
                        let summary = SharedString::from(format!("{} ready · {} busy · {} frozen · {} off · {} warm · agents {} MB", totals.ready, totals.busy, totals.frozen, totals.stopped, totals.warm, totals.ram_bytes / 1_048_576));
                        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(summary.clone()).build(window, cx)
                    })
                    .when(totals.ready > 0, |row| row.child(dot(theme.success, format!("{} ready", totals.ready))))
                    .when(totals.busy > 0, |row| row.child(dot(theme.primary, format!("{} busy", totals.busy))))
                    .when(totals.frozen > 0, |row| row.child(dot(theme.muted_foreground, format!("{} frozen", totals.frozen))))
                    .when(totals.ready + totals.busy + totals.frozen + totals.starting + totals.down == 0, |row| row.child(dot(theme.border, "agents idle".to_string())))
                    .when(totals.starting > 0, |row| row.child(dot(theme.warning, format!("{} starting", totals.starting))))
                    .when(totals.down > 0, |row| row.child(dot(theme.danger, format!("{} down", totals.down))))
                    .when(limited > 0, |row| row.child(dot(theme.warning, format!("{limited} at limit"))))
                    .on_click(cx.listener(|this, _, _, cx| this.open_accounts(cx))),
            )
            .child(div().child(format!("agents {} MB · Mirai {} MB", totals.ram_bytes / 1_048_576, own_ram_mb)))
            .child(div().flex_1())
            .children(transfer_status)
            .when_some(lsp_label, |row, label| row.child(div().child(label)))
            .when(running > 0, |row| {
                row.child(h_flex().gap_1().items_center().child(ui::spinner(theme.primary)).child(format!("{running} running")))
            })
            .child(self.render_problem_counts(cx))
            .children(editor_status)
            .when_some(APP_VERSION.get(), |row, version| row.child(div().child(format!("Mirai v{version} · Developed by White"))))
    }
}
