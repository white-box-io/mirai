//! Questions from pages (dialogs, site logins, camera and location access) and HTTP error notices.
//! For a person they show as a bar above the page. While an agent command runs on the tab, they are
//! answered for the agent at once and added to the command's answer under "dialogs".

use super::*;
use crate::browser_engine::page_dialogs::{PagePrompt, PromptAnswer, PromptKind};

pub(crate) enum PromptSource {
    Page(PagePrompt),
    ClearBrowsingData,
}

pub(crate) struct PromptBar {
    pub source: PromptSource,
    pub title: String,
    pub detail: String,
    pub accept_label: &'static str,
    /// Empty: the bar has only the accept button (an alert).
    pub deny_label: &'static str,
    pub text_input: Option<Entity<InputState>>,
    pub password_input: Option<Entity<InputState>>,
}

fn kind_name(kind: &PromptKind) -> &'static str {
    match kind {
        PromptKind::Alert => "alert",
        PromptKind::Confirm => "confirm",
        PromptKind::Prompt { .. } => "prompt",
        PromptKind::BeforeUnload => "leave-page warning",
        PromptKind::Permission => "permission request",
        PromptKind::Login => "login request",
    }
}

/// What an agent's command answers for the page: accept alerts and leave-page warnings, refuse the rest.
fn agent_answer(kind: &PromptKind) -> PromptAnswer {
    match kind {
        PromptKind::Alert | PromptKind::BeforeUnload => PromptAnswer::accepted(),
        _ => PromptAnswer::denied(),
    }
}

fn dialog_note(prompt: &PagePrompt, answer: &PromptAnswer) -> Value {
    let handled = if answer.accepted { "accepted" } else { "dismissed" };
    json!({ "kind": kind_name(&prompt.kind), "message": prompt.message, "site": prompt.origin, "handled": handled })
}

/// "Not found", "Server error"... for the notice under the toolbar.
pub(crate) fn http_status_text(status: u16) -> &'static str {
    match status {
        400 => "bad request",
        401 => "sign-in needed",
        403 => "forbidden",
        404 => "not found",
        408 => "request timed out",
        429 => "too many requests",
        500 => "server error",
        502 => "bad gateway",
        503 => "service unavailable",
        504 => "gateway timeout",
        400..=499 => "request refused",
        _ => "server error",
    }
}

fn new_input(placeholder: &'static str, masked: bool, window: &mut Window, cx: &mut Context<MiraiWindow>) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).masked(masked))
}

fn prompt_bar_for(prompt: PagePrompt, window: &mut Window, cx: &mut Context<MiraiWindow>) -> PromptBar {
    let site = short_host(&prompt.origin).to_string();
    let (title, detail, accept_label, deny_label) = match &prompt.kind {
        PromptKind::Alert => (format!("{site} says"), prompt.message.clone(), "OK", ""),
        PromptKind::Confirm | PromptKind::Prompt { .. } => (format!("{site} asks"), prompt.message.clone(), "OK", "Cancel"),
        PromptKind::BeforeUnload => (format!("{site} asks"), "Leave this page? Changes you made may not be saved.".to_string(), "Leave", "Stay"),
        PromptKind::Permission => (site.clone(), prompt.message.clone(), "Allow", "Block"),
        PromptKind::Login => (format!("{site} needs a sign-in"), prompt.message.clone(), "Sign in", "Cancel"),
    };
    let (text_input, password_input) = match &prompt.kind {
        PromptKind::Prompt { default_text } => {
            let input = new_input("Your answer", false, window, cx);
            input.update(cx, |input, cx| input.set_value(default_text.clone(), window, cx));
            (Some(input), None)
        }
        PromptKind::Login => (Some(new_input("Username", false, window, cx)), Some(new_input("Password", true, window, cx))),
        _ => (None, None),
    };
    PromptBar { source: PromptSource::Page(prompt), title, detail, accept_label, deny_label, text_input, password_input }
}

impl MiraiWindow {
    pub(super) fn on_page_prompt(&mut self, id: u32, prompt: PagePrompt, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if browser.agent_active > 0 {
            let answer = agent_answer(&prompt.kind);
            if let Ok(mut dialogs) = browser.agent_dialogs.lock() {
                dialogs.push(dialog_note(&prompt, &answer));
            }
            prompt.answer(answer);
            return;
        }
        browser.prompts.push_back(prompt_bar_for(prompt, window, cx));
    }

    /// The person pressed a button of the first bar.
    pub(crate) fn answer_page_prompt(&mut self, id: u32, accepted: bool, cx: &mut Context<Self>) {
        let Some(bar) = self.browsers.get_mut(&id).and_then(|browser| browser.prompts.pop_front()) else { return };
        let read = |input: &Option<Entity<InputState>>| input.as_ref().map(|input| input.read(cx).value().to_string()).unwrap_or_default();
        let (text, password) = (read(&bar.text_input), read(&bar.password_input));
        match bar.source {
            PromptSource::Page(prompt) => prompt.answer(PromptAnswer { accepted, text, password, remember: true }),
            PromptSource::ClearBrowsingData => {
                let engine = self.browsers.get(&id).and_then(|browser| browser.engine.clone());
                if let Some(engine) = engine.filter(|_| accepted) {
                    engine.clear_browsing_data();
                }
            }
        }
        cx.notify();
    }

    /// Asks before deleting cookies, cache and site data (the whole browser profile).
    pub(crate) fn ask_clear_browsing_data(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.prompts.push_back(PromptBar {
            source: PromptSource::ClearBrowsingData,
            title: "Clear browsing data?".to_string(),
            detail: "Deletes cookies, cache and site data in every tab. You will be signed out of sites.".to_string(),
            accept_label: "Clear",
            deny_label: "Cancel",
            text_input: None,
            password_input: None,
        });
        cx.notify();
    }

    pub(super) fn on_http_status(&mut self, id: u32, status: u16) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.http_status = Some(status);
        }
    }

    pub(crate) fn dismiss_http_status(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            browser.http_status = None;
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn agents_accept_alerts_and_refuse_questions() {
        assert!(agent_answer(&PromptKind::Alert).accepted);
        assert!(agent_answer(&PromptKind::BeforeUnload).accepted);
        assert!(!agent_answer(&PromptKind::Confirm).accepted);
        assert!(!agent_answer(&PromptKind::Permission).accepted);
        assert!(!agent_answer(&PromptKind::Login).accepted);
        assert!(!agent_answer(&PromptKind::Prompt { default_text: String::new() }).accepted);
    }

    #[::core::prelude::v1::test]
    fn http_errors_have_words() {
        assert_eq!(http_status_text(404), "not found");
        assert_eq!(http_status_text(418), "request refused");
        assert_eq!(http_status_text(599), "server error");
    }
}
