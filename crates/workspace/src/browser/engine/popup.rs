//! A popup the page asked for. The page waits (deferral) until the new tab's WebView is handed over.
//! A request dropped before that (closed tab, failed start) refuses the popup, so the page never hangs.

use std::cell::Cell;

use webview2_com::Microsoft::Web::WebView2::Win32::*;

pub(crate) struct PopupRequest {
    pub(super) environment: ICoreWebView2Environment,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    completed: Cell<bool>,
}

// The channel needs Send + Sync, but a popup is only made and used on the UI thread.
unsafe impl Send for PopupRequest {}
unsafe impl Sync for PopupRequest {}

impl PopupRequest {
    pub(super) fn new(args: ICoreWebView2NewWindowRequestedEventArgs, deferral: ICoreWebView2Deferral, environment: ICoreWebView2Environment) -> Self {
        Self { environment, args, deferral, completed: Cell::new(false) }
    }

    /// Makes `webview` the page's popup window and lets the page go on.
    pub(super) fn attach(&self, webview: &ICoreWebView2) -> windows::core::Result<()> {
        unsafe { self.args.SetNewWindow(webview)? };
        self.completed.set(true);
        unsafe { self.deferral.Complete() }
    }
}

impl Drop for PopupRequest {
    fn drop(&mut self) {
        if self.completed.get() {
            return;
        }
        unsafe {
            let _ = self.args.SetHandled(true);
            let _ = self.deferral.Complete();
        }
    }
}
