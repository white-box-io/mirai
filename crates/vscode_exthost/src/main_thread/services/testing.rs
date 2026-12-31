//! `MainThreadTesting`: tests extensions find with a test controller (`tests.createTestController`, such as Java,
//! Python, Go or MuleSoft's MUnit) and the results of their runs. The tree and the states live in `TestModel`, which
//! the window's Testing view reads; a run starts with `ExtHostTesting.$runControllerTests` (see `run_request`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use super::{json_arg, str_arg};
use crate::main_thread::workspace_edit::uri_path;
use crate::main_thread::{Handled, error};
use crate::rpc::{Arg, Reply};
use crate::session::Session;

/// testId.ts `TestIdPathParts.Delimiter`: a test id is its controller's id and its parents' ids joined by it.
pub const ID_DELIMITER: char = '\0';
/// Output lines kept per window.
const OUTPUT_LINES: usize = 2_000;
/// Controllers resolve their items lazily; Mirai asks for this many levels below the controller on its own.
const AUTO_EXPAND_DEPTH: usize = 3;

/// testTypes.ts `TestResultState`.
pub mod state {
    pub const UNSET: u64 = 0;
    pub const QUEUED: u64 = 1;
    pub const RUNNING: u64 = 2;
    pub const PASSED: u64 = 3;
    pub const FAILED: u64 = 4;
    pub const SKIPPED: u64 = 5;
    pub const ERRORED: u64 = 6;
}

/// testTypes.ts `TestRunProfileBitset.Run`.
const PROFILE_RUN: u64 = 1 << 1;
/// testTypes.ts `TestItemExpandState.Expandable`.
const EXPANDABLE: u64 = 1;

