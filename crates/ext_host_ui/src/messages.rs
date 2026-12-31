//! Messages, progress, dialogs, clipboard and output channels from extensions. `showInformationMessage` and its
//! kin show as notices in the window's corner, with the extension's buttons; the button pressed is the answer.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;

use crate::notice_card::NoticeSource;
use crate::{ExtHost, ExtHostEvent};

#[derive(Debug, Clone)]
pub struct Notice {
    pub id: u64,
    /// 1 info, 2 warning, 3 error.
    pub severity: u8,
    pub text: String,
    pub detail: String,
    /// Title and handle of each button.
    pub buttons: Vec<(String, Value)>,
    pub req: Option<u32>,
    /// The progress handle of a cancellable `withProgress` notification: its button cancels that progress.
    pub progress: Option<u64>,
    /// The extension it is from (name and icon), when known.
    pub source: Option<NoticeSource>,
    /// When it appeared, for its age label.
    pub shown: Instant,
}

/// progress.ts `ProgressLocation.Notification`.
const NOTIFICATION_LOCATION: u64 = 15;

/// Notice ids are unique across hosts: the notices of all of them show in one stack.
static NEXT_NOTICE: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(crate) struct Notices {
    pub list: Vec<Notice>,
    /// Progress shown in the status bar: title and message by handle.
    pub progress: BTreeMap<u64, String>,
    next_output: u64,
}

