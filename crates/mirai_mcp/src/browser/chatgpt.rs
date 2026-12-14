//! `browser_ask_ai`: types a question into a chat AI site (ChatGPT, Gemini) in Mirai's Browser pane and
//! returns the finished answer. Each site lists several selectors, newest first, so a site redesign
//! falls back to the next one. One question at a time; the answer is done when its text stops
//! changing and no Stop button shows.

use std::time::Duration;

use browser_bridge::BrowserCommand;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::{REPLY_LIMIT, send};

const ANSWER_LIMIT: Duration = Duration::from_secs(180);
const COMPOSER_LIMIT: Duration = Duration::from_secs(20);
const POLL_EVERY: Duration = Duration::from_millis(1000);
const STABLE_POLLS: u32 = 2;

static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

struct ChatSite {
    name: &'static str,
    home: &'static str,
    composers: &'static [&'static str],
    answers: &'static [&'static str],
}

const SITES: [ChatSite; 3] = [
    ChatSite {
        name: "chatgpt",
        home: "https://chatgpt.com/",
        composers: &["#prompt-textarea", ".ProseMirror[contenteditable=true]", "div[contenteditable=true]", "textarea"],
        answers: &["[data-dil-response]", "[data-message-author-role=assistant]", "article .markdown"],
    },
    ChatSite {
        name: "gemini",
        home: "https://gemini.google.com/app",
        composers: &["rich-textarea .ql-editor", ".ql-editor.textarea", "div[contenteditable=true][role=textbox]", "textarea"],
        answers: &["model-response message-content", "model-response", ".model-response-text"],
    },
    ChatSite {
        name: "aistudio",
        home: "https://aistudio.google.com/prompts/new_chat",
        composers: &["ms-prompt-input-wrapper textarea", "textarea.cdk-textarea-autosize", "textarea"],
        answers: &["ms-chat-turn.agent-turn ms-prompt-chunk", "ms-chat-turn.agent-turn .turn-content", ".chat-turn-container.model .turn-content", "ms-chat-turn.agent-turn"],
    },
];

fn site_named(name: &str) -> Option<&'static ChatSite> {
    SITES.iter().find(|site| site.name == name)
}

fn selector_list(selectors: &[&str]) -> String {
    serde_json::to_string(selectors).unwrap_or_else(|_| "[]".into())
}

/// The first composer selector that matches a visible element, or "".
fn find_composer_script(site: &ChatSite) -> String {
    format!(
        "(() => {{ for (const selector of {}) {{ const element = document.querySelector(selector); if (element && element.getClientRects().length) return selector; }} return ''; }})()",
        selector_list(site.composers)
    )
}

/// How many answers, the last one's text, whether a reply is still streaming, and the page address.
fn read_answers_script(site: &ChatSite) -> String {
    format!(
        "(() => {{
  let answers = [];
  for (const selector of {}) {{ answers = [...document.querySelectorAll(selector)]; if (answers.length) break; }}
  const streaming = [...document.querySelectorAll('button')].some(button => /stop/i.test(button.getAttribute('aria-label') || button.dataset.testid || ''));
  return {{ count: answers.length, last: answers.length ? answers[answers.length - 1].innerText.trim() : '', streaming, url: location.href }};
}})()",
        selector_list(site.answers)
    )
}

#[derive(Default)]
struct Answers {
    count: u64,
    last: String,
    streaming: bool,
    url: String,
}

fn failed(reply: &Value) -> Option<String> {
    reply.get("error").map(|error| error.as_str().map(String::from).unwrap_or_else(|| error.to_string()))
}

async fn eval(script: String) -> Result<Value, String> {
    let reply = send(BrowserCommand::Eval { script }, None, REPLY_LIMIT).await;
    match failed(&reply) {
        Some(error) => Err(error),
        None => Ok(reply.get("result").cloned().unwrap_or_default()),
    }
}

async fn read_answers(site: &ChatSite) -> Result<Answers, String> {
    let result = eval(read_answers_script(site)).await?;
    Ok(Answers {
        count: result.get("count").and_then(Value::as_u64).unwrap_or(0),
        last: result.get("last").and_then(Value::as_str).unwrap_or_default().to_string(),
        streaming: result.get("streaming").and_then(Value::as_bool).unwrap_or(false),
        url: result.get("url").and_then(Value::as_str).unwrap_or_default().to_string(),
    })
}

