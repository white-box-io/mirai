//! Pages asking something: alert, confirm and prompt boxes, a site login, and camera, microphone, location
//! or notification access. WebView2 waits (deferral) until `PagePrompt::answer` runs. A prompt dropped
//! without an answer is refused, so a page never hangs. A bad certificate is always blocked.

use futures::channel::mpsc::UnboundedSender;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{BasicAuthenticationRequestedEventHandler, PermissionRequestedEventHandler, ScriptDialogOpeningEventHandler, ServerCertificateErrorDetectedEventHandler, take_pwstr};
use windows::core::{HSTRING, Interface as _, PWSTR};

use super::BrowserEvent;
use crate::browser::site_permissions::{self, Decision, SitePermission};

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum PromptKind {
    Alert,
    Confirm,
    Prompt { default_text: String },
    BeforeUnload,
    Permission,
    Login,
}

pub(crate) struct PromptAnswer {
    pub accepted: bool,
    pub text: String,
    pub password: String,
    /// The person chose this answer (not an agent, not a dropped prompt): a permission answer is kept for the site.
    pub remember: bool,
}

impl PromptAnswer {
    pub(crate) fn denied() -> Self {
        Self { accepted: false, text: String::new(), password: String::new(), remember: false }
    }

    pub(crate) fn accepted() -> Self {
        Self { accepted: true, text: String::new(), password: String::new(), remember: false }
    }
}

pub(crate) struct PagePrompt {
    pub kind: PromptKind,
    /// The page address the question comes from.
    pub origin: String,
    pub message: String,
    respond: Option<Box<dyn FnOnce(PromptAnswer)>>,
}

// The channel needs Send + Sync, but a prompt is only made and answered on the UI thread.
unsafe impl Send for PagePrompt {}
unsafe impl Sync for PagePrompt {}

impl PagePrompt {
    fn new(kind: PromptKind, origin: String, message: String, respond: impl FnOnce(PromptAnswer) + 'static) -> Self {
        Self { kind, origin, message, respond: Some(Box::new(respond)) }
    }

    pub(crate) fn answer(mut self, answer: PromptAnswer) {
        if let Some(respond) = self.respond.take() {
            respond(answer);
        }
    }
}

impl Drop for PagePrompt {
    fn drop(&mut self) {
        if let Some(respond) = self.respond.take() {
            respond(PromptAnswer::denied());
        }
    }
}

/// Reads one text value from WebView2; empty when the call fails.
fn read_text(getter: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut value = PWSTR::null();
    match getter(&mut value) {
        Ok(()) if !value.is_null() => take_pwstr(value),
        _ => String::new(),
    }
}

fn prompt_kind_of(kind: COREWEBVIEW2_SCRIPT_DIALOG_KIND, default_text: String) -> PromptKind {
    if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT {
        PromptKind::Alert
    } else if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM {
        PromptKind::Confirm
    } else if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT {
        PromptKind::Prompt { default_text }
    } else {
        PromptKind::BeforeUnload
    }
}

fn add_script_dialog_handler(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>) {
    if let Ok(settings) = unsafe { webview.Settings() } {
        let _ = unsafe { settings.SetAreDefaultScriptDialogsEnabled(false) };
    }
    let events = events.clone();
    let handler = ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let deferral = unsafe { args.GetDeferral()? };
        let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
        let _ = unsafe { args.Kind(&mut kind) };
        let origin = read_text(|value| unsafe { args.Uri(value) });
        let message = read_text(|value| unsafe { args.Message(value) });
        let default_text = read_text(|value| unsafe { args.DefaultText(value) });
        let kind = prompt_kind_of(kind, default_text);
        let is_prompt = matches!(kind, PromptKind::Prompt { .. });
        let respond = move |answer: PromptAnswer| {
            if answer.accepted {
                if is_prompt {
                    let _ = unsafe { args.SetResultText(&HSTRING::from(answer.text.as_str())) };
                }
                let _ = unsafe { args.Accept() };
            }
            let _ = unsafe { deferral.Complete() };
        };
        let _ = events.unbounded_send(BrowserEvent::Prompt(PagePrompt::new(kind, origin, message, respond)));
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview.add_ScriptDialogOpening(&handler, &mut token) };
}

