//! WebView2 calls that can fail: failures are logged, and a failed navigation shows the error page.

use futures::channel::mpsc::UnboundedSender;
use webview2_com::ExecuteScriptCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::HSTRING;

use super::BrowserEvent;

pub(super) fn run_script_logged(webview: &ICoreWebView2, script: &str) {
    let handler = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    if let Err(error) = unsafe { webview.ExecuteScript(&HSTRING::from(script), &handler) } {
        eprintln!("browser: ExecuteScript failed: {error}");
    }
}

pub(super) fn navigate_or_report(webview: &ICoreWebView2, url: &str, events: Option<&UnboundedSender<BrowserEvent>>) {
    let Err(error) = (unsafe { webview.Navigate(&HSTRING::from(url)) }) else { return };
    eprintln!("browser: Navigate to {url} failed: {error}");
    if let Some(events) = events {
        let reason = "The page could not be opened. The address may not be valid.".to_string();
        let _ = events.unbounded_send(BrowserEvent::LoadFailed { url: url.to_string(), reason });
    }
}