/// Opens the site when needed and returns the composer selector that works on it now.
async fn open_chat(site: &ChatSite, new_chat: bool) -> Result<String, String> {
    let host = site.home.split('/').nth(2).unwrap_or_default();
    let on_site = read_answers(site).await.map(|answers| answers.url.contains(host)).unwrap_or(false);
    if new_chat || !on_site {
        let opened = send(BrowserCommand::Open { url: site.home.to_string() }, None, REPLY_LIMIT).await;
        if let Some(error) = failed(&opened) {
            return Err(error);
        }
    }
    let deadline = tokio::time::Instant::now() + COMPOSER_LIMIT;
    loop {
        let found = eval(find_composer_script(site)).await.unwrap_or_default();
        if let Some(selector) = found.as_str().filter(|selector| !selector.is_empty()) {
            return Ok(selector.to_string());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!("{}'s message box did not show. Is the account logged in?", site.name));
        }
        tokio::time::sleep(POLL_EVERY).await;
    }
}

async fn send_question(composer: &str, question: &str) -> Result<(), String> {
    let typed = send(BrowserCommand::Type { selector: composer.to_string(), text: question.to_string() }, None, REPLY_LIMIT).await;
    if let Some(error) = failed(&typed) {
        return Err(error);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let clicked = eval(click_send_script(composer)).await?;
    if clicked.as_bool() == Some(true) {
        return Ok(());
    }
    let pressed = send(BrowserCommand::Press { key: "Enter".to_string(), selector: composer.to_string() }, None, REPLY_LIMIT).await;
    failed(&pressed).map_or(Ok(()), Err)
}

/// Clicks the site's Send button when one is enabled; false when there is none (then Enter is used).
/// Enter alone can add a new line instead of sending on some sites.
fn click_send_script(composer: &str) -> String {
    let composer = serde_json::to_string(composer).unwrap_or_default();
    format!(
        "(() => {{
  const composer = document.querySelector({composer});
  const form = composer && (composer.closest('form') || composer.closest('fieldset') || composer.parentElement?.parentElement?.parentElement);
  const scopes = [form, document].filter(Boolean);
  const pattern = /^(send|submit|run)\\b/i;
  for (const scope of scopes) {{
    const button = [...scope.querySelectorAll('button')].find(button => !button.disabled && (button.dataset.testid === 'send-button' || pattern.test(button.getAttribute('aria-label') || button.innerText.trim() || '')));
    if (button) {{ button.click(); return true; }}
  }}
  return false;
}})()"
    )
}

/// Waits for a new answer whose text holds still for `STABLE_POLLS` polls with no Stop button.
async fn wait_for_answer(site: &ChatSite, answers_before: u64) -> Result<String, String> {
    let deadline = tokio::time::Instant::now() + ANSWER_LIMIT;
    let mut last_text = String::new();
    let mut stable_polls = 0;
    loop {
        tokio::time::sleep(POLL_EVERY).await;
        let answers = read_answers(site).await?;
        let has_new_answer = answers.count > answers_before && !answers.last.is_empty();
        if has_new_answer && !answers.streaming && answers.last == last_text {
            stable_polls += 1;
            if stable_polls >= STABLE_POLLS {
                return Ok(answers.last);
            }
        } else {
            stable_polls = 0;
        }
        last_text = answers.last;
        if tokio::time::Instant::now() >= deadline {
            let seconds = ANSWER_LIMIT.as_secs();
            return Err(format!("{} did not finish in {seconds} seconds. Partial answer: {last_text}", site.name));
        }
    }
}

async fn ask(site: &ChatSite, question: &str, new_chat: bool) -> Result<Value, String> {
    let composer = open_chat(site, new_chat).await?;
    let answers_before = read_answers(site).await?.count;
    send_question(&composer, question).await?;
    let answer = wait_for_answer(site, answers_before).await?;
    let chat_url = read_answers(site).await.map(|answers| answers.url).unwrap_or_default();
    Ok(json!({ "site": site.name, "answer": answer, "chat": chat_url }))
}

pub(super) async fn run(arguments: &Value) -> Value {
    let Some(question) = arguments.get("question").and_then(Value::as_str).filter(|text| !text.trim().is_empty()) else {
        return json!({ "error": "question is required" });
    };
    let site_name = arguments.get("site").and_then(Value::as_str).unwrap_or("chatgpt");
    let Some(site) = site_named(site_name) else {
        let names: Vec<&str> = SITES.iter().map(|site| site.name).collect();
        return json!({ "error": format!("unknown site {site_name}; use one of {}", names.join(", ")) });
    };
    let new_chat = arguments.get("new_chat").and_then(Value::as_bool).unwrap_or(false);
    let _turn = ONE_AT_A_TIME.lock().await;
    ask(site, question, new_chat).await.unwrap_or_else(|error| json!({ "error": error }))
}