impl ExtHost {
    pub(crate) fn handle_message_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        match (request.proxy, request.method.as_str()) {
            ("MainThreadMessageService", "$showMessage") => return self.show_message(request, cx),
            ("MainThreadClipboard", "$readText") => {
                let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
                return self.reply(request.req, json!(text));
            }
            ("MainThreadClipboard", "$writeText") => cx.write_to_clipboard(ClipboardItem::new_string(request.str(0))),
            ("MainThreadDialogs", "$showOpenDialog") => return self.open_dialog(request, cx),
            ("MainThreadProgress", "$startProgress") => {
                let handle = request.json(0).as_u64().unwrap_or_default();
                let options = request.json(1);
                let title = options["title"].as_str().unwrap_or_default().to_owned();
                self.notices.progress.insert(handle, title.clone());
                // A cancellable notification (a sign-in waiting for the browser) needs its Cancel button: the
                // extension may offer another way when it is pressed (Windsurf then asks for a token).
                if options["location"].as_u64() == Some(NOTIFICATION_LOCATION) && options["cancellable"] == true {
                    let source = self.notice_source(&request.str(2), None);
                    self.notices.list.push(Notice {
                        id: NEXT_NOTICE.fetch_add(1, Ordering::Relaxed),
                        severity: 1,
                        text: if title.is_empty() { "Working…".to_owned() } else { title },
                        detail: String::new(),
                        buttons: vec![("Cancel".to_owned(), json!(0))],
                        req: None,
                        progress: Some(handle),
                        source,
                        shown: Instant::now(),
                    });
                    cx.notify();
                }
                cx.emit(ExtHostEvent::Changed);
            }
            ("MainThreadProgress", "$progressReport") => {
                let handle = request.json(0).as_u64().unwrap_or_default();
                if let Some(message) = request.json(1)["message"].as_str() {
                    if let Some(entry) = self.notices.progress.get_mut(&handle) {
                        *entry = message.to_owned();
                    }
                    if let Some(notice) = self.notices.list.iter_mut().find(|notice| notice.progress == Some(handle)) {
                        notice.detail = message.to_owned();
                    }
                }
                cx.emit(ExtHostEvent::Changed);
            }
            ("MainThreadProgress", "$progressEnd") => {
                let handle = request.json(0).as_u64().unwrap_or_default();
                self.notices.progress.remove(&handle);
                self.notices.list.retain(|notice| notice.progress != Some(handle));
                cx.emit(ExtHostEvent::Changed);
                cx.notify();
            }
            ("MainThreadOutputService", "$register") => {
                self.notices.next_output += 1;
                let id = format!("extension-output-{}", self.notices.next_output);
                self.outputs.insert(id.clone(), (request.str(0), String::new()));
                return self.reply(request.req, json!(id));
            }
            ("MainThreadOutputService", "$dispose") => {
                self.outputs.remove(&request.str(0));
            }
            _ => {}
        }
        self.reply(request.req, Value::Null);
    }

    fn show_message(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let options = request.json(2);
        let buttons = request
            .json(3)
            .as_array()
            .into_iter()
            .flatten()
            .map(|command| (command["title"].as_str().unwrap_or_default().to_owned(), command["handle"].clone()))
            .collect::<Vec<_>>();
        // `source` is `{ identifier, label }`: the extension that showed it (ExtHostMessageService).
        let source = &options["source"];
        let source_id = source["identifier"]["value"].as_str().or(source["identifier"].as_str()).unwrap_or_default().to_owned();
        let source = self.notice_source(&source_id, source["label"].as_str());
        let notice = Notice {
            id: NEXT_NOTICE.fetch_add(1, Ordering::Relaxed),
            severity: request.json(0).as_u64().unwrap_or(1) as u8,
            text: request.str(1),
            detail: options["detail"].as_str().unwrap_or_default().to_owned(),
            buttons,
            req: request.req,
            progress: None,
            source,
            shown: Instant::now(),
        };
        // A notice without buttons answers at once; it stays until it is closed or 10 s pass.
        if notice.buttons.is_empty() {
            self.reply(notice.req, Value::Null);
            let id = notice.id;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(10)).await;
                this.update(cx, |this, cx| this.dismiss_notice(id, None, cx)).ok();
            })
            .detach();
        }
        self.notices.list.push(Notice { req: if notice.buttons.is_empty() { None } else { notice.req }, ..notice });
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    /// Closes notice `id`; `answer` is the pressed button's handle (none when it was just closed).
    pub fn dismiss_notice(&mut self, id: u64, answer: Option<Value>, cx: &mut Context<Self>) {
        let Some(index) = self.notices.list.iter().position(|notice| notice.id == id) else { return };
        let notice = self.notices.list.remove(index);
        // Cancel on a progress notification: the extension's cancellation token fires (closing only hides it).
        if let (Some(handle), Some(_)) = (notice.progress, &answer) {
            self.send("ExtHostProgress", "$acceptProgressCanceled", vec![json!(handle)]);
        }
        self.reply(notice.req, answer.unwrap_or(Value::Null));
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    fn open_dialog(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let options = request.json(0);
        let folders = options["canSelectFolders"] == true;
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: options["canSelectFiles"].as_bool().unwrap_or(!folders),
            directories: folders,
            multiple: options["canSelectMany"] == true,
            prompt: options["openLabel"].as_str().map(|label| SharedString::from(label.to_owned())),
        });
        let req = request.req;
        cx.spawn(async move |this, cx| {
            let answer = match picked.await {
                Ok(Ok(Some(paths))) => json!(paths.iter().map(|path| file_uri_json(path)).collect::<Vec<_>>()),
                _ => Value::Null,
            };
            this.update(cx, |this, _| this.reply(req, answer)).ok();
        })
        .detach();
    }

    /// Progress titles for the status bar.
    pub fn progress_texts(&self) -> Vec<String> {
        self.notices.progress.values().filter(|text| !text.is_empty()).cloned().collect()
    }

}

/// The notices of every host, drawn in the window's bottom right corner.
pub fn notice_stack(cards: Vec<AnyElement>) -> Option<AnyElement> {
    if cards.is_empty() {
        return None;
    }
    // The probe records the stack, so extension webviews under it step aside.
    Some(div().absolute().bottom(px(36.)).right(px(12.)).flex().flex_col().gap_2().children(cards).child(gpui_kit::base::overlay::probe()).into_any_element())
}

/// A path as `UriComponents` JSON.
pub(crate) fn file_uri_json(path: &std::path::Path) -> Value {
    let resource = ext_webview::Resource::file(path);
    json!({ "$mid": 1, "scheme": "file", "authority": "", "path": resource.path, "query": "", "fragment": "" })
}
