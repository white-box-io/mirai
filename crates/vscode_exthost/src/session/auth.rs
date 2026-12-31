//! MainThreadAuthentication: `vscode.authentication` (mainThreadAuthentication.ts). Extensions register sign-in
//! providers (Windsurf's "Windsurf Auth") and ask for sessions; the provider's own code in the host does the sign-in
//! (opens the browser, waits for the `mirai://` link back). As VS Code does, the user is asked before an extension
//! signs in or uses an account it was never given, and the answer is remembered per account in global storage.
//! Also the two `vscode.env` calls a sign-in makes: `asExternalUri` and the proxy lookup.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::Session;
use super::asks::Question;
use crate::main_thread::{Handled, error};
use crate::rpc::{Arg, Reply};

/// authenticationService.ts `tryActivateProvider`: how long `getSession` waits for its provider to register.
const PROVIDER_WAIT: Duration = Duration::from_secs(5);
/// Global storage entry for who may use what: `"<provider>/<account>"` (and `urls::LINKS_KEY`) -> extension ids.
/// The `$` keeps it apart from extension ids, the other keys of that file.
const ACCESS_KEY: &str = "$mirai/authentication-access";

pub(super) struct Provider {
    label: String,
}

/// One `$getSession(providerId, scopesOrRequest, extensionId, extensionName, options)` on its way.
#[derive(Debug, Clone)]
pub(super) struct SessionAsk {
    /// The host's request, answered once at the end.
    pub req: u32,
    pub provider: String,
    pub scopes: Value,
    pub extension_id: String,
    pub options: Value,
}

impl SessionAsk {
    fn wants_new(&self) -> bool {
        is_on(&self.options["forceNewSession"])
    }

    fn may_create(&self) -> bool {
        is_on(&self.options["createIfNone"]) || self.wants_new()
    }

    /// The `account` and `authorizationServer` the extension asked for, as `$getSessions` and `$createSession` take
    /// them (the host writes into this object, so it is always one).
    fn provider_options(&self) -> Value {
        let mut options = Map::new();
        for key in ["account", "authorizationServer"] {
            if !self.options[key].is_null() {
                options.insert(key.to_owned(), self.options[key].clone());
            }
        }
        Value::Object(options)
    }
}

/// `createIfNone` and `forceNewSession` are `true` or an options object.
fn is_on(value: &Value) -> bool {
    *value == Value::Bool(true) || value.is_object()
}

/// What a request of ours to the host is for.
enum Step {
    /// `$getSessions` for a `$getSession`.
    Sessions(SessionAsk),
    /// `$createSession` after the user allowed the sign-in.
    Created(SessionAsk),
    /// `$getSessions` for `$getAccounts` (the host's request number).
    Accounts(u32),
}

#[derive(Default)]
pub(super) struct Auth {
    providers: HashMap<String, Provider>,
    /// `$getSession`s whose provider has not registered yet, with when they give up.
    waiting: Vec<(Instant, SessionAsk)>,
    steps: HashMap<u32, Step>,
}

