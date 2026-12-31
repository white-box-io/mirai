//! The Testing view of the side bar: test tree (suite > file > test) with state dots, run controls
//! and failure details. Rows with a location open that file at its line.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use test_runner::{RunTarget, TestKind, TestNode, TestState};
use ui::kit::shell::icon_button::small_icon_button;

use crate::MiraiWindow;
use crate::drawer::{list_row, loading_note, meta_text, side_header, state_note};
use crate::settings_kit::CONTROL_HEIGHT;

const MAX_WARNING_LINES: usize = 3;
const INDENT: f32 = 12.;
const TREE_ROW_HEIGHT: Pixels = px(26.);

#[derive(Default)]
struct Counts {
    total: usize,
    passed: usize,
    failed: usize,
    running: usize,
    skipped: usize,
}

fn count(nodes: &[TestNode], counts: &mut Counts) {
    for node in nodes {
        if node.kind == TestKind::Test {
            counts.total += 1;
            match node.state {
                TestState::Passed => counts.passed += 1,
                TestState::Failed => counts.failed += 1,
                TestState::Running => counts.running += 1,
                TestState::Skipped => counts.skipped += 1,
                TestState::NotRun => {}
            }
        }
        count(&node.children, counts);
    }
}

fn summary_text(counts: &Counts, discovering: bool) -> String {
    if counts.total == 0 {
        return if discovering { "Discovering tests…".to_string() } else { "No tests".to_string() };
    }
    let mut parts = Vec::new();
    if counts.failed > 0 {
        parts.push(format!("{} failed", counts.failed));
    }
    if counts.running > 0 {
        parts.push(format!("{} running", counts.running));
    }
    if counts.passed > 0 {
        parts.push(format!("{} passed", counts.passed));
    }
    if counts.skipped > 0 {
        parts.push(format!("{} skipped", counts.skipped));
    }
    if parts.is_empty() { format!("{} tests", counts.total) } else { parts.join(", ") }
}

fn state_icon(state: TestState) -> &'static str {
    match state {
        TestState::NotRun => "circle",
        TestState::Running => "loader",
        TestState::Passed => "check-circle",
        TestState::Failed => "x-circle",
        TestState::Skipped => "minus",
    }
}

fn state_dot(state: TestState, cx: &App) -> Icon {
    let palette = ::theme::palette(cx);
    let color = match state {
        TestState::NotRun | TestState::Skipped => palette.text_muted,
        TestState::Running => palette.text_soft,
        TestState::Passed => palette.green,
        TestState::Failed => palette.red,
    };
    ui::mirai_icon(state_icon(state)).text_color(color)
}

fn format_duration(ms: u64) -> String {
    if ms < 1_000 { format!("{ms}ms") } else { format!("{:.2}s", ms as f64 / 1000.0) }
}

fn run_target_for(node: &TestNode) -> RunTarget {
    if node.kind == TestKind::Test || node.id.starts_with("rust-suite:") || node.id.starts_with("ext:") || node.file.is_empty() {
        RunTarget::Test(node.id.clone())
    } else {
        RunTarget::File(node.file.clone())
    }
}

/// Where a row's click jumps: the failure location first, then the test's own file and line.
fn location_of(node: &TestNode) -> Option<(String, Option<u32>)> {
    if let Some(failure) = &node.failure {
        if let Some(location) = &failure.location {
            return Some((location.file.clone(), Some(location.line)));
        }
    }
    if !node.file.is_empty() {
        return Some((node.file.clone(), node.line));
    }
    None
}

fn has_failure_message(node: &TestNode) -> bool {
    node.state == TestState::Failed && node.failure.as_ref().is_some_and(|failure| !failure.message.is_empty())
}

