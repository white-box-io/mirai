//! Calls to the host whose reply has not come yet. The supervisor thread owns this map; each call carries its own
//! reply function, so a caller never blocks and never polls. Activations nobody waits for are kept here too.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::session::CallResult;

/// Handed out by `HostHandle`; names one call for `cancel`.
pub type CallId = u64;

pub type ReplyFn = Box<dyn FnOnce(CallResult) + Send>;

pub fn error_result(message: &str) -> CallResult {
    CallResult::Err(Some(json!({ "message": message })))
}

struct PendingCall {
    id: CallId,
    deadline: Instant,
    reply: ReplyFn,
}

#[derive(Default)]
pub struct PendingCalls {
    by_request: HashMap<u32, PendingCall>,
}

impl PendingCalls {
    pub fn insert(&mut self, request: u32, id: CallId, deadline: Instant, reply: ReplyFn) {
        self.by_request.insert(request, PendingCall { id, deadline, reply });
    }

    /// Hands every reply that `take` finds to its caller.
    pub fn poll(&mut self, mut take: impl FnMut(u32) -> Option<CallResult>) {
        let ready: Vec<(u32, CallResult)> = self.by_request.keys().filter_map(|request| take(*request).map(|result| (*request, result))).collect();
        for (request, result) in ready {
            if let Some(call) = self.by_request.remove(&request) {
                (call.reply)(result);
            }
        }
    }

    /// Fails the call `id`; answers its request number so the host can be told to cancel it.
    pub fn cancel(&mut self, id: CallId) -> Option<u32> {
        let request = *self.by_request.iter().find(|(_, call)| call.id == id)?.0;
        let call = self.by_request.remove(&request)?;
        (call.reply)(error_result("cancelled"));
        Some(request)
    }

    /// Fails every call past its deadline; answers their request numbers.
    pub fn expire(&mut self, now: Instant) -> Vec<u32> {
        let late: Vec<u32> = self.by_request.iter().filter(|(_, call)| call.deadline <= now).map(|(request, _)| *request).collect();
        for request in &late {
            if let Some(call) = self.by_request.remove(request) {
                (call.reply)(error_result("timed out"));
            }
        }
        late
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.by_request.values().map(|call| call.deadline).min()
    }

    pub fn fail_all(&mut self, message: &str) {
        for (_, call) in self.by_request.drain() {
            (call.reply)(error_result(message));
        }
    }
}

/// How long an activation may take before it is logged.
const SLOW_ACTIVATION: Duration = Duration::from_secs(30);

struct PendingActivation {
    event: String,
    sent: Instant,
    warned: bool,
}

#[derive(Default)]
pub struct PendingActivations {
    by_request: HashMap<u32, PendingActivation>,
}

impl PendingActivations {
    pub fn insert(&mut self, request: u32, event: String, sent: Instant) {
        self.by_request.insert(request, PendingActivation { event, sent, warned: false });
    }

    pub fn is_waiting(&self, event: &str) -> bool {
        self.by_request.values().any(|activation| activation.event == event)
    }

    /// Forgets the answered request; its event name when it was an activation.
    pub fn finish(&mut self, request: u32) -> Option<String> {
        self.by_request.remove(&request).map(|activation| activation.event)
    }

    /// The events that have just become slow; each is named once.
    pub fn newly_slow(&mut self, now: Instant) -> Vec<String> {
        let slow = self.by_request.values_mut().filter(|activation| !activation.warned && now.saturating_duration_since(activation.sent) >= SLOW_ACTIVATION);
        slow.map(|activation| {
            activation.warned = true;
            activation.event.clone()
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::Reply;
    use std::sync::mpsc::{Receiver, channel};

    fn pending_with_two() -> (PendingCalls, Receiver<CallResult>, Receiver<CallResult>) {
        let (first_sender, first) = channel();
        let (second_sender, second) = channel();
        let mut pending = PendingCalls::default();
        let deadline = Instant::now() + Duration::from_secs(5);
        pending.insert(1, 10, deadline, Box::new(move |result| drop(first_sender.send(result))));
        pending.insert(2, 11, deadline, Box::new(move |result| drop(second_sender.send(result))));
        (pending, first, second)
    }

    #[test]
    fn a_reply_reaches_only_its_own_sender() {
        let (mut pending, first, second) = pending_with_two();
        pending.poll(|request| (request == 2).then_some(CallResult::Ok(Reply::Empty)));
        assert!(matches!(second.try_recv(), Ok(CallResult::Ok(Reply::Empty))));
        assert!(first.try_recv().is_err());
        pending.poll(|request| (request == 1).then_some(CallResult::Ok(Reply::Empty)));
        assert!(first.try_recv().is_ok());
    }

    #[test]
    fn cancel_fails_one_call_and_names_its_request() {
        let (mut pending, first, second) = pending_with_two();
        assert_eq!(pending.cancel(11), Some(2));
        assert!(matches!(second.try_recv(), Ok(CallResult::Err(_))));
        assert!(first.try_recv().is_err());
        assert_eq!(pending.cancel(11), None);
    }

    #[test]
    fn expired_calls_fail() {
        let (mut pending, first, _second) = pending_with_two();
        assert!(pending.expire(Instant::now()).is_empty());
        let mut late = pending.expire(Instant::now() + Duration::from_secs(6));
        late.sort();
        assert_eq!(late, [1, 2]);
        assert!(matches!(first.try_recv(), Ok(CallResult::Err(_))));
        assert!(pending.next_deadline().is_none());
    }

    #[test]
    fn an_activation_is_warned_once_and_forgotten_when_answered() {
        let mut activations = PendingActivations::default();
        let sent = Instant::now();
        activations.insert(3, "onLanguage:php".to_owned(), sent);
        assert!(activations.is_waiting("onLanguage:php"));
        assert!(activations.newly_slow(sent).is_empty());
        assert_eq!(activations.newly_slow(sent + SLOW_ACTIVATION), ["onLanguage:php"]);
        assert!(activations.newly_slow(sent + SLOW_ACTIVATION).is_empty());
        assert_eq!(activations.finish(3).as_deref(), Some("onLanguage:php"));
        assert!(!activations.is_waiting("onLanguage:php"));
        assert_eq!(activations.finish(3), None);
    }
}
