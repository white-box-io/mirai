//! Quick picks and input boxes from extensions (`window.showQuickPick`, `showInputBox`, `createQuickPick`,
//! `createInputBox`), as VS Code's MainThreadQuickOpen answers them. One shows at a time, drawn by
//! `quick_input_view.rs` over the window; a new one closes the old as if it were dismissed.

use std::collections::BTreeSet;

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;

use crate::status_bar::strip_icons;
use crate::{ExtHost, ExtHostEvent};

/// Who waits for the answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Owner {
    /// `$show`: replies with the picked handle(s), or null.
    Pick { instance: i64, req: Option<u32> },
    /// `$input`: replies with the accepted text, or null.
    Input { req: Option<u32> },
    /// `$createOrUpdate`: events go back to the host's session.
    Session(i64),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct QuickItem {
    pub handle: i64,
    pub label: String,
    pub description: String,
    pub detail: String,
    pub separator: bool,
    pub picked: bool,
}

pub(crate) struct QuickInput {
    pub owner: Owner,
    pub is_pick: bool,
    pub visible: bool,
    pub title: String,
    pub placeholder: String,
    pub prompt: String,
    pub value: String,
    pub items: Vec<QuickItem>,
    /// Index into `filtered()` of the highlighted row.
    pub active: usize,
    pub selected: BTreeSet<i64>,
    pub can_select_many: bool,
    pub password: bool,
    pub busy: bool,
    pub validation: Option<String>,
    pub match_on_description: bool,
    pub match_on_detail: bool,
    pub focus: FocusHandle,
    /// Set when it opens, so the window moves keyboard focus to it once.
    pub wants_focus: bool,
}

fn item_from_transfer(item: &Value) -> QuickItem {
    QuickItem {
        handle: item["handle"].as_i64().unwrap_or_default(),
        label: strip_icons(item["label"].as_str().unwrap_or_default()),
        description: strip_icons(item["description"].as_str().unwrap_or_default()),
        detail: strip_icons(item["detail"].as_str().unwrap_or_default()),
        separator: item["type"] == "separator" || item["kind"] == -1,
        picked: item["picked"] == true,
    }
}

impl QuickInput {
    fn new(owner: Owner, is_pick: bool, focus: FocusHandle) -> Self {
        QuickInput {
            owner,
            is_pick,
            visible: true,
            title: String::new(),
            placeholder: String::new(),
            prompt: String::new(),
            value: String::new(),
            items: Vec::new(),
            active: 0,
            selected: BTreeSet::new(),
            can_select_many: false,
            password: false,
            busy: false,
            validation: None,
            match_on_description: false,
            match_on_detail: false,
            focus,
            wants_focus: true,
        }
    }

    fn set_items(&mut self, items: Vec<QuickItem>) {
        self.selected = items.iter().filter(|item| item.picked).map(|item| item.handle).collect();
        self.items = items;
        self.active = 0;
    }

    /// The rows that match what is typed (separators kept when something under them matches).
    pub fn filtered(&self) -> Vec<&QuickItem> {
        if !self.is_pick {
            return Vec::new();
        }
        let needle = self.value.to_lowercase();
        let matches = |item: &QuickItem| {
            needle.is_empty()
                || item.label.to_lowercase().contains(&needle)
                || (self.match_on_description && item.description.to_lowercase().contains(&needle))
                || (self.match_on_detail && item.detail.to_lowercase().contains(&needle))
        };
        let mut rows: Vec<&QuickItem> = Vec::new();
        let mut pending_separator: Option<&QuickItem> = None;
        for item in &self.items {
            if item.separator {
                pending_separator = Some(item);
            } else if matches(item) {
                rows.extend(pending_separator.take());
                rows.push(item);
            }
        }
        rows
    }

    /// The highlighted item's handle, skipping separators.
    pub fn active_handle(&self) -> Option<i64> {
        self.filtered().into_iter().filter(|item| !item.separator).nth(self.active).map(|item| item.handle)
    }

