//! Run buttons beside each test in the editor gutter, in the breakpoint column.
//!
//! Like breakpoints, the pane never runs anything itself: the window sends the marks for a file with
//! [`EditorPane::set_test_marks`] (with each test's last result), and a click asks it to run with
//! [`EditorPaneEvent::RunTest`]. A line with a breakpoint shows the breakpoint; F9 and the editor's
//! right-click menu still reach both.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::{EditorPane, EditorPaneEvent};

const ICON_SIZE: f32 = 11.;

/// What a test's mark shows: not run yet, running, or the last result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestMarkState {
    Idle,
    Running,
    Passed,
    Failed,
}

/// One test (or a group of tests, `suite`) on a 0-based line, with the name the runner uses for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GutterTest {
    pub line: u32,
    pub name: String,
    pub suite: bool,
    pub state: TestMarkState,
}

/// The marks of each file, sorted by line.
#[derive(Default)]
pub(crate) struct TestGutter {
    marks: HashMap<PathBuf, Vec<GutterTest>>,
}

impl TestGutter {
    /// Replaces a file's marks. True when the shown state changed.
    fn set(&mut self, path: PathBuf, mut marks: Vec<GutterTest>) -> bool {
        marks.sort_by_key(|mark| mark.line);
        marks.dedup_by_key(|mark| mark.line);
        // A file with no marks is not in the map, so "none" must equal "absent". Otherwise every call for a file
        // without tests reports a change, the pane notifies, the window's observer sets the marks again, and the
        // window loops forever ("Not responding", 1.40.0).
        let shown = self.marks.get(&path).map(Vec::as_slice).unwrap_or(&[]);
        if shown == marks.as_slice() {
            return false;
        }
        if marks.is_empty() {
            self.marks.remove(&path);
        } else {
            self.marks.insert(path, marks);
        }
        true
    }

    pub(crate) fn at(&self, path: &Path, line: u32) -> Option<&GutterTest> {
        let marks = self.marks.get(path)?;
        marks.binary_search_by_key(&line, |mark| mark.line).ok().map(|index| &marks[index])
    }

    fn has_file(&self, path: &Path) -> bool {
        self.marks.contains_key(path)
    }
}

impl EditorPane {
    /// The tests found in one file and their last results (an empty list removes the marks).
    pub fn set_test_marks(&mut self, path: PathBuf, marks: Vec<GutterTest>, cx: &mut Context<Self>) {
        if self.tests.set(path, marks) {
            cx.notify();
        }
    }

    /// The test on a line of the shown file, if there is one.
    pub(crate) fn test_on_line(&self, line: u32) -> Option<(PathBuf, GutterTest)> {
        let file = self.files.get(self.active)?;
        self.tests.at(&file.path, line).map(|mark| (file.path.clone(), mark.clone()))
    }

    /// A click on a test's mark: ask the window to run it.
    pub(crate) fn run_test_on_line(&mut self, line: u32, cx: &mut Context<Self>) -> bool {
        let Some((path, mark)) = self.test_on_line(line) else { return false };
        cx.emit(EditorPaneEvent::RunTest { path, name: mark.name });
        true
    }

    /// The play, running, passed and failed marks over the gutter of the visible rows.
    pub(crate) fn render_test_marks(&self, cx: &App) -> Option<AnyElement> {
        let file = self.files.get(self.active)?;
        if !self.tests.has_file(&file.path) {
            return None;
        }
        let area = self.text_area.get();
        let state = file.editor.read(cx);
        let column = self.breakpoint_column(cx)?;
        let hover = self.breakpoint_hover();
        let theme = cx.theme();
        let mut icons = Vec::new();
        for (line, bounds) in crate::breakpoint_gutter::visible_rows(&state, area) {
            let Some(mark) = self.tests.at(&file.path, line) else { continue };
            if self.has_breakpoint(&file.path, line) {
                continue;
            }
            let (name, color) = match mark.state {
                TestMarkState::Idle if hover == Some(line) => ("play", theme.foreground),
                TestMarkState::Idle => ("play", theme.muted_foreground),
                TestMarkState::Running => ("loader", theme.muted_foreground),
                TestMarkState::Passed => ("check", theme.success),
                TestMarkState::Failed => ("x-circle", theme.danger),
            };
            let top = f32::from(bounds.top() - area.origin.y) + (f32::from(bounds.size.height) - ICON_SIZE) / 2.;
            icons.push(div().absolute().left(px(column - 1.5)).top(px(top)).child(ui::mirai_icon(name).size(px(ICON_SIZE)).text_color(color)).into_any_element());
        }
        (!icons.is_empty()).then(|| div().absolute().top(px(0.)).left(px(0.)).size_full().children(icons).into_any_element())
    }
}

/// The right-click menu's test items, for the gutter row under the pointer.
pub(crate) fn test_menu_items(menu: PopupMenu, pane: WeakEntity<EditorPane>, cx: &App) -> PopupMenu {
    let Some(entity) = pane.upgrade() else { return menu };
    let pane_ref = entity.read(cx);
    let Some(line) = pane_ref.breakpoint_hover() else { return menu };
    let Some((path, mark)) = pane_ref.test_on_line(line) else { return menu };
    let what = if mark.suite { "Tests" } else { "Test" };
    let item = |label: String, event: EditorPaneEvent| {
        let pane = pane.clone();
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            let event = event.clone();
            let _ = pane.update(cx, |_, cx| cx.emit(event));
        })
    };
    menu.item(item(format!("Run {what}"), EditorPaneEvent::RunTest { path: path.clone(), name: mark.name.clone() }))
        .item(item("Show Test Output".into(), EditorPaneEvent::ShowTestOutput { path, name: mark.name }))
        .separator()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(line: u32, name: &str) -> GutterTest {
        GutterTest { line, name: name.into(), suite: false, state: TestMarkState::Idle }
    }

    #[::core::prelude::v1::test]
    fn marks_are_found_by_line_and_replaced_per_file() {
        let mut gutter = TestGutter::default();
        assert!(gutter.set(PathBuf::from("a.rs"), vec![mark(9, "b"), mark(2, "a")]));
        assert_eq!(gutter.at(Path::new("a.rs"), 2).map(|mark| mark.name.as_str()), Some("a"));
        assert!(gutter.at(Path::new("a.rs"), 3).is_none());
        assert!(!gutter.set(PathBuf::from("a.rs"), vec![mark(2, "a"), mark(9, "b")]));
        assert!(gutter.set(PathBuf::from("a.rs"), Vec::new()));
        assert!(!gutter.has_file(Path::new("a.rs")));
    }

    /// The 1.40.0 freeze: setting "no marks" on a file that has none must not count as a change, or the pane and
    /// the window notify each other forever.
    #[::core::prelude::v1::test]
    fn no_marks_on_a_file_without_marks_is_not_a_change() {
        let mut gutter = TestGutter::default();
        assert!(!gutter.set(PathBuf::from("main.rs"), Vec::new()));
        assert!(!gutter.set(PathBuf::from("main.rs"), Vec::new()));
        assert!(gutter.set(PathBuf::from("main.rs"), vec![mark(1, "t")]));
        assert!(gutter.set(PathBuf::from("main.rs"), Vec::new()));
        assert!(!gutter.set(PathBuf::from("main.rs"), Vec::new()));
    }
}