#[derive(Default, Debug, Clone, PartialEq)]
pub struct TestModel {
    /// Controller id -> its label.
    pub controllers: BTreeMap<String, String>,
    /// Test id (`controller\0parent\0test`) -> the item.
    pub items: BTreeMap<String, TestItem>,
    pub profiles: Vec<TestProfile>,
    /// Test id -> the outcome of its last run.
    pub results: BTreeMap<String, TestResult>,
    /// Ids of the runs going on.
    pub running: BTreeSet<String>,
    /// What the runs printed, newest last.
    pub output: Vec<String>,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct TestItem {
    pub label: String,
    pub description: Option<String>,
    pub file: Option<PathBuf>,
    /// 1-based.
    pub line: Option<u32>,
    pub error: Option<String>,
    pub sort_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestProfile {
    pub controller: String,
    pub id: u64,
    pub label: String,
    /// `TestRunProfileBitset`.
    pub group: u64,
    pub is_default: bool,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct TestResult {
    pub state: u64,
    pub duration_ms: Option<u64>,
    pub messages: Vec<String>,
}

impl TestModel {
    /// The parent's id of a test, `None` for a controller's own root.
    pub fn parent_of(id: &str) -> Option<&str> {
        id.rsplit_once(ID_DELIMITER).map(|(parent, _)| parent)
    }

    fn depth(id: &str) -> usize {
        id.matches(ID_DELIMITER).count()
    }

    fn apply_diff(&mut self, ops: &[Value]) -> Vec<String> {
        let mut to_expand = Vec::new();
        for op in ops {
            match op["op"].as_u64() {
                // Add, Update
                Some(0) | Some(1) => {
                    let item = &op["item"];
                    let id = item["extId"].as_str().or(item["item"]["extId"].as_str()).unwrap_or_default().to_owned();
                    if id.is_empty() {
                        continue;
                    }
                    let fields = if item.get("item").is_some() { &item["item"] } else { item };
                    let entry = self.items.entry(id.clone()).or_default();
                    merge_item(entry, fields);
                    if item["expand"].as_u64() == Some(EXPANDABLE) && Self::depth(&id) < AUTO_EXPAND_DEPTH {
                        to_expand.push(id);
                    }
                }
                // Remove
                Some(3) => {
                    let id = op["itemId"].as_str().unwrap_or_default();
                    self.remove_subtree(id);
                }
                // Retire: the result is old, the test stays.
                Some(5) => {
                    if let Some(id) = op["itemId"].as_str() {
                        self.results.remove(id);
                    }
                }
                _ => {}
            }
        }
        to_expand
    }

    fn remove_subtree(&mut self, id: &str) {
        let prefix = format!("{id}{ID_DELIMITER}");
        self.items.retain(|key, _| key != id && !key.starts_with(&prefix));
        self.results.retain(|key, _| key != id && !key.starts_with(&prefix));
    }

    fn set_state(&mut self, id: &str, state: u64, duration: Option<f64>) {
        let result = self.results.entry(id.to_owned()).or_default();
        if state == state::RUNNING || state == state::QUEUED {
            result.messages.clear();
        }
        result.state = state;
        result.duration_ms = duration.map(|ms| ms.max(0.0) as u64);
    }

    fn add_messages(&mut self, id: &str, messages: &Value) {
        let result = self.results.entry(id.to_owned()).or_default();
        for message in messages.as_array().into_iter().flatten() {
            let text = message["message"].as_str().or(message["message"]["value"].as_str()).unwrap_or_default();
            let mut line = text.to_owned();
            if let (Some(expected), Some(actual)) = (message["expected"].as_str(), message["actual"].as_str()) {
                line.push_str(&format!("\nExpected: {expected}\nActual: {actual}"));
            }
            if !line.is_empty() {
                result.messages.push(line);
            }
        }
    }

    fn add_output(&mut self, text: &str) {
        for line in text.replace("\r\n", "\n").split('\n') {
            if self.output.len() == OUTPUT_LINES {
                self.output.remove(0);
            }
            self.output.push(line.to_owned());
        }
        // A trailing newline leaves an empty last line; the next output continues it.
        if text.ends_with('\n') {
            self.output.pop();
        }
    }

    /// The profile a plain run of `controller`'s tests uses: its default run profile, else its first run profile.
    pub fn run_profile(&self, controller: &str) -> Option<u64> {
        let runs: Vec<&TestProfile> = self.profiles.iter().filter(|profile| profile.controller == controller && profile.group & PROFILE_RUN != 0).collect();
        runs.iter().find(|profile| profile.is_default).or(runs.first()).map(|profile| profile.id)
    }
}

/// `ITestItem.Serialized` fields (all of them, or the ones an update carries) over `item`.
fn merge_item(item: &mut TestItem, fields: &Value) {
    if let Some(label) = fields["label"].as_str() {
        item.label = label.to_owned();
    }
    if fields.get("description").is_some() {
        item.description = fields["description"].as_str().map(str::to_owned);
    }
    if fields.get("uri").is_some() {
        item.file = uri_path(&fields["uri"]);
    }
    if fields.get("range").is_some() {
        item.line = fields["range"]["startLineNumber"].as_u64().map(|line| line as u32);
    }
    if fields.get("error").is_some() {
        item.error = fields["error"].as_str().or(fields["error"]["value"].as_str()).map(str::to_owned);
    }
    if fields.get("sortText").is_some() {
        item.sort_text = fields["sortText"].as_str().map(str::to_owned);
    }
}

static NEXT_RUN: AtomicU64 = AtomicU64::new(1);

/// The `$runControllerTests` requests that run `ids` (test ids, any controllers), one per controller, with each
/// controller's run profile; tests whose controller has no run profile are left out.
pub fn run_request(model: &TestModel, ids: &[String]) -> Vec<Value> {
    let mut by_controller: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for id in ids {
        let controller = id.split(ID_DELIMITER).next().unwrap_or_default();
        by_controller.entry(controller).or_default().push(id);
    }
    by_controller
        .into_iter()
        .filter_map(|(controller, tests)| {
            let profile = model.run_profile(controller)?;
            let run_id = format!("mirai-test-run-{}", NEXT_RUN.fetch_add(1, Ordering::Relaxed));
            Some(json!({ "controllerId": controller, "profileId": profile, "excludeExtIds": [], "testIds": tests, "runId": run_id }))
        })
        .collect()
}

impl Session {
    pub(super) fn handle_testing(&mut self, _req: u32, method: &str, args: &[Arg]) -> Option<Handled> {
        let empty = Some(Handled::Reply(Reply::Empty));
        match method {
            "$registerTestController" => {
                let (id, label) = (str_arg(args, 0), str_arg(args, 1));
                let expand = id.clone();
                self.change_services(|services| drop(services.tests.controllers.insert(id, label)));
                // The explorer would show the controller's root; ask it for the levels below.
                self.notify("ExtHostTesting", "$expandTest", vec![json!(expand), json!(AUTO_EXPAND_DEPTH)]);
                empty
            }
            "$updateController" => {
                let (id, patch) = (str_arg(args, 0), json_arg(args, 1));
                if let Some(label) = patch["label"].as_str().map(str::to_owned) {
                    self.change_services(|services| drop(services.tests.controllers.insert(id, label)));
                }
                empty
            }
            "$unregisterTestController" => {
                let id = str_arg(args, 0);
                self.change_services(|services| {
                    services.tests.controllers.remove(&id);
                    services.tests.remove_subtree(&id);
                    services.tests.profiles.retain(|profile| profile.controller != id);
                });
                empty
            }
            "$subscribeToDiffs" | "$unsubscribeFromDiffs" => empty,
            "$publishDiff" => {
                let ops = json_arg(args, 1).as_array().cloned().unwrap_or_default();
                let mut expand = Vec::new();
                self.change_services(|services| expand = services.tests.apply_diff(&ops));
                for id in expand {
                    self.notify("ExtHostTesting", "$expandTest", vec![json!(id), json!(1)]);
                }
                empty
            }
            "$publishTestRunProfile" => {
                let profile = json_arg(args, 0);
                let profile = TestProfile {
                    controller: profile["controllerId"].as_str().unwrap_or_default().to_owned(),
                    id: profile["profileId"].as_u64().unwrap_or_default(),
                    label: profile["label"].as_str().unwrap_or_default().to_owned(),
                    group: profile["group"].as_u64().unwrap_or_default(),
                    is_default: profile["isDefault"] == true,
                };
                self.change_services(|services| {
                    services.tests.profiles.retain(|known| !(known.controller == profile.controller && known.id == profile.id));
                    services.tests.profiles.push(profile);
                });
                empty
            }
            "$updateTestRunConfig" => {
                let (controller, id, update) = (str_arg(args, 0), json_arg(args, 1).as_u64().unwrap_or_default(), json_arg(args, 2));
                self.change_services(|services| {
                    if let Some(profile) = services.tests.profiles.iter_mut().find(|profile| profile.controller == controller && profile.id == id) {
                        if let Some(label) = update["label"].as_str() {
                            profile.label = label.to_owned();
                        }
                        if let Some(group) = update["group"].as_u64() {
                            profile.group = group;
                        }
                        if let Some(is_default) = update["isDefault"].as_bool() {
                            profile.is_default = is_default;
                        }
                    }
                });
                empty
            }
            "$removeTestProfile" => {
                let (controller, id) = (str_arg(args, 0), json_arg(args, 1).as_u64().unwrap_or_default());
                self.change_services(|services| services.tests.profiles.retain(|profile| !(profile.controller == controller && profile.id == id)));
                empty
            }
            "$startedExtensionTestRun" => {
                let run = json_arg(args, 0)["id"].as_str().unwrap_or_default().to_owned();
                self.change_services(|services| drop(services.tests.running.insert(run)));
                empty
            }
            "$startedTestRunTask" => {
                let run = str_arg(args, 0);
                self.change_services(|services| drop(services.tests.running.insert(run)));
                empty
            }
            "$finishedExtensionTestRun" | "$finishedTestRunTask" => {
                let run = str_arg(args, 0);
                self.change_services(|services| {
                    services.tests.running.remove(&run);
                    // Tests still queued or running when their run ended did not run.
                    for result in services.tests.results.values_mut() {
                        if result.state == state::QUEUED || result.state == state::RUNNING {
                            result.state = state::SKIPPED;
                        }
                    }
                });
                empty
            }
            "$addTestsToRun" => {
                let items: Vec<Value> = json_arg(args, 2).as_array().into_iter().flatten().map(|item| json!({ "op": 0, "item": { "item": item } })).collect();
                self.change_services(|services| drop(services.tests.apply_diff(&items)));
                empty
            }
            "$updateTestStateInRun" => {
                let (test, state, duration) = (str_arg(args, 2), json_arg(args, 3).as_u64().unwrap_or_default(), json_arg(args, 4).as_f64());
                self.change_services(|services| services.tests.set_state(&test, state, duration));
                empty
            }
            "$appendTestMessagesInRun" => {
                let (test, messages) = (str_arg(args, 2), json_arg(args, 3));
                self.change_services(|services| services.tests.add_messages(&test, &messages));
                empty
            }
            "$appendOutputToRun" => {
                let text = match args.get(2) {
                    Some(Arg::Buffer(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
                    _ => json_arg(args, 2).as_str().unwrap_or_default().to_owned(),
                };
                self.change_services(|services| services.tests.add_output(&text));
                empty
            }
            "$applyTestRunUpdates" => {
                let (json, buffers) = match args.get(2) {
                    Some(Arg::JsonWithBuffers { json, buffers }) => (json.clone(), buffers.clone()),
                    Some(Arg::Json(json)) => (json.clone(), Vec::new()),
                    _ => (Value::Null, Vec::new()),
                };
                self.change_services(|services| apply_run_updates(&mut services.tests, &json, &buffers));
                empty
            }
            "$appendCoverage" | "$markTestRetired" => empty,
            "$getCoverageDetails" => Some(Handled::Reply(Reply::Json(json!([])))),
            // An extension starting a run of other controllers' tests (`tests.runTests`) has no Mirai side yet.
            "$runTests" => Some(Handled::Error(error("Error", "running tests from an extension is not supported yet"))),
            _ => None,
        }
    }
}

/// `TestRunUpdate[]`: tests added to the run, state changes, messages and output.
fn apply_run_updates(model: &mut TestModel, updates: &Value, buffers: &[Vec<u8>]) {
    for update in updates.as_array().into_iter().flatten() {
        let test = update["testId"].as_str().unwrap_or_default();
        match update["type"].as_str() {
            Some("tests") => {
                let items: Vec<Value> = update["tests"].as_array().into_iter().flatten().map(|item| json!({ "op": 0, "item": { "item": item } })).collect();
                model.apply_diff(&items);
            }
            Some("state") => model.set_state(test, update["state"].as_u64().unwrap_or_default(), update["duration"].as_f64()),
            Some("messages") => model.add_messages(test, &update["messages"]),
            Some("output") => {
                let output = &update["output"];
                let text = match output["$$ref$$"].as_u64().and_then(|index| buffers.get(index as usize)) {
                    Some(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    None => output.as_str().unwrap_or_default().to_owned(),
                };
                model.add_output(&text);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(id: &str, label: &str, expand: u64) -> Value {
        json!({ "op": 0, "item": { "expand": expand, "item": { "extId": id, "label": label, "tags": [], "busy": false, "uri": { "scheme": "file", "authority": "", "path": "/p/a.java" }, "range": { "startLineNumber": 4, "startColumn": 1, "endLineNumber": 9, "endColumn": 1 }, "description": null, "error": null, "sortText": null } } })
    }

    #[test]
    fn diffs_build_the_tree_and_ask_for_children() {
        let mut model = TestModel::default();
        let root = "java";
        let suite = format!("java{ID_DELIMITER}AppTest");
        let test = format!("{suite}{ID_DELIMITER}adds");
        let expand = model.apply_diff(&[add(root, "Java", 1), add(&suite, "AppTest", 1), add(&test, "adds", 0)]);
        assert_eq!(expand, vec![root.to_owned(), suite.clone()]);
        assert_eq!(model.items[&test].line, Some(4));
        assert_eq!(TestModel::parent_of(&test), Some(suite.as_str()));
        model.apply_diff(&[json!({ "op": 1, "item": { "extId": test, "item": { "label": "adds two" } } })]);
        assert_eq!(model.items[&test].label, "adds two");
        model.apply_diff(&[json!({ "op": 3, "itemId": suite })]);
        assert_eq!(model.items.keys().collect::<Vec<_>>(), vec!["java"]);
    }

    #[test]
    fn run_updates_set_states_messages_and_output() {
        let mut model = TestModel::default();
        let updates = json!([
            { "type": "state", "taskId": "t", "testId": "c\u{0}a", "state": state::FAILED, "duration": 12.4 },
            { "type": "messages", "taskId": "t", "testId": "c\u{0}a", "messages": [{ "type": 0, "message": "boom", "expected": "1", "actual": "2" }] },
            { "type": "output", "taskId": "t", "output": { "$$ref$$": 0 } }
        ]);
        apply_run_updates(&mut model, &updates, &[b"line one\nline two\n".to_vec()]);
        let result = &model.results["c\u{0}a"];
        assert_eq!((result.state, result.duration_ms), (state::FAILED, Some(12)));
        assert_eq!(result.messages, vec!["boom\nExpected: 1\nActual: 2".to_owned()]);
        assert_eq!(model.output, vec!["line one".to_owned(), "line two".to_owned()]);
    }

    #[test]
    fn runs_use_each_controllers_default_run_profile() {
        let mut model = TestModel::default();
        model.profiles.push(TestProfile { controller: "java".into(), id: 7, label: "Debug".into(), group: 1 << 2, is_default: true });
        model.profiles.push(TestProfile { controller: "java".into(), id: 3, label: "Run".into(), group: PROFILE_RUN, is_default: true });
        let requests = run_request(&model, &[format!("java{ID_DELIMITER}AppTest"), "python\u{0}x".to_owned()]);
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["profileId"], 3);
        assert_eq!(requests[0]["testIds"][0], format!("java{ID_DELIMITER}AppTest"));
    }
}