    pub fn item_count(&self) -> usize {
        self.filtered().into_iter().filter(|item| !item.separator).count()
    }
}

impl ExtHost {
    pub(crate) fn handle_quick_open_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let options = request.json(0);
        match request.method.as_str() {
            "$show" => {
                let options = request.json(1);
                let mut input = QuickInput::new(Owner::Pick { instance: options_instance(&request), req: request.req }, true, cx.focus_handle());
                read_common(&mut input, &options);
                input.placeholder = options["placeHolder"].as_str().unwrap_or_default().to_owned();
                input.can_select_many = options["canPickMany"] == true;
                input.busy = true;
                self.open_quick_input(input, cx);
                return;
            }
            "$setItems" => {
                let instance = request.json(0).as_i64().unwrap_or_default();
                if let Some(input) = self.quick.as_mut().filter(|input| matches!(input.owner, Owner::Pick { instance: pick, .. } if pick == instance)) {
                    input.busy = false;
                    input.set_items(request.json(1).as_array().into_iter().flatten().map(item_from_transfer).collect());
                }
            }
            "$setError" => {
                let instance = request.json(0).as_i64().unwrap_or_default();
                if let Some(Owner::Pick { req, .. }) = self.quick.as_ref().map(|input| input.owner.clone()).filter(|owner| matches!(owner, Owner::Pick { instance: pick, .. } if *pick == instance)) {
                    self.quick = None;
                    self.reply_error(req, request.json(1)["message"].as_str().unwrap_or("The quick pick failed"));
                }
            }
            "$input" => {
                let mut input = QuickInput::new(Owner::Input { req: request.req }, false, cx.focus_handle());
                read_common(&mut input, &options);
                input.placeholder = options["placeHolder"].as_str().unwrap_or_default().to_owned();
                input.value = options["value"].as_str().unwrap_or_default().to_owned();
                input.password = options["password"] == true;
                self.open_quick_input(input, cx);
                return;
            }
            "$createOrUpdate" => self.create_or_update(&options, cx),
            "$dispose" => {
                let session = options.as_i64().unwrap_or_default();
                if self.quick.as_ref().is_some_and(|input| input.owner == Owner::Session(session)) {
                    self.quick = None;
                }
            }
            _ => {}
        }
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
        self.reply(request.req, Value::Null);
    }

    fn open_quick_input(&mut self, input: QuickInput, cx: &mut Context<Self>) {
        self.hide_quick_input(cx);
        self.quick = Some(input);
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    fn create_or_update(&mut self, params: &Value, cx: &mut Context<Self>) {
        let session = params["id"].as_i64().unwrap_or_default();
        if !self.quick.as_ref().is_some_and(|input| input.owner == Owner::Session(session)) {
            if params["visible"] != true {
                return;
            }
            let input = QuickInput::new(Owner::Session(session), params["type"] == "quickPick", cx.focus_handle());
            self.open_quick_input(input, cx);
        }
        let Some(input) = self.quick.as_mut() else { return };
        let Value::Object(params) = params else { return };
        let text = |value: &Value| strip_icons(value.as_str().unwrap_or_default());
        for (key, value) in params {
            match key.as_str() {
                "visible" => input.visible = value == true,
                "items" => input.set_items(value.as_array().into_iter().flatten().map(item_from_transfer).collect()),
                "selectedItems" => input.selected = value.as_array().into_iter().flatten().filter_map(Value::as_i64).collect(),
                "title" => input.title = text(value),
                "placeholder" => input.placeholder = text(value),
                "prompt" => input.prompt = text(value),
                "value" => input.value = value.as_str().unwrap_or_default().to_owned(),
                "password" => input.password = value == true,
                "busy" => input.busy = value == true,
                "validationMessage" => input.validation = value.as_str().filter(|message| !message.is_empty()).map(str::to_owned),
                "canSelectMany" => input.can_select_many = value == true,
                "matchOnDescription" => input.match_on_description = value == true,
                "matchOnDetail" => input.match_on_detail = value == true,
                _ => {}
            }
        }
        if !input.visible {
            self.quick = None;
        }
    }

    /// Typing changed the value.
    pub(crate) fn quick_value_changed(&mut self, value: String, cx: &mut Context<Self>) {
        let Some(input) = self.quick.as_mut() else { return };
        input.value = value.clone();
        input.active = 0;
        input.validation = None;
        if let Owner::Session(session) = input.owner {
            self.send("ExtHostQuickOpen", "$onDidChangeValue", vec![json!(session), json!(value)]);
            if let Some(handle) = self.quick.as_ref().and_then(QuickInput::active_handle) {
                self.send("ExtHostQuickOpen", "$onDidChangeActive", vec![json!(session), json!([handle])]);
            }
        }
        cx.notify();
    }

    pub(crate) fn quick_move(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(input) = self.quick.as_mut() else { return };
        let count = input.item_count();
        if count == 0 {
            return;
        }
        input.active = (input.active as isize + delta).rem_euclid(count as isize) as usize;
        if let (Owner::Session(session), Some(handle)) = (input.owner.clone(), input.active_handle()) {
            self.send("ExtHostQuickOpen", "$onDidChangeActive", vec![json!(session), json!([handle])]);
        }
        cx.notify();
    }

    /// Ticks or unticks a row of a many-select pick.
    pub(crate) fn quick_toggle(&mut self, handle: i64, cx: &mut Context<Self>) {
        let Some(input) = self.quick.as_mut() else { return };
        if !input.selected.remove(&handle) {
            input.selected.insert(handle);
        }
        if let Owner::Session(session) = input.owner {
            let handles: Vec<i64> = input.selected.iter().copied().collect();
            self.send("ExtHostQuickOpen", "$onDidChangeSelection", vec![json!(session), json!(handles)]);
        }
        cx.notify();
    }

    /// Enter, or a click on row `handle`.
    pub(crate) fn quick_accept(&mut self, clicked: Option<i64>, cx: &mut Context<Self>) {
        let Some(input) = self.quick.as_ref() else { return };
        let handle = clicked.or_else(|| input.active_handle());
        if input.can_select_many
            && let Some(handle) = clicked
        {
            return self.quick_toggle(handle, cx);
        }
        match input.owner.clone() {
            Owner::Pick { req, .. } => {
                let answer = if input.can_select_many { json!(input.selected.iter().collect::<Vec<_>>()) } else { handle.map(|handle| json!(handle)).unwrap_or(Value::Null) };
                if !input.can_select_many && handle.is_none() {
                    return;
                }
                self.quick = None;
                self.reply(req, answer);
            }
            Owner::Input { req } => {
                let value = input.value.clone();
                self.quick = None;
                self.reply(req, json!(value));
            }
            Owner::Session(session) => {
                if input.is_pick && !input.can_select_many {
                    let Some(handle) = handle else { return };
                    self.send("ExtHostQuickOpen", "$onDidChangeSelection", vec![json!(session), json!([handle])]);
                }
                self.send("ExtHostQuickOpen", "$onDidAccept", vec![json!(session)]);
            }
        }
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    /// Escape or a click outside: the asker hears "dismissed".
    pub(crate) fn hide_quick_input(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.quick.take() else { return };
        match input.owner {
            Owner::Pick { req, .. } | Owner::Input { req } => self.reply(req, Value::Null),
            Owner::Session(session) => self.send("ExtHostQuickOpen", "$onDidHide", vec![json!(session)]),
        }
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    /// Whether a quick pick or input box is open (native webviews hide while it shows).
    pub fn quick_input_open(&self) -> bool {
        self.quick.is_some()
    }
}

fn options_instance(request: &UiRequest) -> i64 {
    request.json(0).as_i64().unwrap_or_default()
}

fn read_common(input: &mut QuickInput, options: &Value) {
    input.title = strip_icons(options["title"].as_str().unwrap_or_default());
    input.prompt = strip_icons(options["prompt"].as_str().unwrap_or_default());
    input.match_on_description = options["matchOnDescription"] == true;
    input.match_on_detail = options["matchOnDetail"] == true;
}
