//! Caller-facing events and response types.

use futures::channel::oneshot;

/// A request's answer, awaited by the caller off the UI thread.
pub type Request<T> = oneshot::Receiver<Result<T, String>>;

pub(crate) type Reply<T> = oneshot::Sender<Result<T, String>>;

/// Events the service sends to the caller on its channel.
#[derive(Clone, Debug, PartialEq)]
pub enum DebugEvent {
    Stopped {
        thread: Option<i64>,
        reason: String,
        file: Option<String>,
        line: Option<u32>,
    },
    Continued { thread: Option<i64> },
    Output { category: String, text: String },
    Terminated,
    BreakpointsVerified(Vec<VerifiedBreakpoint>),
}

/// One breakpoint's verification from the adapter.
#[derive(Clone, Debug, PartialEq)]
pub struct VerifiedBreakpoint {
    pub id: String,
    pub file: String,
    pub line: u32,
    pub verified: bool,
    pub message: Option<String>,
}

/// One scope of a stack frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub name: String,
    pub variables_reference: i64,
    pub expensive: bool,
    pub named_variables: Option<u64>,
    pub indexed_variables: Option<u64>,
}

/// One watch expression's evaluated value or error.
#[derive(Clone, Debug, PartialEq)]
pub struct WatchResult {
    pub id: String,
    pub name: String,
    pub value: Option<String>,
    pub type_name: Option<String>,
    pub error: Option<String>,
}
