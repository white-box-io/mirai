//! Tests from VS Code extensions (Java, Python, Go, MuleSoft's MUnit and any other test controller) in the Testing
//! view: their tree joins the discovered tests under ids that start with `ext:`, and running one goes to its
//! extension.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use ext_host_ui::testing::{TestModel, controller_of, test_state};
use gpui_kit::*;
use test_runner::{RunTarget, TestFailure, TestKind, TestLocation, TestNode, TestState};

use crate::MiraiWindow;

/// Node ids of extension tests start with this, then the controller's test id.
pub(crate) const EXT_PREFIX: &str = "ext:";

/// The model last merged, so an unchanged one isn't merged again.
static MERGED: Mutex<Option<TestModel>> = Mutex::new(None);
/// How many output lines of extension runs the Testing output already shows.
static OUTPUT_SHOWN: Mutex<usize> = Mutex::new(0);

fn node_state(state: u64) -> TestState {
    match state {
        test_state::QUEUED | test_state::RUNNING => TestState::Running,
        test_state::PASSED => TestState::Passed,
        test_state::FAILED | test_state::ERRORED => TestState::Failed,
        test_state::SKIPPED => TestState::Skipped,
        _ => TestState::NotRun,
    }
}

/// The extension tests as Testing view nodes: one tree per controller.
pub(crate) fn extension_nodes(model: &TestModel, root: &Path) -> Vec<TestNode> {
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for id in model.items.keys() {
        if let Some(parent) = TestModel::parent_of(id) {
            children.entry(parent).or_default().push(id);
        }
    }
    fn build(id: &str, model: &TestModel, children: &BTreeMap<&str, Vec<&str>>, root: &Path) -> TestNode {
        let item = model.items.get(id).cloned().unwrap_or_default();
        let mut kids: Vec<TestNode> = children.get(id).into_iter().flatten().map(|child| build(child, model, children, root)).collect();
        kids.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
        let kind = if kids.is_empty() && TestModel::parent_of(id).is_some() { TestKind::Test } else { TestKind::Suite };
        let label = if item.label.is_empty() { model.controllers.get(id).cloned().unwrap_or_else(|| id.to_owned()) } else { item.label.clone() };
        let file = item.file.as_ref().map(|file| file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/")).unwrap_or_default();
        let mut node = TestNode::new(format!("{EXT_PREFIX}{id}"), label, kind).with_file(file.clone(), item.line).with_children(kids);
        if let Some(result) = model.results.get(id) {
            node.state = node_state(result.state);
            node.duration_ms = result.duration_ms;
            if !result.messages.is_empty() {
                let location = item.line.map(|line| TestLocation { file: file.clone(), line });
                node.failure = Some(TestFailure { message: result.messages.join("\n\n"), location });
            }
        }
        if node.failure.is_none()
            && let Some(error) = item.error
        {
            node.failure = Some(TestFailure { message: error, location: None });
        }
        node
    }
    model.controllers.keys().map(|controller| build(controller, model, &children, root)).collect()
}

/// The controller test ids a run target means for extension tests: `None` when it is not theirs alone.
fn target_ids(target: &RunTarget, model: &TestModel, root: &Path) -> (Vec<String>, bool) {
    match target {
        RunTarget::Test(id) => match id.strip_prefix(EXT_PREFIX) {
            Some(id) => (vec![id.to_owned()], true),
            None => (Vec::new(), false),
        },
        RunTarget::All => (model.controllers.keys().cloned().collect(), false),
        RunTarget::File(file) => {
            let wanted = file.replace('\\', "/");
            let ids = model
                .items
                .iter()
                .filter(|(_, item)| item.file.as_ref().is_some_and(|path| path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/") == wanted))
                .map(|(id, _)| id.clone())
                .collect();
            (ids, false)
        }
    }
}

impl MiraiWindow {
    /// Puts the extension tests into the Testing view, again only when they changed. New output of their runs goes
    /// to the view's output.
    pub(crate) fn merge_extension_tests(&mut self, cx: &mut Context<Self>) {
        if self.testing.project_root != self.project_root {
            return;
        }
        let Some(model) = self.ext_host.read(cx).test_model() else { return };
        {
            let mut merged = MERGED.lock().unwrap();
            if merged.as_ref() == Some(&model) {
                return;
            }
            *merged = Some(model.clone());
        }
        {
            let mut shown = OUTPUT_SHOWN.lock().unwrap();
            if model.output.len() < *shown {
                *shown = 0;
            }
            for line in &model.output[*shown..] {
                self.testing.output.push_line(line);
            }
            *shown = model.output.len();
        }
        let root = Path::new(&self.project_root).to_path_buf();
        self.testing.nodes.retain(|node| !node.id.starts_with(EXT_PREFIX));
        self.testing.nodes.extend(extension_nodes(&model, &root));
        self.refresh_test_marks(cx);
        cx.notify();
    }

    /// After discovery replaced the nodes: the extension tests go back in even when they did not change.
    pub(crate) fn remerge_extension_tests(&mut self, cx: &mut Context<Self>) {
        *MERGED.lock().unwrap() = None;
        self.merge_extension_tests(cx);
    }

    /// Runs the extension tests `target` means. True when the target was extension tests only, so nothing else runs.
    pub(crate) fn run_extension_tests_for(&mut self, target: &RunTarget, cx: &mut Context<Self>) -> bool {
        let Some(model) = self.ext_host.read(cx).test_model() else { return false };
        let (ids, only_extensions) = target_ids(target, &model, Path::new(&self.project_root));
        if !ids.is_empty() {
            let asked = self.ext_host.read(cx).run_extension_tests(&ids);
            if asked == 0 && only_extensions {
                let controller = model.controllers.get(controller_of(&ids[0])).cloned().unwrap_or_default();
                self.testing.output.push_line(&format!("* {controller} has no way to run these tests yet."));
            }
            self.merge_extension_tests(cx);
        }
        only_extensions
    }

    /// Stops the extension test runs.
    pub(crate) fn stop_extension_tests(&mut self, cx: &mut Context<Self>) {
        self.ext_host.read(cx).stop_extension_tests();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ext_host_ui::testing::{TestItem, TestResult};

    #[::core::prelude::v1::test]
    fn controllers_become_trees_with_states() {
        let mut model = TestModel::default();
        model.controllers.insert("java".into(), "Java Test Runner".into());
        model.items.insert("java".into(), TestItem::default());
        model.items.insert("java\u{0}AppTest".into(), TestItem { label: "AppTest".into(), file: Some("/p/src/AppTest.java".into()), line: Some(3), ..Default::default() });
        model.items.insert("java\u{0}AppTest\u{0}adds".into(), TestItem { label: "adds".into(), file: Some("/p/src/AppTest.java".into()), line: Some(7), ..Default::default() });
        model.results.insert("java\u{0}AppTest\u{0}adds".into(), TestResult { state: test_state::FAILED, duration_ms: Some(5), messages: vec!["boom".into()] });
        let nodes = extension_nodes(&model, Path::new("/p"));
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].label, "Java Test Runner");
        let suite = &nodes[0].children[0];
        assert_eq!((suite.kind, suite.file.as_str(), suite.line), (TestKind::Suite, "src/AppTest.java", Some(3)));
        let test = &suite.children[0];
        assert_eq!((test.kind, test.state, test.id.as_str()), (TestKind::Test, TestState::Failed, "ext:java\u{0}AppTest\u{0}adds"));
        assert_eq!(test.failure.as_ref().map(|failure| failure.message.as_str()), Some("boom"));
        assert_eq!(target_ids(&RunTarget::Test(test.id.clone()), &model, Path::new("/p")), (vec!["java\u{0}AppTest\u{0}adds".to_owned()], true));
        assert_eq!(target_ids(&RunTarget::File("src/AppTest.java".into()), &model, Path::new("/p")).0.len(), 2);
        assert!(!target_ids(&RunTarget::Test("rust:a".into()), &model, Path::new("/p")).1);
    }
}
