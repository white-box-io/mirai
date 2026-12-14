//! WebView2's own password saving and autofill, for the person's profile only. The agent profile never
//! saves or fills passwords. The "Save passwords" switch in the More menu turns it off and on.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface as _;

use super::BrowserEngine;

/// The saved switch: on unless the person turned it off.
pub(crate) fn passwords_wanted() -> bool {
    !agent::store::load_preferences().browser_save_passwords_off
}

pub(super) fn apply(webview: &ICoreWebView2, on: bool) {
    let Ok(settings) = (unsafe { webview.Settings() }) else { return };
    let Ok(settings4) = settings.cast::<ICoreWebView2Settings4>() else { return };
    let _ = unsafe { settings4.SetIsPasswordAutosaveEnabled(on) };
    let _ = unsafe { settings4.SetIsGeneralAutofillEnabled(on) };
}

impl BrowserEngine {
    /// Applies the switch to a running tab; tabs of the agent profile are left alone.
    pub(crate) fn set_password_save(&self, on: bool) {
        let state = self.state.borrow();
        if let (true, Some(webview)) = (state.user_profile, state.webview.as_ref()) {
            apply(webview, on);
        }
    }
}
