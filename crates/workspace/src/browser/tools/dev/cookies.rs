//! Cookies and storage: the cookies, localStorage and sessionStorage of the current site.
//! Edit a value and Save, Delete one, or Clear site data (with a question first).

use std::rc::Rc;

use futures::channel::oneshot;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Value, json};

use super::cookie_parts::*;
use crate::MiraiWindow;
use crate::browser_engine::BrowserEngine;
use crate::window_notices::NoticeExt as _;

const MAX_ROWS_PER_KIND: usize = 150;

enum Source {
    Cookie(CookieRow),
    Storage(StorageArea),
}

struct Entry {
    source: Source,
    name: String,
    detail: String,
    input: Entity<InputState>,
}

struct CookiesView {
    engine: Rc<BrowserEngine>,
    url: String,
    entries: Vec<Entry>,
}

fn heading_of(source: &Source) -> &'static str {
    match source {
        Source::Cookie(_) => "Cookies",
        Source::Storage(StorageArea::Local) => "Local storage",
        Source::Storage(StorageArea::Session) => "Session storage",
    }
}

impl CookiesView {
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (cookie_sender, cookie_receiver) = oneshot::channel();
        let (storage_sender, storage_receiver) = oneshot::channel();
        self.engine.devtools_call("Network.getCookies", json!({ "urls": [self.url] }), move |reply| {
            let _ = cookie_sender.send(reply);
        });
        self.engine.evaluate(READ_STORAGE_SCRIPT, move |reply| {
            let _ = storage_sender.send(reply);
        });
        cx.spawn_in(window, async move |this, cx| {
            let cookies = cookie_receiver.await.ok().and_then(Result::ok).unwrap_or(Value::Null);
            let storage = storage_receiver.await.ok().and_then(Result::ok).unwrap_or(Value::Null);
            let _ = this.update_in(cx, |this, window, cx| this.show_entries(&cookies, &storage, window, cx));
        })
        .detach();
    }

    fn make_input(value: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()))
    }

    fn show_entries(&mut self, cookies: &Value, storage: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries = Vec::new();
        for row in parse_cookies(cookies).into_iter().take(MAX_ROWS_PER_KIND) {
            let input = Self::make_input(&row.value, window, cx);
            entries.push(Entry { name: row.name.clone(), detail: format!("{}{}", row.domain, row.path), input, source: Source::Cookie(row) });
        }
        for area in [StorageArea::Local, StorageArea::Session] {
            for (key, value) in parse_storage(storage, area).into_iter().take(MAX_ROWS_PER_KIND) {
                let input = Self::make_input(&value, window, cx);
                entries.push(Entry { name: key, detail: String::new(), input, source: Source::Storage(area) });
            }
        }
        self.entries = entries;
        cx.notify();
    }

    fn call_done(&self, method: &str, params: Value) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.engine.devtools_call(method, params, move |_| {
            let _ = sender.send(());
        });
        receiver
    }

    fn evaluate_done(&self, script: &str) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.engine.evaluate(script, move |_| {
            let _ = sender.send(());
        });
        receiver
    }

    fn refresh_after(&mut self, finished: oneshot::Receiver<()>, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let _ = finished.await;
            let _ = this.update_in(cx, |this, window, cx| this.refresh(window, cx));
        })
        .detach();
    }

    fn save_entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(index) else { return };
        let value = entry.input.read(cx).value().to_string();
        let finished = match &entry.source {
            Source::Cookie(row) => self.call_done("Network.setCookie", cookie_update_params(row, &value)),
            Source::Storage(area) => self.evaluate_done(&set_storage_script(*area, &entry.name, &value)),
        };
        self.refresh_after(finished, window, cx);
    }

    fn delete_entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(index) else { return };
        let finished = match &entry.source {
            Source::Cookie(row) => self.call_done("Network.deleteCookies", cookie_delete_params(row)),
            Source::Storage(area) => self.evaluate_done(&remove_storage_script(*area, &entry.name)),
        };
        self.refresh_after(finished, window, cx);
    }

    fn clear_site_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for entry in &self.entries {
            if let Source::Cookie(row) = &entry.source {
                self.engine.devtools_call("Network.deleteCookies", cookie_delete_params(row), |_| {});
            }
        }
        let finished = self.evaluate_done(CLEAR_STORAGE_SCRIPT);
        self.refresh_after(finished, window, cx);
    }

    fn entry_row(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let label = v_flex().w(px(170.)).flex_none().min_w_0().child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(entry.name.clone())).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).truncate().child(entry.detail.clone()));
        h_flex()
            .gap_2()
            .items_center()
            .py_1()
            .child(label)
            .child(div().flex_1().min_w_0().child(Input::new(&entry.input).h(px(28.))))
            .child(Button::new(("cookie-save", index)).label("Save").outline().h(px(28.)).on_click(cx.listener(move |this, _, window, cx| this.save_entry(index, window, cx))))
            .child(Button::new(("cookie-delete", index)).label("Delete").ghost().text_color(cx.theme().danger).h(px(28.)).on_click(cx.listener(move |this, _, window, cx| this.delete_entry(index, window, cx))))
    }
}

impl Render for CookiesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut list = v_flex().gap_0();
        let mut last_heading = "";
        for (index, entry) in self.entries.iter().enumerate() {
            let heading = heading_of(&entry.source);
            if heading != last_heading {
                list = list.child(div().mt_2().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(heading));
                last_heading = heading;
            }
            list = list.child(self.entry_row(index, entry, cx));
        }
        if self.entries.is_empty() {
            list = list.child(div().py_4().text_size(ui::kit::tokens::text_ui(cx)).text_color(muted).child("No cookies or storage for this site"));
        }
        div().id("cookies-list").max_h(px(420.)).overflow_y_scroll().child(list)
    }
}

impl MiraiWindow {
    pub(crate) fn browser_tool_cookies(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let Some(url) = self.browsers.get(&id).map(|browser| browser.url.clone()).filter(|url| url.starts_with("http")) else {
            self.hub.read_notice("Open a web page first".to_string());
            return;
        };
        let view = cx.new(|_| CookiesView { engine, url, entries: Vec::new() });
        view.update(cx, |this, cx| this.refresh(window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let clear_view = view.clone();
            let clear = Button::new("cookies-clear").label("Clear site data").outline().h(px(28.)).on_click(move |_, window, cx| {
                let confirmed = clear_view.clone();
                window.open_dialog(cx, move |dialog, _, cx| {
                    let confirmed = confirmed.clone();
                    let footer = DialogFooter::new()
                        .child(DialogClose::new().child(crate::dialogs::quiet_button("dialog-cancel", "Cancel")))
                        .child(DialogAction::new().child(crate::dialogs::dialog_button("dialog-ok", "Clear site data").danger()));
                    dialog.title("Clear site data?").child(crate::dialogs::body_text("Deletes all cookies, local storage and session storage of this site. You will be signed out.", cx)).footer(footer).on_ok(move |_, window, cx| {
                        confirmed.update(cx, |this, cx| this.clear_site_data(window, cx));
                        true
                    })
                });
            });
            let footer = DialogFooter::new().child(clear).child(DialogClose::new().child(crate::dialogs::quiet_button("cookies-close", "Close")));
            dialog.title("Cookies and storage").w(px(760.)).child(view.clone()).footer(footer)
        });
    }
}
