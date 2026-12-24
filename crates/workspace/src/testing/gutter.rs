//! Run marks beside the tests of the file the editor shows, built from the project's discovered tests.
//! A click runs that test (or that suite) through the Testing view, and its result shows on the mark.

use std::path::Path;

use editor_pane::{GutterTest, TestMarkState};
use gpui_kit::*;
use test_runner::{RunTarget, TestKind, TestNode, TestState};

use crate::MiraiWindow;

fn relative_path(path: &Path, root: &str) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// A file name that usually holds tests, so opening one discovers the project's tests.
fn looks_like_test_file(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let in_tests_folder = path.components().any(|part| matches!(part.as_os_str().to_str(), Some("tests" | "test" | "__tests__")));
    name.contains(".test.") || name.contains(".spec.") || name.ends_with("test.php") || in_tests_folder
}

fn mark_state(state: TestState) -> TestMarkState {
    match state {
        TestState::Running => TestMarkState::Running,
        TestState::Passed => TestMarkState::Passed,
        TestState::Failed => TestMarkState::Failed,
        TestState::NotRun | TestState::Skipped => TestMarkState::Idle,
    }
}

/// The tests and suites of one file (path relative to the project, `/` separators) with a line each.
pub(crate) fn marks_for_file(nodes: &[TestNode], file: &str) -> Vec<GutterTest> {
    fn walk(nodes: &[TestNode], file: &str, marks: &mut Vec<GutterTest>) {
        for node in nodes {
            if node.kind != TestKind::File
                && node.file.replace('\\', "/") == file
                && let Some(line) = node.line.filter(|line| *line > 0)
            {
                marks.push(GutterTest { line: line - 1, name: node.id.clone(), suite: node.kind == TestKind::Suite, state: mark_state(node.state) });
            }
            walk(&node.children, file, marks);
        }
    }
    let mut marks = Vec::new();
    walk(nodes, file, &mut marks);
    marks
}

impl MiraiWindow {
    /// Puts run marks beside the shown file's tests. A test-looking file discovers the project's tests first.
    pub(crate) fn refresh_test_marks(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.editor_pane.read(cx).active_file_path().map(Path::to_path_buf) else { return };
        if self.testing.project_root != self.project_root {
            if looks_like_test_file(&path) {
                self.ensure_testing_discovered(cx);
            }
            return;
        }
        let marks = marks_for_file(&self.testing.nodes, &relative_path(&path, &self.project_root));
        self.editor_pane.update(cx, |pane, cx| pane.set_test_marks(path, marks, cx));
    }

    /// A test mark was clicked: run that test (or suite) by its discovered id.
    pub(crate) fn run_test_from_editor(&mut self, id: String, cx: &mut Context<Self>) {
        self.start_run(RunTarget::Test(id), cx);
        self.refresh_test_marks(cx);
    }

    /// "Show Test Output": the Testing view, where each test's output and failure are.
    pub(crate) fn show_test_output(&mut self, cx: &mut Context<Self>) {
        self.show_side_view(crate::layout_regions::SideView::Testing, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, kind: TestKind, file: &str, line: Option<u32>, children: Vec<TestNode>) -> TestNode {
        let mut node = TestNode::new(id, id, kind);
        node.file = file.into();
        node.line = line;
        node.children = children;
        node
    }

    #[::core::prelude::v1::test]
    fn marks_come_from_the_file_tests_with_zero_based_lines() {
        let tree = vec![node("f", TestKind::File, "src/a.test.js", None, vec![
            node("s", TestKind::Suite, "src/a.test.js", Some(2), vec![node("t", TestKind::Test, "src\\a.test.js", Some(5), vec![])]),
            node("other", TestKind::Test, "src/b.test.js", Some(1), vec![]),
        ])];
        let marks = marks_for_file(&tree, "src/a.test.js");
        assert_eq!(marks.iter().map(|mark| (mark.line, mark.name.as_str(), mark.suite)).collect::<Vec<_>>(), vec![(1, "s", true), (4, "t", false)]);
    }

    #[::core::prelude::v1::test]
    fn test_files_are_recognised_by_name_or_folder() {
        assert!(looks_like_test_file(Path::new("src/a.test.ts")));
        assert!(looks_like_test_file(Path::new("tests/UserTest.php")));
        assert!(looks_like_test_file(Path::new("src/__tests__/b.js")));
        assert!(!looks_like_test_file(Path::new("src/main.rs")));
    }
}