impl MiraiWindow {
    pub(crate) fn render_testing_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut counts = Counts::default();
        count(&self.testing.nodes, &mut counts);
        let header = self.render_testing_header(&counts, cx);
        let body = self.render_testing_body(cx);
        v_flex()
            .size_full()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("testing-scroll").size_full().overflow_y_scroll().track_scroll(&self.testing.scroll).child(body))
                    .vertical_scrollbar(&self.testing.scroll),
            )
            .child(self.render_testing_output(cx))
            .into_any_element()
    }

    fn render_testing_header(&self, counts: &Counts, cx: &mut Context<Self>) -> AnyElement {
        let muted = ::theme::palette(cx).text_muted;
        let running = self.testing.running;
        let empty = self.testing.nodes.is_empty();
        let header = side_header("Testing", cx)
            .when(running, |row| row.child(small_icon_button("tests-stop", "stop", cx).tooltip("Stop tests").on_click(cx.listener(|this, _, _, cx| this.stop_tests(cx)))))
            .child(
                small_icon_button("tests-run-all", "play", cx)
                    .tooltip("Run all tests")
                    .disabled(running || empty)
                    .on_click(cx.listener(|this, _, _, cx| this.start_run(RunTarget::All, cx))),
            )
            .child(
                small_icon_button("tests-refresh", "refresh", cx)
                    .tooltip("Discover tests again")
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_tests(cx))),
            );
        // Fix all fills the chat box with every failure; nothing runs until Send.
        let fix_all = (counts.failed > 1 && !running)
            .then(|| Button::new("tests-fix-all").ghost().small().label("Fix all").on_click(cx.listener(|this, _, window, cx| this.fix_all_failed_tests(window, cx))));
        let summary = h_flex()
            .flex_none()
            .min_h(px(28.))
            .pl(px(14.))
            .pr(px(8.))
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(summary_text(counts, self.testing.discovering)))
            .children(fix_all);
        v_flex().flex_none().child(header).child(summary).into_any_element()
    }

    fn render_testing_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, problem) in self.testing.problems.iter().take(MAX_WARNING_LINES).enumerate() {
            rows.push(
                h_flex()
                    .id(SharedString::from(format!("testing-warning-{index}")))
                    .min_h(px(22.))
                    .flex_none()
                    .px_3()
                    .gap_1p5()
                    .items_center()
                    .child(ui::mirai_icon("warning").text_color(palette.amber))
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.amber).child(problem.clone()))
                    .into_any_element(),
            );
        }
        if self.testing.problems.len() > MAX_WARNING_LINES {
            rows.push(
                div()
                    .px_3()
                    .pb_1()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .text_color(palette.text_muted)
                    .child(format!("+{} more problems", self.testing.problems.len() - MAX_WARNING_LINES))
                    .into_any_element(),
            );
        }
        if self.testing.discovering && self.testing.nodes.is_empty() {
            rows.push(loading_note("Discovering tests…", cx).into_any_element());
        } else if self.testing.nodes.is_empty() {
            let discover = Button::new("tests-empty-refresh").outline().h(CONTROL_HEIGHT).label("Discover again").on_click(cx.listener(|this, _, _, cx| this.refresh_tests(cx)));
            rows.push(state_note("check-circle", "No tests found", Some(discover.into_any_element()), cx).into_any_element());
        } else {
            for node in &self.testing.nodes {
                self.push_node_rows(node, 0, &mut rows, cx);
            }
        }
        v_flex().w_full().px(px(6.)).children(rows).into_any_element()
    }

    fn push_node_rows(&self, node: &TestNode, depth: usize, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let palette = ::theme::palette(cx);
        rows.push(self.render_test_row(node, depth, cx));
        if has_failure_message(node) && !self.testing.collapsed_failures.contains(&node.id) {
            if let Some(failure) = &node.failure {
                let fix_node = node.clone();
                let fix = Button::new(SharedString::from(format!("test-fix-{}", node.id)))
                    .outline()
                    .small()
                    .label("Fix")
                    .disabled(self.testing.running)
                    .on_click(cx.listener(move |this, _, window, cx| this.fix_failed_test(&fix_node, window, cx)));
                rows.push(
                    v_flex()
                        .pl(px(8. + depth as f32 * INDENT + 18.))
                        .pr_3()
                        .pb_1()
                        .gap_1()
                        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.red).child(failure.message.clone()))
                        .child(h_flex().justify_end().child(fix))
                        .into_any_element(),
                );
            }
        }
        let collapsed = self.testing.collapsed.contains(&node.id);
        if !collapsed {
            for child in &node.children {
                self.push_node_rows(child, depth + 1, rows, cx);
            }
        }
    }

    fn render_test_row(&self, node: &TestNode, depth: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let is_group = !node.children.is_empty();
        let collapsed = self.testing.collapsed.contains(&node.id);
        let group = SharedString::from(format!("test-row-group-{}", node.id));
        let location = location_of(node);
        let path_for_open = location.as_ref().map(|(file, _)| PathBuf::from(&self.project_root).join(file));
        let line_for_open = location.as_ref().and_then(|(_, line)| *line);
        let failure_toggle = has_failure_message(node);
        let failure_open = failure_toggle && !self.testing.collapsed_failures.contains(&node.id);
        let row_id = node.id.clone();
        let chevron_id = node.id.clone();
        let failure_id = node.id.clone();
        let target = run_target_for(node);
        let run_id = SharedString::from(format!("test-run-{}", node.id));

        list_row(SharedString::from(format!("test-row-{}", node.id)), false, cx)
            .group(group.clone())
            .relative()
            .h(TREE_ROW_HEIGHT)
            .pl(px(8. + depth as f32 * INDENT))
            .gap_1p5()
            .when(is_group, |row| {
                row.child(
                    div()
                        .id(SharedString::from(format!("test-chevron-{}", node.id)))
                        .flex_none()
                        .cursor_pointer()
                        .child(ui::mirai_icon(if collapsed { "chevron-right" } else { "chevron-down" }).text_color(palette.text_muted))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.testing.toggle_collapsed(&chevron_id);
                            cx.notify();
                        })),
                )
            })
            .child(state_dot(node.state, cx))
            .child(div().flex_1().min_w_0().truncate().child(node.label.clone()))
            .when_some(node.duration_ms, |row, ms| {
                row.child(meta_text(format_duration(ms), cx))
            })
            .when(failure_toggle, |row| {
                row.child(
                    div()
                        .id(SharedString::from(format!("test-failure-toggle-{}", node.id)))
                        .flex_none()
                        .cursor_pointer()
                        .child(ui::mirai_icon(if failure_open { "chevron-down" } else { "chevron-right" }).text_color(palette.red))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.testing.toggle_failure(&failure_id);
                            cx.notify();
                        })),
                )
            })
            .child(
                div().flex_none().invisible().group_hover(group, |style| style.visible()).child(
                    Button::new(run_id)
                        .ghost()
                        .with_size(px(20.))
                        .rounded(ui::kit::tokens::button_radius())
                        .icon(ui::mirai_icon("play"))
                        .tooltip("Run test")
                        .disabled(self.testing.running)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.start_run(target.clone(), cx);
                        })),
                ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(path) = path_for_open.clone() {
                    this.open_file_at(path, line_for_open, window, cx);
                } else if is_group {
                    this.testing.toggle_collapsed(&row_id);
                    cx.notify();
                } else if failure_toggle {
                    this.testing.toggle_failure(&row_id);
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn counts_and_summary_read_plainly() {
        let mut counts = Counts::default();
        assert_eq!(summary_text(&counts, false), "No tests");
        assert_eq!(summary_text(&counts, true), "Discovering tests…");
        counts.total = 3;
        assert_eq!(summary_text(&counts, false), "3 tests");
        counts.passed = 2;
        counts.failed = 1;
        assert_eq!(summary_text(&counts, false), "1 failed, 2 passed");
    }

    #[::core::prelude::v1::test]
    fn durations_show_ms_then_seconds() {
        assert_eq!(format_duration(8), "8ms");
        assert_eq!(format_duration(1_250), "1.25s");
    }

    #[::core::prelude::v1::test]
    fn row_targets_pick_the_right_run_target() {
        let test = TestNode::new("rust:a:b:c:d", "d", TestKind::Test).with_file("src/a.rs", Some(3));
        assert_eq!(run_target_for(&test), RunTarget::Test("rust:a:b:c:d".into()));
        let file = TestNode::new("file-id", "a.rs", TestKind::File).with_file("src/a.rs", None);
        assert_eq!(run_target_for(&file), RunTarget::File("src/a.rs".into()));
        let suite = TestNode::new("rust-suite:pkg", "pkg", TestKind::Suite);
        assert_eq!(run_target_for(&suite), RunTarget::Test("rust-suite:pkg".into()));
    }
}
