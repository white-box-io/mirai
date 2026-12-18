use super::*;

const MALFORMED_LINES_LOGGED: usize = 5;
const PERMISSION_ANSWER_TIMEOUT: Duration = Duration::from_secs(600);

pub(super) struct Reader {
    pub(super) exited: Arc<std::sync::atomic::AtomicBool>,
    pub(super) protocol: Protocol,
    pub(super) pending: PendingReplies,
    pub(super) turn_waiters: TurnWaiters,
    pub(super) running_turns: RunningTurns,
    pub(super) stdin: Arc<Mutex<AgentInput>>,
    pub(super) events: mpsc::UnboundedSender<AgentEvent>,
    pub(super) permission_policies: Arc<Mutex<HashMap<String, PermissionPolicy>>>,
    pub(super) permission_answers: Arc<Mutex<HashMap<(String, u64), oneshot::Sender<PermissionAnswer>>>>,
}

fn shortened(line: &str) -> String {
    line.chars().take(200).collect()
}

/// A key for a JSON-RPC id: numbers as they are, string ids (some agents use them) hashed, so two
/// requests never share key 0.
fn numeric_request_id(id: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    if let Some(number) = id.as_u64() {
        return number;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.to_string().hash(&mut hasher);
    hasher.finish()
}

/// Drops terminal escape sequences (ESC [ ... letter, ESC ] ... BEL/ESC \) and other control characters,
/// so a CLI that writes its terminal UI to stdout doesn't fill the log with noise.
fn without_terminal_codes(line: &str) -> String {
    let mut clean = String::with_capacity(line.len());
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            if !character.is_control() {
                clean.push(character);
            }
            continue;
        }
        match characters.next() {
            Some('[') => {
                while let Some(next) = characters.next() {
                    if next.is_ascii_alphabetic() || next == '~' {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(next) = characters.next() {
                    if next == '\u{7}' || (next == '\u{1b}' && characters.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    clean
}

#[cfg(test)]
mod terminal_code_tests {
    #[::core::prelude::v1::test]
    fn strips_csi_and_osc_sequences() {
        assert_eq!(super::without_terminal_codes("\u{1b}[?2031h\u{1b}]1337;x\u{7}hello\u{1b}[0m"), "hello");
    }
}

impl Reader {
    pub(super) async fn run(self, stdout: AgentOutput) {
        let mut lines = BufReader::new(stdout).lines();
        let mut malformed_lines = 0;
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                malformed_lines += 1;
                if malformed_lines <= MALFORMED_LINES_LOGGED {
                    let _ = self.events.send(AgentEvent::Log(format!("mirai: ignored a line that is not JSON: {}", shortened(&without_terminal_codes(&line)))));
                }
                continue;
            };
            let method = message.get("method").and_then(Value::as_str);
            let params = message.get("params").cloned().unwrap_or_default();
            match (method, message.get("id").cloned()) {
                (Some(method), Some(id)) => self.answer(method, &params, id).await,
                (Some(method), None) => self.on_notification(method, params).await,
                (None, Some(id)) => self.on_reply(&message, id).await,
                _ => {}
            }
        }
        self.exited.store(true, std::sync::atomic::Ordering::SeqCst);
        for (_, reply_sender) in self.pending.lock().await.drain() {
            let _ = reply_sender.send(Err(anyhow!("agent exited")));
        }
        self.turn_waiters.lock().await.clear();
        for (_, sender) in self.permission_answers.lock().await.drain() {
            let _ = sender.send(PermissionAnswer::Cancelled);
        }
        let _ = self.events.send(AgentEvent::Exited);
    }

    async fn on_reply(&self, message: &Value, id: Value) {
        let Some(id) = id.as_u64() else { return };
        let Some(reply_sender) = self.pending.lock().await.remove(&id) else { return };
        let outcome = match message.get("error") {
            Some(error) => {
                let message = error.get("message").and_then(Value::as_str).unwrap_or("agent error");
                let code = error.get("code").and_then(Value::as_i64);
                Err(anyhow!("{}", crate::login_needed::reply_error_message(code, message, self.protocol == Protocol::Acp)))
            }
            None => Ok(message.get("result").cloned().unwrap_or_default()),
        };
        let _ = reply_sender.send(outcome);
    }

    async fn answer(&self, method: &str, params: &Value, id: Value) {
        // Permission requests: check the session's policy.
        if self.protocol == Protocol::Acp && method == "session/request_permission" {
            let session_id = params
                .get("sessionId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let policy = self
                .permission_policies
                .lock()
                .await
                .get(&session_id)
                .copied()
                .unwrap_or_default();
            if policy == PermissionPolicy::Ask {
                let request_id = numeric_request_id(&id);
                let _ = self.events.send(AgentEvent::Log(format!("mirai: session {session_id} waits for your approval (permission request {id})")));
                let request = parse_permission_request(params, request_id);
                let (answer_sender, answer_receiver) = oneshot::channel();
                self.permission_answers
                    .lock()
                    .await
                    .insert((session_id.clone(), request_id), answer_sender);
                let _ = self.events.send(AgentEvent::PermissionRequest {
                    session_id: session_id.clone(),
                    request,
                });
                // Wait for the UI's answer on its own task: the reader must keep reading updates meanwhile.
                let stdin = self.stdin.clone();
                let answers = self.permission_answers.clone();
                let key = (session_id, request_id);
                let request_id_value = id;
                tokio::spawn(async move {
                    let answer = tokio::time::timeout(PERMISSION_ANSWER_TIMEOUT, answer_receiver).await.ok().and_then(Result::ok);
                    answers.lock().await.remove(&key);
                    let result = match answer {
                        Some(PermissionAnswer::Selected(option_id)) => {
                            json!({ "outcome": { "outcome": "selected", "optionId": option_id } })
                        }
                        Some(PermissionAnswer::Cancelled) | None => {
                            json!({ "outcome": { "outcome": "cancelled" } })
                        }
                    };
                    let reply = json!({ "jsonrpc": "2.0", "id": request_id_value, "result": result });
                    let _ = write_line(&stdin, &reply).await;
                });
                return;
            }
        }
        let answer = match self.protocol {
            Protocol::Acp => answer_acp_request(method, params).await,
            Protocol::Codex => Ok(answer_codex_request(method)),
        };
        let reply = match answer {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => {
                let _ = self.events.send(AgentEvent::Log(format!("mirai: agent request {method} failed: {error}")));
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": error.to_string() } })
            }
        };
        let _ = write_line(&self.stdin, &reply).await;
    }

    async fn on_notification(&self, method: &str, params: Value) {
        if self.protocol == Protocol::Acp {
            if method == "session/update" {
                let session_id = params.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string();
                let update = params.get("update").cloned().unwrap_or_default();
                // Emit typed events for specific update kinds, then always forward raw.
                let update_kind = update.get("sessionUpdate").and_then(Value::as_str).unwrap_or_default();
                match update_kind {
                    "usage_update" => {
                        let usage = parse_usage_update(&update);
                        let _ = self.events.send(AgentEvent::UsageUpdate {
                            session_id: session_id.clone(),
                            usage,
                        });
                    }
                    "plan" | "plan_update" => {
                        let entries = parse_plan_entries(&update);
                        let _ = self.events.send(AgentEvent::PlanUpdate {
                            session_id: session_id.clone(),
                            entries,
                        });
                    }
                    "available_commands_update" => {
                        let commands = parse_commands(&update);
                        let _ = self.events.send(AgentEvent::CommandsUpdate {
                            session_id: session_id.clone(),
                            commands,
                        });
                    }
                    _ => {}
                }
                crate::timing::first_chunk_seen(&session_id);
                let _ = self.events.send(AgentEvent::SessionUpdate { session_id, update });
            }
            return;
        }
        if method == "account/rateLimits/updated" {
            if let Some(quota) = crate::quota::parse_codex(&params) {
                let _ = self.events.send(AgentEvent::Quota(quota));
            }
            return;
        }
        let thread_id = params.get("threadId").and_then(Value::as_str).unwrap_or_default().to_string();
        if method == "turn/completed" {
            let status = params.pointer("/turn/status").and_then(Value::as_str).unwrap_or("completed");
            let error = params.pointer("/turn/error/message").and_then(Value::as_str);
            let stop_reason = match (status, error) {
                ("completed", _) => "end_turn".to_string(),
                ("interrupted", _) => "cancelled".to_string(),
                (_, Some(error)) => format!("failed: {error}"),
                (other, None) => other.to_string(),
            };
            self.running_turns.lock().await.remove(&thread_id);
            if let Some(waiter) = self.turn_waiters.lock().await.remove(&thread_id) {
                let _ = waiter.send(stop_reason);
            }
            return;
        }
        if let Some(update) = codex_to_acp_update(method, &params) {
            crate::timing::first_chunk_seen(&thread_id);
            let _ = self.events.send(AgentEvent::SessionUpdate { session_id: thread_id, update });
        }
    }
}
