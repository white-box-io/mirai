//! Per-tab page settings of the engine: the user agent and the JavaScript switch.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{HSTRING, Interface as _};

use super::BrowserEngine;
use webview2_com::take_pwstr;

impl BrowserEngine {
    /// The user agent this tab sends right now.
    pub(crate) fn user_agent(&self) -> Option<String> {
        let state = self.state.borrow();
        let settings = unsafe { state.webview.as_ref()?.Settings() }.ok()?.cast::<ICoreWebView2Settings2>().ok()?;
        let mut agent = windows::core::PWSTR::null();
        unsafe { settings.UserAgent(&mut agent) }.ok()?;
        Some(take_pwstr(agent))
    }

    pub(crate) fn set_user_agent(&self, user_agent: &str) -> bool {
        let state = self.state.borrow();
        let Some(settings) = state.webview.as_ref().and_then(|webview| unsafe { webview.Settings() }.ok()).and_then(|settings| settings.cast::<ICoreWebView2Settings2>().ok()) else { return false };
        unsafe { settings.SetUserAgent(&HSTRING::from(user_agent)) }.is_ok()
    }

    pub(crate) fn script_enabled(&self) -> bool {
        let state = self.state.borrow();
        let Some(settings) = state.webview.as_ref().and_then(|webview| unsafe { webview.Settings() }.ok()) else { return true };
        let mut enabled = windows::core::BOOL::default();
        unsafe { settings.IsScriptEnabled(&mut enabled) }.map(|_| enabled.as_bool()).unwrap_or(true)
    }

    pub(crate) fn set_script_enabled(&self, enabled: bool) -> bool {
        let state = self.state.borrow();
        let Some(settings) = state.webview.as_ref().and_then(|webview| unsafe { webview.Settings() }.ok()) else { return false };
        unsafe { settings.SetIsScriptEnabled(enabled) }.is_ok()
    }
}