/// The permission a page asks for; None for the kinds WebView2 handles by itself.
fn site_permission_of(kind: COREWEBVIEW2_PERMISSION_KIND) -> Option<SitePermission> {
    if kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
        Some(SitePermission::Camera)
    } else if kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
        Some(SitePermission::Microphone)
    } else if kind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
        Some(SitePermission::Location)
    } else if kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
        Some(SitePermission::Notifications)
    } else if kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
        Some(SitePermission::Clipboard)
    } else {
        None
    }
}

fn permission_state(allowed: bool) -> COREWEBVIEW2_PERMISSION_STATE {
    if allowed { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY }
}

/// With `use_saved` (the person's own profile) answers are applied from, and kept in, the per-site list.
fn add_permission_handler(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>, use_saved: bool) {
    let events = events.clone();
    let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        unsafe { args.PermissionKind(&mut kind)? };
        let Some(permission) = site_permission_of(kind) else { return Ok(()) };
        let origin = read_text(|value| unsafe { args.Uri(value) });
        let host = site_permissions::permission_host(&origin).filter(|_| use_saved);
        if let Some(decision) = host.as_deref().and_then(|host| site_permissions::saved_decision(host, permission)) {
            let _ = unsafe { args.SetState(permission_state(decision == Decision::Allow)) };
            return Ok(());
        }
        let deferral = unsafe { args.GetDeferral()? };
        let respond = move |answer: PromptAnswer| {
            if let Some(host) = host.as_deref().filter(|_| answer.remember) {
                site_permissions::remember(host, permission, if answer.accepted { Decision::Allow } else { Decision::Block });
            }
            let _ = unsafe { args.SetState(permission_state(answer.accepted)) };
            let _ = unsafe { deferral.Complete() };
        };
        let _ = events.unbounded_send(BrowserEvent::Prompt(PagePrompt::new(PromptKind::Permission, origin, format!("wants to {}", permission.wish()), respond)));
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview.add_PermissionRequested(&handler, &mut token) };
}

fn add_login_handler(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>) {
    let Ok(webview10) = webview.cast::<ICoreWebView2_10>() else { return };
    let events = events.clone();
    let handler = BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let deferral = unsafe { args.GetDeferral()? };
        let origin = read_text(|value| unsafe { args.Uri(value) });
        let challenge = read_text(|value| unsafe { args.Challenge(value) });
        let respond = move |answer: PromptAnswer| {
            match (answer.accepted, unsafe { args.Response() }) {
                (true, Ok(response)) => unsafe {
                    let _ = response.SetUserName(&HSTRING::from(answer.text.as_str()));
                    let _ = response.SetPassword(&HSTRING::from(answer.password.as_str()));
                },
                _ => {
                    let _ = unsafe { args.SetCancel(true) };
                }
            }
            let _ = unsafe { deferral.Complete() };
        };
        let _ = events.unbounded_send(BrowserEvent::Prompt(PagePrompt::new(PromptKind::Login, origin, challenge, respond)));
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview10.add_BasicAuthenticationRequested(&handler, &mut token) };
}

/// A site with a bad certificate never loads, for people and agents alike. The load fails with
/// a certificate error, and the pane shows it with a "Go back" button.
fn add_certificate_handler(webview: &ICoreWebView2) {
    let Ok(webview14) = webview.cast::<ICoreWebView2_14>() else { return };
    let handler = ServerCertificateErrorDetectedEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args {
            unsafe { args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)? };
        }
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { webview14.add_ServerCertificateErrorDetected(&handler, &mut token) };
}

pub(super) fn add_page_dialog_handlers(webview: &ICoreWebView2, events: &UnboundedSender<BrowserEvent>, user_profile: bool) {
    add_script_dialog_handler(webview, events);
    add_permission_handler(webview, events, user_profile);
    add_login_handler(webview, events);
    add_certificate_handler(webview);
}
