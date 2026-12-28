//! The Run and Debug view of the side bar: launch configuration, debug toolbar, call stack,
//! variables, watch expressions and breakpoints. The debug console sits at the bottom.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use ui::kit::shell::icon_button::small_icon_button;
use vscode_debug::session::{StackFrame, Variable};

use super::DebuggerStatus;
use crate::MiraiWindow;
use crate::drawer::{group_label, list_row, meta_text, side_header};
use crate::settings_kit::CONTROL_HEIGHT;

const INDENT: f32 = 12.;
const TREE_ROW_HEIGHT: Pixels = px(26.);

/// The line a section shows while it has nothing to list.
fn empty_line(text: &'static str, cx: &App) -> Div {
    div().px(px(8.)).py_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(text)
}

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
    let palette = ::theme::palette(cx);
    let checkbox = div().id(id).flex_none().size(px(14.)).rounded(ui::kit::tokens::radius_xs()).flex().items_center().justify_center().cursor_pointer();
    if checked {
        checkbox.bg(palette.text).child(ui::mirai_icon("check").size(px(10.)).text_color(palette.panel))
    } else {
        checkbox.border_1().border_color(palette.text_muted)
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
        let palette = ::theme::palette(cx);
        let configs = &self.debugger.launch_configs;
        let labels: Vec<String> = configs.iter().map(|config| config.get("name").and_then(Value::as_str).unwrap_or("Unnamed").to_string()).collect();
        let selected = self.debugger.selected_config.min(labels.len().saturating_sub(1));
        let selected_label = labels.get(selected).cloned().unwrap_or_else(|| "No configurations".to_string());
        let status_text = match &self.debugger.status {
            DebuggerStatus::Installing(label) => Some((format!("Installing {label}…"), palette.text_muted)),
            DebuggerStatus::Starting => Some(("Starting…".to_string(), palette.text_muted)),
            DebuggerStatus::Error(message) => Some((message.clone(), palette.red)),
            _ => None,
        };
        let active = matches!(self.debugger.status, DebuggerStatus::Running | DebuggerStatus::Paused { .. });
        let busy = matches!(self.debugger.status, DebuggerStatus::Installing(_) | DebuggerStatus::Starting);
        let view = cx.entity();
        let config_button = Button::new("debug-config")
            .outline()
            .h(CONTROL_HEIGHT)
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
        let start_button = (!active).then(|| small_icon_button("debug-start", "play", cx).tooltip("Start debugging (F5)").disabled(busy));
        let header = side_header("Run and debug", cx).children(start_button.map(|button| button.on_click(cx.listener(|this, _, _, cx| this.debug_start(cx)))));
        let config_row = h_flex()
            .flex_none()
            .px(px(8.))
            .pb(px(8.))
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(div().flex_1().min_w_0().child(config_button))
            .when_some(status_text, |row, (text, color)| row.child(div().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(color).child(text)));
        v_flex().flex_none().child(header).child(config_row).into_any_element()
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
        v_flex().w_full().px(px(6.)).children(rows).into_any_element()
    }

    fn debug_section_header(&self, title: &'static str, open: bool, section: &'static str, state: &Entity<DebugViewState>, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let view_state = state.clone();
        group_label("", cx)
            .id(SharedString::from(format!("debug-section-{section}")))
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .hover(move |style| style.bg(palette.hover))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).text_color(palette.text_muted))
            .child(title)
            .on_click(cx.listener(move |_this, _, _, cx| {
                view_state.update(cx, |view, _| view.toggle_section(section));
                cx.notify();
            }))
            .into_any_element()
    }

    fn push_call_stack_rows(&self, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        if self.debugger.threads.is_empty() {
            rows.push(empty_line("No threads", cx).into_any_element());
            return;
        }
        let active_thread = match &self.debugger.status {
            DebuggerStatus::Paused { thread, .. } => Some(*thread),
            _ => self.debugger.threads.first().map(|thread| thread.id),
        };
        for thread in &self.debugger.threads {
            rows.push(
                list_row(SharedString::from(format!("debug-thread-{}", thread.id)), false, cx)
                    .h(TREE_ROW_HEIGHT)
                    .child(ui::mirai_icon("threads").text_color(::theme::palette(cx).text_muted))
                    .child(div().flex_1().min_w_0().truncate().child(thread.name.clone()))
                    .child(meta_text(thread.state_label(), cx))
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
        let selected = self.debugger.selected_frame == Some(frame.id);
        let frame_id = frame.id;
        let path = frame.path().map(PathBuf::from);
        let line = frame.line;
        let location = format!("{}:{}", frame.source_name(), frame.line);
        list_row(SharedString::from(format!("debug-frame-{frame_id}")), selected, cx)
            .h(TREE_ROW_HEIGHT)
            .pl(px(22.))
            .child(div().flex_1().min_w_0().truncate().child(frame.name.clone()))
            .child(meta_text(location, cx))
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
        let muted = ::theme::palette(cx).text_muted;
        if self.debugger.scopes.is_empty() {
            rows.push(empty_line("No variables", cx).into_any_element());
            return;
        }
        for scope in &self.debugger.scopes {
            let reference = scope.variables_reference;
            let expanded = self.debugger.variables.contains_key(&reference);
            rows.push(
                list_row(SharedString::from(format!("debug-scope-{reference}")), false, cx)
                    .h(TREE_ROW_HEIGHT)
                    .child(ui::mirai_icon(if expanded { "chevron-down" } else { "chevron-right" }).text_color(muted))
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
        let palette = ::theme::palette(cx);
        let reference = variable.variables_reference;
        let expandable = reference > 0;
        let expanded = expandable && self.debugger.variables.contains_key(&reference);
        let value_color = if variable.error { palette.red } else { palette.text_muted };
        let row_id = SharedString::from(format!("debug-variable-{reference}-{}-{depth}", variable.name));
        rows.push(
            list_row(row_id, false, cx)
                .h(TREE_ROW_HEIGHT)
                .pl(px(8. + depth as f32 * INDENT + 8.))
                .gap_1p5()
                .when(expandable, |row| {
                    row.child(ui::mirai_icon(if expanded { "chevron-down" } else { "chevron-right" }).text_color(palette.text_muted))
                })
                .child(div().flex_none().child(variable.name.clone()))
                .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(value_color).child(variable.value.clone()))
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
        let palette = ::theme::palette(cx);
        let watch_input = state.read(cx).watch_input.clone();
        rows.push(div().px(px(2.)).py_1().child(Input::new(&watch_input).h(CONTROL_HEIGHT)).into_any_element());
        for watch in &self.debugger.watches {
            let id = watch.id.clone();
            let result = self.debugger.watch_results.iter().find(|result| result.id == watch.id);
            let (value_text, value_color) = match result {
                Some(result) if result.error.is_some() => (result.error.clone().unwrap_or_default(), palette.red),
                Some(result) => (result.value.clone().unwrap_or_default(), palette.text_muted),
                None => (String::new(), palette.text_muted),
            };
            let remove_id = id.clone();
            rows.push(
                list_row(SharedString::from(format!("debug-watch-{id}")), false, cx)
                    .h(TREE_ROW_HEIGHT)
                    .child(div().flex_none().child(watch.name.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(value_color).child(value_text))
                    .child(
                        small_icon_button(SharedString::from(format!("debug-watch-remove-{id}")), "close", cx)
                            .tooltip("Remove watch")
                            .on_click(cx.listener(move |this, _, _, cx| this.debug_remove_watch(remove_id.clone(), cx))),
                    )
                    .into_any_element(),
            );
        }
    }

    fn push_breakpoint_rows(&self, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let palette = ::theme::palette(cx);
        if self.debugger.breakpoints.is_empty() {
            rows.push(empty_line("No breakpoints", cx).into_any_element());
        }
        for breakpoint in &self.debugger.breakpoints {
            let id = breakpoint.id.clone();
            let enabled = breakpoint.enabled;
            let label = format!("{}:{}", short_file(&breakpoint.file), breakpoint.line);
            rows.push(
                list_row(SharedString::from(format!("debug-breakpoint-{id}")), false, cx)
                    .h(TREE_ROW_HEIGHT)
                    .child(
                        debug_checkbox(SharedString::from(format!("debug-breakpoint-toggle-{id}")), enabled, cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.debug_set_breakpoint_enabled(id.clone(), !enabled, cx))),
                    )
                    .child(ui::mirai_icon("circle").text_color(if enabled { palette.red } else { palette.text_muted }))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .into_any_element(),
            );
        }
        for filter in &self.debugger.exception_filters {
            let name = filter.filter.clone();
            let enabled = filter.enabled;
            let label = if filter.label.is_empty() { filter.filter.clone() } else { filter.label.clone() };
            rows.push(
                list_row(SharedString::from(format!("debug-filter-{name}")), false, cx)
                    .h(TREE_ROW_HEIGHT)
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
