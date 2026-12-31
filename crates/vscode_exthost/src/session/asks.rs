//! Questions the session puts to the user before an extension signs in, reads an account or takes a `mirai://`
//! link. Each shows as an extension notice (`MainThreadMessageService.$showMessage` through the UI sink) under a
//! request number of our own; the UI answers it like any other, and `take_ask_answer` takes that answer here
//! instead of sending it to the host.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::Session;
use super::auth::SessionAsk;
use crate::main_thread::UiRequest;
use crate::rpc::{Arg, Reply};

/// Our question numbers start here. The host numbers its own requests from 1, so the two never meet.
const FIRST_ASK: u32 = 0xF000_0000;

pub(super) enum Question {
    /// `getSession` with `createIfNone` and no session yet: may the extension sign in?
    SignIn(SessionAsk),
    /// The provider has a session, but this extension was never allowed to use that account.
    Access(SessionAsk, Value),
    /// A `mirai://<extension>/…` link for an extension that was never allowed to take links.
    OpenUri { extension_id: String, uri: Value },
}

#[derive(Default)]
pub(super) struct Asks {
    next: u32,
    open: HashMap<u32, Question>,
}

impl Session {
    /// Shows `text` (and `detail` under it) as a notice from `extension_id` with `buttons`; the first button is the
    /// yes. Without a window (the probe) the answer is no.
    pub(super) fn ask_user(&mut self, extension_id: &str, text: String, detail: &str, buttons: &[&str], question: Question) {
        let Some(sink) = self.main.ui.clone() else {
            return self.answer_question(question, false);
        };
        let id = FIRST_ASK + self.asks.next;
        self.asks.next = (self.asks.next + 1) % 0x0FFF_FFFF;
        self.asks.open.insert(id, question);
        let commands: Vec<Value> = buttons.iter().enumerate().map(|(handle, title)| json!({ "title": title, "handle": handle, "isCloseAffordance": handle > 0 })).collect();
        // The same `source` the host sends with an extension's own messages, so the notice names the extension.
        let options = json!({ "detail": detail, "source": { "identifier": { "value": extension_id } } });
        let args = vec![Arg::Json(json!(1)), Arg::Json(json!(text)), Arg::Json(options), Arg::Json(Value::Array(commands))];
        sink(UiRequest { req: Some(id), proxy: "MainThreadMessageService", method: "$showMessage".to_owned(), args });
    }

    /// The UI's answer to one of our questions: the pressed button's handle, or nothing when the notice was closed.
    /// False when `req` is not one of ours (the answer goes to the host as usual).
    pub(super) fn take_ask_answer(&mut self, req: u32, result: &Result<Reply, Value>) -> bool {
        let Some(question) = self.asks.open.remove(&req) else { return false };
        let yes = matches!(result, Ok(Reply::Json(value)) if value.as_u64() == Some(0));
        self.answer_question(question, yes);
        true
    }

    fn answer_question(&mut self, question: Question, yes: bool) {
        match question {
            Question::SignIn(ask) if yes => self.create_session(ask),
            Question::Access(ask, session) if yes => {
                let account = session["account"]["label"].as_str().unwrap_or_default().to_owned();
                self.allow_access(&super::auth::account_key(&ask.provider, &account), &ask.extension_id);
                self.reply_later(ask.req, Ok(Reply::Json(session)));
            }
            Question::SignIn(ask) | Question::Access(ask, _) => self.refuse_session(ask.req),
            Question::OpenUri { extension_id, uri } => {
                if yes {
                    self.allow_access(super::urls::LINKS_KEY, &extension_id);
                    self.deliver_uri(&extension_id, uri);
                }
            }
        }
    }
}
