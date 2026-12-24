//! The Run and Debug view of the side bar: launch configuration, debug toolbar, call stack,
//! variables, watch expressions and breakpoints. The debug console sits at the bottom.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use vscode_debug::session::{StackFrame, Variable};

use super::DebuggerStatus;
use crate::MiraiWindow;

const INDENT: f32 = 12.;

/// View-only state: which sections are folded and the scroll handles. Kept in a keyed window
/// entity, so the debugger state stays plain data.
pub(crate) struct DebugViewState {
    pub(super) console_expanded: bool,
    pub(super) console_scroll: UniformListScrollHandle,
    pub(super) repl_input: Entity<InputState>,
    watch_input: Entity<InputState>,
    scroll: ScrollHandle,
    collapsed: HashSet<&'static str>,
    owner: Option<Entity<MiraiWindow>>,
    _subscriptions: Vec<Subscription>,
}

fn clear_input(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.update(cx, |input, cx| input.set_value("", window, cx));
}

impl DebugViewState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let repl_input = cx.new(|cx| InputState::new(window, cx).placeholder("Evaluate expression"));
        let watch_input = cx.new(|cx| InputState::new(window, cx).placeholder("Add watch expression"));
        let repl_subscription = cx.subscribe_in(&repl_input, window, |state, input, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::PressEnter { .. }) {
                return;
            }
            let text = input.read(cx).value().trim().to_string();
            if text.is_empty() {
                return;
            }
            clear_input(input, window, cx);
            if let Some(owner) = state.owner.clone() {
                owner.update(cx, |this, cx| this.debug_evaluate_repl(text, cx));
            }
        });
        let watch_subscription = cx.subscribe_in(&watch_input, window, |state, input, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::PressEnter { .. }) {
                return;
            }
            let text = input.read(cx).value().trim().to_string();
            if text.is_empty() {
                return;
            }
            clear_input(input, window, cx);
            if let Some(owner) = state.owner.clone() {
                owner.update(cx, |this, cx| this.debug_add_watch(text, cx));
            }
        });
        Self {
            console_expanded: false,
            console_scroll: UniformListScrollHandle::new(),
            repl_input,
            watch_input,
            scroll: ScrollHandle::new(),
            collapsed: HashSet::new(),
            owner: None,
            _subscriptions: vec![repl_subscription, watch_subscription],
        }
    }

    fn section_open(&self, section: &'static str) -> bool {
        !self.collapsed.contains(section)
    }

    fn toggle_section(&mut self, section: &'static str) {
        if !self.collapsed.remove(section) {
            self.collapsed.insert(section);
        }
    }
}

fn short_file(path: &str) -> &str {
    std::path::Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path)
}

fn debug_checkbox(id: SharedString, checked: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let checkbox = div().id(id).flex_none().size(px(14.)).rounded(ui::kit::tokens::radius_md()).flex().items_center().justify_center().cursor_pointer();
    if checked {
        checkbox.bg(theme.foreground).child(ui::mirai_icon("check").size(px(10.)).text_color(theme.background))
    } else {
        checkbox.border_1().border_color(theme.muted_foreground)
    }
}