fn json_arg(args: &[Arg], index: usize) -> Value {
    match args.get(index) {
        Some(Arg::Json(value)) => value.clone(),
        Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
        _ => Value::Null,
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// A list of scopes, or a WWW-Authenticate request whose `fallbackScopes` Mirai uses (no challenge support).
fn scopes_of(value: &Value) -> Value {
    match value {
        Value::Array(_) => value.clone(),
        Value::Object(request) => request.get("fallbackScopes").filter(|scopes| scopes.is_array()).cloned().unwrap_or(json!([])),
        _ => json!([]),
    }
}

/// The access entry of one account.
pub(super) fn account_key(provider: &str, account: &str) -> String {
    format!("{provider}/{account}")
}

fn reply_value(reply: Reply) -> Value {
    match reply {
        Reply::Json(value) | Reply::JsonWithBuffers { json: value, .. } => value,
        Reply::Empty | Reply::Buffer(_) => Value::Null,
    }
}

impl Session {
    /// Sign-in, link and proxy calls; `None` for everything else.
    pub(super) fn handle_sign_in(&mut self, req: u32, proxy: &str, method: &str, args: &[Arg]) -> Option<Handled> {
        let arg = |index: usize| json_arg(args, index);
        let empty = Some(Handled::Reply(Reply::Empty));
        match (proxy, method) {
            ("MainThreadAuthentication", "$registerAuthenticationProvider") => {
                // One DTO since 1.9x; (id, label, supportsMultipleAccounts) before.
                let first = arg(0);
                let (id, label) = if first.is_object() { (text(&first["id"]), text(&first["label"])) } else { (text(&first), text(&arg(1))) };
                self.auth.providers.insert(id.clone(), Provider { label });
                self.resume_session_asks(&id);
                empty
            }
            ("MainThreadAuthentication", "$unregisterAuthenticationProvider") => {
                self.auth.providers.remove(&text(&arg(0)));
                empty
            }
            ("MainThreadAuthentication", "$ensureProvider") => {
                let id = text(&arg(0));
                if !self.auth.providers.contains_key(&id) {
                    self.start_activation(&format!("onAuthenticationRequest:{id}"));
                }
                empty
            }
            ("MainThreadAuthentication", "$getSession") => {
                let ask = SessionAsk {
                    req,
                    provider: text(&arg(0)),
                    scopes: scopes_of(&arg(1)),
                    // Argument 3, the extension's name, is not needed: the notice names it from its id.
                    extension_id: text(&arg(2)),
                    options: Some(arg(4)).filter(Value::is_object).unwrap_or(json!({})),
                };
                if self.auth.providers.contains_key(&ask.provider) {
                    self.request_sessions(ask);
                } else {
                    self.auth.waiting.push((Instant::now() + PROVIDER_WAIT, ask));
                }
                Some(Handled::Later)
            }
            ("MainThreadAuthentication", "$getAccounts") => {
                let provider = text(&arg(0));
                if !self.auth.providers.contains_key(&provider) {
                    return Some(Handled::Reply(Reply::Json(json!([]))));
                }
                let ours = self.send_values("ExtHostAuthentication", "$getSessions", vec![json!(provider), json!([]), json!({})]);
                self.auth.steps.insert(ours, Step::Accounts(req));
                Some(Handled::Later)
            }
            ("MainThreadAuthentication", "$removeSession") => {
                let ours = self.send_values("ExtHostAuthentication", "$removeSession", vec![arg(0), arg(1)]);
                self.relays.insert(ours, req);
                Some(Handled::Later)
            }
            // The provider's sessions changed (a sign-in or sign-out): every extension hears it, as in VS Code.
            ("MainThreadAuthentication", "$sendDidChangeSessions") => {
                let id = text(&arg(0));
                let label = self.auth.providers.get(&id).map_or_else(|| id.clone(), |provider| provider.label.clone());
                self.notify("ExtHostAuthentication", "$onDidChangeAuthenticationSessions", vec![json!(id), json!(label)]);
                empty
            }
            ("MainThreadUrls", "$registerUriHandler") => {
                let handle = arg(0).as_u64().unwrap_or_default() as u32;
                // An ExtensionIdentifier: `{ value, _lower }`, or a plain string from older hosts.
                let extension = arg(1);
                let id = extension["value"].as_str().or(extension.as_str()).unwrap_or_default().to_owned();
                self.register_uri_handler(handle, &id);
                empty
            }
            ("MainThreadUrls", "$unregisterUriHandler") => {
                self.unregister_uri_handler(arg(0).as_u64().unwrap_or_default() as u32);
                empty
            }
            // A desktop app reaches every URI as it is: no tunnel or port forwarding to add (mainThreadWindow.ts).
            ("MainThreadWindow", "$asExternalUri") => Some(Handled::Reply(Reply::Json(arg(0)))),
            // No system proxy lookup: requests go direct, or through `http.proxy` when the user set one (the proxy
            // agent in the host reads that setting itself).
            ("MainThreadWorkspace", "$resolveProxy") => Some(Handled::Reply(Reply::Json(json!("DIRECT")))),
            _ => None,
        }
    }

    /// Whether the host's reply `req` answers a request this module sent.
    pub(super) fn auth_waits_on(&self, req: u32) -> bool {
        self.auth.steps.contains_key(&req)
    }

    /// A reply from the host to a request of ours this module sent. False for any other reply.
    pub(super) fn take_auth_reply(&mut self, req: u32, result: Result<Reply, Option<Value>>) -> bool {
        let Some(step) = self.auth.steps.remove(&req) else { return false };
        let result = result.map(reply_value).map_err(|failure| failure.unwrap_or_else(|| error("Error", "the sign-in provider failed")));
        match step {
            Step::Accounts(waiting) => {
                let mut accounts: Vec<Value> = Vec::new();
                for session in result.unwrap_or_default().as_array().into_iter().flatten() {
                    let account = &session["account"];
                    if account.is_object() && !accounts.iter().any(|known| known["id"] == account["id"]) {
                        accounts.push(account.clone());
                    }
                }
                self.reply_later(waiting, Ok(Reply::Json(Value::Array(accounts))));
            }
            Step::Sessions(ask) => match result {
                Ok(sessions) => self.got_sessions(ask, sessions),
                Err(failure) => self.reply_later(ask.req, Err(failure)),
            },
            Step::Created(ask) => match result {
                Ok(session) => {
                    let account = session["account"]["label"].as_str().unwrap_or_default().to_owned();
                    self.allow_access(&account_key(&ask.provider, &account), &ask.extension_id);
                    self.reply_later(ask.req, Ok(Reply::Json(session)));
                }
                Err(failure) => self.reply_later(ask.req, Err(failure)),
            },
        }
        true
    }

    /// Gives up on `$getSession`s whose provider never registered. Cheap; runs on every pump.
    pub(super) fn expire_session_asks(&mut self) {
        if self.auth.waiting.is_empty() {
            return;
        }
        let now = Instant::now();
        let (expired, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.auth.waiting).into_iter().partition(|(deadline, _)| *deadline <= now);
        self.auth.waiting = waiting;
        for (_, ask) in expired {
            self.reply_later(ask.req, Err(error("Error", "Timed out waiting for authentication provider to register")));
        }
    }

    fn resume_session_asks(&mut self, provider: &str) {
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.auth.waiting).into_iter().partition(|(_, ask)| ask.provider == provider);
        self.auth.waiting = waiting;
        for (_, ask) in ready {
            self.request_sessions(ask);
        }
    }

    fn request_sessions(&mut self, ask: SessionAsk) {
        let args = vec![json!(ask.provider), ask.scopes.clone(), ask.provider_options()];
        let ours = self.send_values("ExtHostAuthentication", "$getSessions", args);
        self.auth.steps.insert(ours, Step::Sessions(ask));
    }

    /// mainThreadAuthentication.ts `doGetSession`: a session the extension may use, else a question when it asked
    /// to sign in (`createIfNone`, `forceNewSession`), else `undefined`.
    fn got_sessions(&mut self, ask: SessionAsk, sessions: Value) {
        let wanted_account = ask.options["account"]["id"].clone();
        let session = sessions.as_array().into_iter().flatten().find(|session| wanted_account.is_null() || session["account"]["id"] == wanted_account).cloned();
        let provider_label = self.auth.providers.get(&ask.provider).map_or_else(|| ask.provider.clone(), |provider| provider.label.clone());
        if let Some(session) = session.filter(|_| !ask.wants_new()) {
            let account = session["account"]["label"].as_str().unwrap_or_default().to_owned();
            if self.access_allowed(&account_key(&ask.provider, &account), &ask.extension_id) {
                return self.reply_later(ask.req, Ok(Reply::Json(session)));
            }
            if ask.may_create() {
                let text = format!("Use your {provider_label} account {account}?");
                let extension = ask.extension_id.clone();
                return self.ask_user(&extension, text, "", &["Allow", "Cancel"], Question::Access(ask, session));
            }
            return self.reply_later(ask.req, Ok(Reply::Empty));
        }
        if ask.may_create() {
            let text = format!("Sign in with {provider_label}?");
            let extension = ask.extension_id.clone();
            return self.ask_user(&extension, text, "Your browser may open to finish.", &["Sign in", "Cancel"], Question::SignIn(ask));
        }
        // Silent: VS Code would add a sign-in entry to its Accounts menu; Mirai has none, so just no session.
        self.reply_later(ask.req, Ok(Reply::Empty));
    }

    /// The user allowed the sign-in: the provider's `createSession` runs in the host (it opens the browser).
    pub(super) fn create_session(&mut self, ask: SessionAsk) {
        let args = vec![json!(ask.provider), ask.scopes.clone(), ask.provider_options()];
        let ours = self.send_values("ExtHostAuthentication", "$createSession", args);
        self.auth.steps.insert(ours, Step::Created(ask));
    }

    /// The user said no to a sign-in or to an account (the same error VS Code throws).
    pub(super) fn refuse_session(&mut self, req: u32) {
        self.reply_later(req, Err(error("Error", "User did not consent to login.")));
    }

    fn access(&mut self) -> Map<String, Value> {
        let stored = self.main.storage.initial_value(true, ACCESS_KEY);
        stored.and_then(|text| serde_json::from_str::<Value>(&text).ok()).and_then(|value| value.as_object().cloned()).unwrap_or_default()
    }

    /// Whether `extension_id` was allowed `key` (an account, or links).
    pub(super) fn access_allowed(&mut self, key: &str, extension_id: &str) -> bool {
        self.access().get(key).and_then(Value::as_array).is_some_and(|allowed| allowed.iter().any(|id| id.as_str().is_some_and(|id| id.eq_ignore_ascii_case(extension_id))))
    }

    pub(super) fn allow_access(&mut self, key: &str, extension_id: &str) {
        if extension_id.is_empty() || self.access_allowed(key, extension_id) {
            return;
        }
        let mut access = self.access();
        let allowed = access.entry(key.to_owned()).or_insert_with(|| json!([]));
        if !allowed.is_array() {
            *allowed = json!([]);
        }
        if let Some(list) = allowed.as_array_mut() {
            list.push(json!(extension_id.to_lowercase()));
        }
        self.main.storage.set_value(true, ACCESS_KEY, Value::Object(access));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_if_none_and_force_new_take_true_or_options() {
        let ask = |options: Value| SessionAsk { req: 1, provider: "p".into(), scopes: json!([]), extension_id: "a.b".into(), options };
        assert!(ask(json!({ "createIfNone": true })).may_create());
        assert!(ask(json!({ "createIfNone": { "detail": "why" } })).may_create());
        assert!(ask(json!({ "forceNewSession": true })).wants_new());
        assert!(!ask(json!({ "silent": true })).may_create());
        assert!(!ask(json!({ "createIfNone": false })).may_create());
    }

    #[test]
    fn provider_options_keep_only_what_was_given() {
        let ask = SessionAsk { req: 1, provider: "p".into(), scopes: json!([]), extension_id: "a.b".into(), options: json!({ "createIfNone": true, "account": { "id": "x", "label": "X" } }) };
        assert_eq!(ask.provider_options(), json!({ "account": { "id": "x", "label": "X" } }));
    }

    #[test]
    fn a_challenge_request_falls_back_to_its_scopes() {
        assert_eq!(scopes_of(&json!(["a"])), json!(["a"]));
        assert_eq!(scopes_of(&json!({ "challenges": [], "fallbackScopes": ["b"] })), json!(["b"]));
        assert_eq!(scopes_of(&Value::Null), json!([]));
    }
}
