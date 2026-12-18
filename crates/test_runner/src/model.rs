//! Public test model: tree nodes, states, failures, run targets and streamed events.

/// What a node in the test tree represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestKind {
    Suite,
    File,
    Test,
}

/// Lifecycle state of a test node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestState {
    NotRun,
    Running,
    Passed,
    Failed,
    Skipped,
}

/// A source position (file path relative to the project when known, 1-based line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestLocation {
    pub file: String,
    pub line: u32,
}

/// Why a test failed and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestFailure {
    pub message: String,
    pub location: Option<TestLocation>,
}

/// One node of the discovered test tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestNode {
    pub id: String,
    pub label: String,
    pub kind: TestKind,
    pub file: String,
    pub line: Option<u32>,
    pub state: TestState,
    pub duration_ms: Option<u64>,
    pub output: String,
    pub failure: Option<TestFailure>,
    pub children: Vec<TestNode>,
}

impl TestNode {
    pub fn new(id: impl Into<String>, label: impl Into<String>, kind: TestKind) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            file: String::new(),
            line: None,
            state: TestState::NotRun,
            duration_ms: None,
            output: String::new(),
            failure: None,
            children: Vec::new(),
        }
    }

    pub fn with_file(mut self, file: impl Into<String>, line: Option<u32>) -> Self {
        self.file = file.into();
        self.line = line;
        self
    }

    pub fn with_children(mut self, children: Vec<TestNode>) -> Self {
        self.children = children;
        self
    }

    /// Depth-first search for a node by id.
    pub fn find(&self, id: &str) -> Option<&TestNode> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }
}

/// Result of a single finished test, as reported by a parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestOutcome {
    pub id: String,
    pub state: TestState,
    pub duration_ms: Option<u64>,
    pub output: String,
    pub failure: Option<TestFailure>,
}

/// What to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunTarget {
    All,
    /// Path relative to the project root (forward or back slashes).
    File(String),
    /// Id of a test node from [`discover`].
    Test(String),
}

/// Events streamed to the caller over the channel passed to [`run`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestEvent {
    TestStarted {
        id: String,
    },
    TestFinished(TestOutcome),
    /// One line of process output (stdout or stderr).
    Output(String),
    RunFinished(RunSummary),
}

/// Final summary sent once when a run ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunSummary {
    pub success: bool,
    pub cancelled: bool,
    pub exit_code: Option<i32>,
}
