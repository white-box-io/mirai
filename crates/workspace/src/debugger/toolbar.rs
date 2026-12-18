//! Debug toolbar: continue/pause, stepping, restart and stop, plus the keys for them when the editor has focus.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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
        let theme = cx.theme().clone();
        let paused = matches!(self.debugger.status, DebuggerStatus::Paused { .. });
        let running = matches!(self.debugger.status, DebuggerStatus::Running);
        let icon_button = |id: &'static str, icon: &'static str, tooltip: &'static str| {
            Button::new(id)
                .ghost()
                .with_size(px(22.))
                .rounded(ui::kit::tokens::button_radius())
                .icon(ui::mirai_icon(icon))
                .tooltip(tooltip)
        };
        h_flex()
            .h(px(26.))
            .flex_none()
            .px_2()
            .gap_0p5()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .when(running, |row| {
                row.child(icon_button("debug-pause", "pause", "Pause (F6)").on_click(cx.listener(|this, _, _, cx| this.debug_pause(cx))))
            })
            .when(!running, |row| {
                row.child(
                    icon_button("debug-continue", "play", "Continue (F5)")
                        .disabled(!paused)
                        .on_click(cx.listener(|this, _, _, cx| this.debug_continue(cx))),
                )
            })
            .child(icon_button("debug-step-over", "arrow-down", "Step Over (F10)").disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_step_over(cx))))
            .child(icon_button("debug-step-in", "chevron-down", "Step Into (F11)").disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_step_in(cx))))
            .child(icon_button("debug-step-out", "chevron-up", "Step Out (Shift+F11)").disabled(!paused).on_click(cx.listener(|this, _, _, cx| this.debug_step_out(cx))))
            .child(icon_button("debug-restart", "refresh", "Restart (Ctrl+Shift+F5)").on_click(cx.listener(|this, _, _, cx| this.debug_restart(cx))))
            .child(icon_button("debug-stop", "stop", "Stop (Shift+F5)").on_click(cx.listener(|this, _, _, cx| this.debug_stop(cx))))
            .into_any_element()
    }
}
