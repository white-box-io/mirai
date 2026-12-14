//! Which browser tab an agent command acts on. Tabs have stable ids ("tab-3", the dock tab id).
//! A command names its tab; else the thread's last tab; else the active one. It never makes a tab.

use std::sync::Mutex;

use browser_bridge::AgentTag;
use gpui_kit::*;
use serde_json::{Value, json};

use super::agent_requests::Reply;
use crate::MiraiWindow;
use crate::dock_tabs::DockPane;

const LABEL_PREFIX: &str = "tab-";

pub(crate) fn tab_label(id: u32) -> String {
    format!("{LABEL_PREFIX}{id}")
}

pub(crate) fn parse_tab_label(label: &str) -> Option<u32> {
    label.trim().strip_prefix(LABEL_PREFIX)?.parse().ok()
}

/// The tab to act on: the named one (an error when it is gone), else the thread's last, else `active`.
pub(crate) fn pick_tab(named: Option<&str>, thread_last: Option<u32>, active: Option<u32>, exists: impl Fn(u32) -> bool) -> Result<Option<u32>, String> {
    if let Some(label) = named {
        let id = parse_tab_label(label).filter(|id| exists(*id));
        return id.map(Some).ok_or_else(|| format!("no tab {label}: call browser_tabs to see the open tabs"));
    }
    Ok(thread_last.filter(|id| exists(*id)).or(active))
}

/// Adds `"tab": "tab-N"` to an object answer.
fn with_tab_label(answer: Result<Value, String>, id: u32) -> Result<Value, String> {
    answer.map(|mut value| {
        if let Some(object) = value.as_object_mut() {
            object.insert("tab".to_string(), json!(tab_label(id)));
        }
        value
    })
}

fn take_dialogs(dialogs: &Mutex<Vec<Value>>) -> Vec<Value> {
    dialogs.lock().map(|mut seen| std::mem::take(&mut *seen)).unwrap_or_default()
}

/// Adds `"dialogs": [...]` to an object answer; an error answer gets the dialog text appended.
fn with_dialogs(answer: Result<Value, String>, dialogs: Vec<Value>) -> Result<Value, String> {
    if dialogs.is_empty() {
        return answer;
    }
    match answer {
        Ok(mut value) => {
            if let Some(object) = value.as_object_mut() {
                object.insert("dialogs".to_string(), json!(dialogs));
            }
            Ok(value)
        }
        Err(message) => Err(format!("{message} (page dialogs while it ran: {})", Value::Array(dialogs))),
    }
}

impl MiraiWindow {
    pub(crate) fn resolve_agent_tab(&self, named: Option<&str>, agent: Option<&AgentTag>) -> Result<Option<u32>, String> {
        let thread_last = agent.and_then(|agent| self.browser_shared.agent_tabs.get(&agent.id).copied());
        pick_tab(named, thread_last, self.current_browser_id(), |id| self.browsers.contains_key(&id))
    }

    pub(crate) fn remember_agent_tab(&mut self, agent: Option<&AgentTag>, id: u32) {
        if let Some(agent) = agent {
            self.browser_shared.agent_tabs.insert(agent.id.clone(), id);
        }
    }

    /// A reply that carries the id of the tab the command acted on, and the page dialogs
    /// that were answered for the agent while the command ran.
    pub(crate) fn reply_with_tab(&self, id: u32, reply: Reply, cx: &mut Context<Self>) -> Reply {
        let (tagged, answer) = futures::channel::oneshot::channel();
        let dialogs = self.browsers.get(&id).map(|browser| browser.agent_dialogs.clone());
        cx.background_executor()
            .spawn(async move {
                if let Ok(result) = answer.await {
                    let seen = dialogs.map(|dialogs| take_dialogs(&dialogs)).unwrap_or_default();
                    let _ = reply.send(with_dialogs(with_tab_label(result, id), seen));
                }
            })
            .detach();
        tagged
    }

    pub(crate) fn browser_tab_list(&self) -> Value {
        let in_front = self.dock.active_tab().filter(|tab| tab.pane == DockPane::Browser).map(|tab| tab.id);
        let tabs: Vec<Value> = self
            .dock
            .tabs
            .iter()
            .filter(|tab| tab.pane == DockPane::Browser)
            .filter_map(|tab| self.browsers.get(&tab.id).map(|browser| (tab.id, browser)))
            .map(|(id, browser)| json!({ "id": tab_label(id), "title": browser.title, "url": browser.url, "active": in_front == Some(id) }))
            .collect();
        json!({ "tabs": tabs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn labels_round_trip() {
        assert_eq!(tab_label(3), "tab-3");
        assert_eq!(parse_tab_label("tab-3"), Some(3));
        assert_eq!(parse_tab_label("tab-x"), None);
        assert_eq!(parse_tab_label("3"), None);
    }

    #[::core::prelude::v1::test]
    fn named_tab_wins_even_when_not_active() {
        assert_eq!(pick_tab(Some("tab-7"), Some(2), Some(1), |id| id == 7), Ok(Some(7)));
    }

    #[::core::prelude::v1::test]
    fn named_tab_that_is_gone_is_an_error_not_a_new_tab() {
        assert!(pick_tab(Some("tab-7"), Some(2), Some(1), |id| id == 2).is_err());
        assert!(pick_tab(Some("nonsense"), None, Some(1), |_| true).is_err());
    }

    #[::core::prelude::v1::test]
    fn thread_last_tab_beats_the_active_tab() {
        assert_eq!(pick_tab(None, Some(2), Some(1), |_| true), Ok(Some(2)));
    }

    #[::core::prelude::v1::test]
    fn closed_thread_tab_falls_back_to_active() {
        assert_eq!(pick_tab(None, Some(2), Some(1), |id| id == 1), Ok(Some(1)));
        assert_eq!(pick_tab(None, None, None, |_| true), Ok(None));
    }

    #[::core::prelude::v1::test]
    fn dialogs_are_added_to_the_answer() {
        let dialog = json!({ "kind": "alert", "message": "hi" });
        let answer = with_dialogs(Ok(json!({ "ok": true })), vec![dialog.clone()]).unwrap();
        assert_eq!(answer["dialogs"][0]["message"], "hi");
        assert_eq!(with_dialogs(Ok(json!({ "ok": true })), Vec::new()).unwrap().get("dialogs"), None);
        assert!(with_dialogs(Err("boom".into()), vec![dialog]).unwrap_err().contains("alert"));
    }

    #[::core::prelude::v1::test]
    fn answers_carry_the_tab_id() {
        let answer = with_tab_label(Ok(json!({ "url": "x" })), 4).unwrap();
        assert_eq!(answer["tab"], "tab-4");
        assert!(with_tab_label(Err("boom".into()), 4).is_err());
    }
}