impl MiraiWindow {
    pub(crate) fn render_debug_view(&mut self, state: &Entity<DebugViewState>, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_debug_view_ready(cx);
        let owner = cx.entity();
        state.update(cx, |view, _| {
            if view.owner.is_none() {
                view.owner = Some(owner);
            }
        });
        let header = self.render_debug_header(cx);
        let active = matches!(self.debugger.status, DebuggerStatus::Running | DebuggerStatus::Paused { .. });
        let toolbar = active.then(|| self.render_debug_toolbar(cx));
        let body = self.render_debug_body(state, cx);
        let scroll = state.read(cx).scroll.clone();
        v_flex()
            .size_full()
            .child(header)
            .children(toolbar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("debug-scroll").size_full().overflow_y_scroll().track_scroll(&scroll).child(body))
                    .vertical_scrollbar(&scroll),
            )
            .child(self.render_debug_console(state, cx))
            .into_any_element()
    }

    fn render_debug_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let configs = &self.debugger.launch_configs;
        let labels: Vec<String> = configs.iter().map(|config| config.get("name").and_then(Value::as_str).unwrap_or("Unnamed").to_string()).collect();
        let selected = self.debugger.selected_config.min(labels.len().saturating_sub(1));
        let selected_label = labels.get(selected).cloned().unwrap_or_else(|| "No configurations".to_string());
        let status_text = match &self.debugger.status {
            DebuggerStatus::Installing(label) => Some((format!("Installing {label}…"), theme.muted_foreground)),
            DebuggerStatus::Starting => Some(("Starting…".to_string(), theme.muted_foreground)),
            DebuggerStatus::Error(message) => Some((message.clone(), theme.danger)),
            _ => None,
        };
        let active = matches!(self.debugger.status, DebuggerStatus::Running | DebuggerStatus::Paused { .. });
        let busy = matches!(self.debugger.status, DebuggerStatus::Installing(_) | DebuggerStatus::Starting);
        let view = cx.entity();
        let config_button = Button::new("debug-config")
            .ghost()
            .with_size(px(22.))
            .rounded(ui::kit::tokens::button_radius())
            .label(selected_label)
            .disabled(configs.is_empty() || active)
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                for (index, label) in labels.iter().enumerate() {
                    let view = view.clone();
                    let label = label.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.debugger.selected_config = index;
                            cx.notify();
                        });
                    }));
                }
                ui::picker_menu(menu)
            });
        h_flex()
            .h(px(28.))
            .flex_none()
            .px_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_1().min_w_0().child(config_button))
            .when_some(status_text, |row, (text, color)| row.child(div().min_w_0().truncate().text_xs().text_color(color).child(text)))
            .when(!active, |row| {
                row.child(
                    Button::new("debug-start")
                        .ghost()
                        .with_size(px(22.))
                        .rounded(ui::kit::tokens::button_radius())
                        .icon(ui::mirai_icon("play"))
                        .tooltip("Start debugging (F5)")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.debug_start(cx))),
                )
            })
            .into_any_element()
    }

    fn render_debug_body(&self, state: &Entity<DebugViewState>, cx: &mut Context<Self>) -> AnyElement {
        let (stack_open, variables_open, watch_open, breakpoints_open) = {
            let view = state.read(cx);
            (view.section_open("stack"), view.section_open("variables"), view.section_open("watch"), view.section_open("breakpoints"))
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(self.debug_section_header("Call stack", stack_open, "stack", state, cx));
        if stack_open {
            self.push_call_stack_rows(&mut rows, cx);
        }
        rows.push(self.debug_section_header("Variables", variables_open, "variables", state, cx));
        if variables_open {
            self.push_variable_scope_rows(&mut rows, cx);
        }
        rows.push(self.debug_section_header("Watch", watch_open, "watch", state, cx));
        if watch_open {
            self.push_watch_rows(state, &mut rows, cx);
        }
        rows.push(self.debug_section_header("Breakpoints", breakpoints_open, "breakpoints", state, cx));
        if breakpoints_open {
            self.push_breakpoint_rows(&mut rows, cx);
        }
        v_flex().w_full().children(rows).into_any_element()
    }

    fn debug_section_header(&self, title: &'static str, open: bool, section: &'static str, state: &Entity<DebugViewState>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view_state = state.clone();
        h_flex()
            .id(SharedString::from(format!("debug-section-{section}")))
            .h(px(24.))
            .flex_none()
            .px_2()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).xsmall().text_color(theme.muted_foreground))
            .child(div().text_xs().text_color(theme.muted_foreground).child(title))
            .on_click(cx.listener(move |_this, _, _, cx| {
                view_state.update(cx, |view, _| view.toggle_section(section));
                cx.notify();
            }))
            .into_any_element()
    }

    fn push_call_stack_rows(&self, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let theme = cx.theme().clone();
        if self.debugger.threads.is_empty() {
            rows.push(ui::muted_row("No threads", cx).into_any_element());
            return;
        }
        let active_thread = match &self.debugger.status {
            DebuggerStatus::Paused { thread, .. } => Some(*thread),
            _ => self.debugger.threads.first().map(|thread| thread.id),
        };
        for thread in &self.debugger.threads {
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("debug-thread-{}", thread.id)))
                    .h(theme::sizes::ROW_HEIGHT)
                    .flex_none()
                    .px_2()
                    .gap_1p5()
                    .items_center()
                    .text_sm()
                    .child(ui::mirai_icon("threads").xsmall().text_color(theme.muted_foreground))
                    .child(div().flex_1().min_w_0().truncate().child(thread.name.clone()))
                    .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(thread.state_label()))
                    .into_any_element(),
            );
            if active_thread == Some(thread.id) {
                for frame in &self.debugger.frames {
                    rows.push(self.render_frame_row(frame, cx));
                }
            }
        }
    }

    fn render_frame_row(&self, frame: &StackFrame, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let selected = self.debugger.selected_frame == Some(frame.id);
        let frame_id = frame.id;
        let path = frame.path().map(PathBuf::from);
        let line = frame.line;
        let location = format!("{}:{}", frame.source_name(), frame.line);
        let selected_bg = ui::kit::tokens::sidebar_selected(cx);
        h_flex()
            .id(SharedString::from(format!("debug-frame-{frame_id}")))
            .h(theme::sizes::ROW_HEIGHT)
            .flex_none()
            .pl(px(22.))
            .pr_2()
            .gap_2()
            .items_center()
            .text_sm()
            .cursor_pointer()
            .when(selected, |row| row.bg(selected_bg))
            .hover(|style| style.bg(theme.list_hover))
            .child(div().flex_1().min_w_0().truncate().child(frame.name.clone()))
            .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(location))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.debug_select_frame(frame_id, cx);
                if let Some(path) = path.clone() {
                    this.open_file_at(path, Some(line), window, cx);
                }
            }))
            .into_any_element()
    }

    fn toggle_variable_node(&mut self, reference: i64, cx: &mut Context<Self>) {
        if self.debugger.variables.remove(&reference).is_none() {
            self.debug_expand_variables(reference, cx);
        }
        cx.notify();
    }

    fn push_variable_scope_rows(&self, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let theme = cx.theme().clone();
        if self.debugger.scopes.is_empty() {
            rows.push(ui::muted_row("No variables", cx).into_any_element());
            return;
        }
        for scope in &self.debugger.scopes {
            let reference = scope.variables_reference;
            let expanded = self.debugger.variables.contains_key(&reference);
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("debug-scope-{reference}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .flex_none()
                    .px_2()
                    .gap_1p5()
                    .items_center()
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.list_hover))
                    .child(ui::mirai_icon(if expanded { "chevron-down" } else { "chevron-right" }).xsmall().text_color(theme.muted_foreground))
                    .child(div().flex_1().min_w_0().truncate().child(scope.name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_variable_node(reference, cx)))
                    .into_any_element(),
            );
            if expanded {
                if let Some(variables) = self.debugger.variables.get(&reference) {
                    for variable in variables {
                        self.push_variable_rows(variable, 1, rows, cx);
                    }
                }
            }
        }
    }

    fn push_variable_rows(&self, variable: &Variable, depth: usize, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let theme = cx.theme().clone();
        let reference = variable.variables_reference;
        let expandable = reference > 0;
        let expanded = expandable && self.debugger.variables.contains_key(&reference);
        let value_color = if variable.error { theme.danger } else { theme.muted_foreground };
        let row_id = SharedString::from(format!("debug-variable-{reference}-{}-{depth}", variable.name));
        rows.push(
            h_flex()
                .id(row_id)
                .h(theme::sizes::ROW_HEIGHT)
                .flex_none()
                .pl(px(8. + depth as f32 * INDENT + 8.))
                .pr_2()
                .gap_1p5()
                .items_center()
                .text_sm()
                .cursor_pointer()
                .hover(|style| style.bg(theme.list_hover))
                .when(expandable, |row| {
                    row.child(ui::mirai_icon(if expanded { "chevron-down" } else { "chevron-right" }).xsmall().text_color(theme.muted_foreground))
                })
                .child(div().flex_none().child(variable.name.clone()))
                .child(div().flex_1().min_w_0().truncate().text_xs().text_color(value_color).child(variable.value.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if expandable {
                        this.toggle_variable_node(reference, cx);
                    }
                }))
                .into_any_element(),
        );
        if expanded {
            if let Some(children) = self.debugger.variables.get(&reference) {
                for child in children {
                    self.push_variable_rows(child, depth + 1, rows, cx);
                }
            }
        }
    }

    fn push_watch_rows(&self, state: &Entity<DebugViewState>, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let theme = cx.theme().clone();
        let watch_input = state.read(cx).watch_input.clone();
        rows.push(div().px_2().py_1().child(Input::new(&watch_input)).into_any_element());
        for watch in &self.debugger.watches {
            let id = watch.id.clone();
            let result = self.debugger.watch_results.iter().find(|result| result.id == watch.id);
            let (value_text, value_color) = match result {
                Some(result) if result.error.is_some() => (result.error.clone().unwrap_or_default(), theme.danger),
                Some(result) => (result.value.clone().unwrap_or_default(), theme.muted_foreground),
                None => (String::new(), theme.muted_foreground),
            };
            let remove_id = id.clone();
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("debug-watch-{id}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .flex_none()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .text_sm()
                    .child(div().flex_none().child(watch.name.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(value_color).child(value_text))
                    .child(
                        Button::new(SharedString::from(format!("debug-watch-remove-{id}")))
                            .ghost()
                            .with_size(px(20.))
                            .rounded(ui::kit::tokens::button_radius())
                            .icon(ui::mirai_icon("close").xsmall())
                            .tooltip("Remove watch")
                            .on_click(cx.listener(move |this, _, _, cx| this.debug_remove_watch(remove_id.clone(), cx))),
                    )
                    .into_any_element(),
            );
        }
    }

    fn push_breakpoint_rows(&self, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let theme = cx.theme().clone();
        if self.debugger.breakpoints.is_empty() {
            rows.push(ui::muted_row("No breakpoints", cx).into_any_element());
        }
        for breakpoint in &self.debugger.breakpoints {
            let id = breakpoint.id.clone();
            let enabled = breakpoint.enabled;
            let label = format!("{}:{}", short_file(&breakpoint.file), breakpoint.line);
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("debug-breakpoint-{id}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .flex_none()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .text_sm()
                    .child(
                        debug_checkbox(SharedString::from(format!("debug-breakpoint-toggle-{id}")), enabled, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.debug_set_breakpoint_enabled(id.clone(), !enabled, cx))),
                    )
                    .child(ui::mirai_icon("circle").xsmall().text_color(if enabled { theme.danger } else { theme.muted_foreground }))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .into_any_element(),
            );
        }
        for filter in &self.debugger.exception_filters {
            let name = filter.filter.clone();
            let enabled = filter.enabled;
            let label = if filter.label.is_empty() { filter.filter.clone() } else { filter.label.clone() };
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("debug-filter-{name}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .flex_none()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .text_sm()
                    .child(
                        debug_checkbox(SharedString::from(format!("debug-filter-toggle-{name}")), enabled, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.debug_set_exception_filter(name.clone(), !enabled, cx))),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .into_any_element(),
            );
        }
    }
}
