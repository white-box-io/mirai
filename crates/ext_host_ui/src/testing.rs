//! Tests from VS Code extensions' test controllers (Java, Python, Go, MuleSoft's MUnit): the window reads their tree
//! and results, and runs or stops them through the host.

use std::time::Duration;

use serde_json::{Value, json};
use vscode_exthost::main_thread::services::testing::{self as host_testing, ID_DELIMITER};

pub use host_testing::{TestItem, TestModel, TestResult, state as test_state};

use crate::ExtHost;

/// A run's call ends when the run does; when it takes longer the run is cancelled.
const LONGEST_RUN: Duration = Duration::from_secs(6 * 60 * 60);

impl ExtHost {
    /// The tests extensions found and the results of their last runs; `None` when extensions don't run.
    pub fn test_model(&self) -> Option<TestModel> {
        let linked = self.link()?;
        let model = linked.shared.lock().unwrap().services.tests.clone();
        Some(model)
    }

    /// Runs `ids` (test ids, or controller ids to run all of a controller's tests) with each controller's run
    /// profile. Answers how many controllers were asked; tests whose controller has no run profile don't run.
    pub fn run_extension_tests(&self, ids: &[String]) -> usize {
        let Some(linked) = self.link() else { return 0 };
        let requests = {
            let mut shared = linked.shared.lock().unwrap();
            let requests = host_testing::run_request(&shared.services.tests, ids);
            for request in &requests {
                if let Some(run) = request["runId"].as_str() {
                    shared.services.tests.running.insert(run.to_owned());
                }
                // The tests asked for show as queued until the controller reports on them.
                for id in request["testIds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let result = shared.services.tests.results.entry(id.to_owned()).or_default();
                    result.state = test_state::QUEUED;
                    result.messages.clear();
                }
            }
            shared.version += 1;
            requests
        };
        let count = requests.len();
        if count > 0 {
            // A cancellable call, so the host gives the run its cancellation token; nobody waits on the answer.
            let bytes = serde_json::to_vec(&json!([requests])).unwrap_or_default();
            drop(linked.handle.call("ExtHostTesting", "$runControllerTests", bytes, LONGEST_RUN));
        }
        count
    }

    /// Cancels every extension test run going on.
    pub fn stop_extension_tests(&self) {
        let Some(linked) = self.link() else { return };
        let runs: Vec<String> = linked.shared.lock().unwrap().services.tests.running.iter().cloned().collect();
        for run in runs {
            self.send("ExtHostTesting", "$cancelExtensionTestRun", vec![json!(run), Value::Null]);
        }
    }

    /// Asks every test controller to look for its tests again.
    pub fn refresh_extension_tests(&self) {
        let Some(linked) = self.link() else { return };
        let controllers: Vec<String> = linked.shared.lock().unwrap().services.tests.controllers.keys().cloned().collect();
        for controller in controllers {
            let bytes = serde_json::to_vec(&json!([controller])).unwrap_or_default();
            drop(linked.handle.call("ExtHostTesting", "$refreshTests", bytes, Duration::from_secs(120)));
        }
    }
}

/// The controller a test id belongs to.
pub fn controller_of(id: &str) -> &str {
    id.split(ID_DELIMITER).next().unwrap_or(id)
}
