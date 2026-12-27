//! Debug toolbar: continue/pause, stepping, restart and stop, plus the keys for them when the editor has focus.

use gpui_kit::component::{Disableable as _, h_flex};
use gpui_kit::*;
use ui::kit::shell::icon_button::small_icon_button;

use super::DebuggerStatus;
use crate::MiraiWindow;

const EDITOR_CONTEXT: &str = "Input && mode == editor";

actions!(mirai, [DebugContinue, DebugPause, DebugStepOver, DebugStepIn, DebugStepOut, DebugRestart, DebugStop]);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

pub(crate) fn default_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("f5", DebugContinue, Some(EDITOR_CONTEXT)),
        KeyBinding::new("f6", DebugPause, Some(EDITOR_CONTEXT)),
        KeyBinding::new("f10", DebugStepOver, Some(EDITOR_CONTEXT)),
        KeyBinding::new("f11", DebugStepIn, Some(EDITOR_CONTEXT)),
        KeyBinding::new("shift-f11", DebugStepOut, Some(EDITOR_CONTEXT)),
        KeyBinding::new("ctrl-shift-f5", DebugRestart, Some(EDITOR_CONTEXT)),
        KeyBinding::new("shift-f5", DebugStop, Some(EDITOR_CONTEXT)),
    ]
}

impl MiraiWindow {
    pub(crate) fn on_debug_continue(&mut self, _: &DebugContinue, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.debugger.status, DebuggerStatus::Running | DebuggerStatus::Paused { .. }) {
            self.debug_continue(cx);
        } else {
            self.debug_start(cx);
        }
    }

    pub(crate) fn on_debug_pause(&mut self, _: &DebugPause, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_pause(cx);
    }

    pub(crate) fn on_debug_step_over(&mut self, _: &DebugStepOver, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_step_over(cx);
    }

    pub(crate) fn on_debug_step_in(&mut self, _: &DebugStepIn, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_step_in(cx);
    }

    pub(crate) fn on_debug_step_out(&mut self, _: &DebugStepOut, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_step_out(cx);
    }

    pub(crate) fn on_debug_restart(&mut self, _: &DebugRestart, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_restart(cx);
    }

    pub(crate) fn on_debug_stop(&mut self, _: &DebugStop, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_stop(cx);
    }

    pub(super) fn render_debug_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let line = ::theme::palette(cx).line;
        let paused = matches!(self.debugger.status, DebuggerStatus::Paused { .. });
        let running = matches!(self.debugger.status, DebuggerStatus::Running);
        let icon_button = |id: &'static str, icon: &'static str, tooltip: &'static str| small_icon_button(id, icon, cx).tooltip(tooltip);
        let pause_button = icon_button("debug-pause", "pause", "Pause (F6)");
        let continue_button = icon_button("debug-continue", "play", "Continue (F5)");
        let step_over_button = icon_button("debug-step-over", "arrow-down", "Step Over (F10)");
        let step_in_button = icon_button("debug-step-in", "chevron-down", "Step Into (F11)");
        let step_out_button = icon_button("debug-step-out", "chevron-up", "Step Out (Shift+F11)");
        let restart_button = icon_button("debug-restart", "refresh", "Restart (Ctrl+Shift+F5)");
        let stop_button = icon_button("debug-stop", "stop", "Stop (Shift+F5)");
        h_flex()
            .h(px(32.))
            .flex_none()
            .px(px(8.))
            .gap(px(2.))
            .items_center()
            .border_b_1()
            .border_color(line)
            .children(running.then(|| pause_button.on_click(cx.listener(|this, _, _, cx| this.debug_pause(cx)))))
            .children((!running).then(|| continue_button.disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_continue(cx)))))
            .child(step_over_button.disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_step_over(cx))))
            .child(step_in_button.disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_step_in(cx))))
            .child(step_out_button.disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_step_out(cx))))
            .child(restart_button.on_click(cx.listener(|this, _, _, cx| this.debug_restart(cx))))
            .child(stop_button.on_click(cx.listener(|this, _, _, cx| this.debug_stop(cx))))
            .into_any_element()
    }
}
