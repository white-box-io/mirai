//! The status bar entry for the extension host, shown only while it restarts or after it failed.

use ext_host_ui::HostTrouble;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::status_segment;
use crate::MiraiWindow;

impl MiraiWindow {
    pub(super) fn render_host_status(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let trouble = self.ext_host.read(cx).host_trouble()?;
        let failed = matches!(trouble, HostTrouble::Failed { .. });
        let (label, color, detail) = match trouble {
            HostTrouble::Restarting { attempt } => ("Extensions restarting", cx.theme().muted_foreground, format!("The extension host stopped; restart attempt {attempt}")),
            HostTrouble::Failed { error } => ("Extensions stopped", cx.theme().danger, format!("{error}\nClick to start the extension host again")),
        };
        let detail = SharedString::from(detail);
        Some(
            status_segment("status-ext-host", cx)
                .text_color(color)
                .child(label)
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(detail.clone()).build(window, cx))
                .when(!failed, |segment| segment.cursor_default())
                .when(failed, |segment| segment.on_click(cx.listener(|this, _, _, cx| this.ext_host.update(cx, |host, cx| host.restart_current(cx))))),
        )
    }
}
