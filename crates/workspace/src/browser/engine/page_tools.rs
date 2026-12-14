//! Page tools of the engine: native back and forward, the print dialog, Find with a match count,
//! and clearing the browsing data (cookies, cache, site data) of the whole browser profile.

use futures::channel::mpsc::UnboundedSender;
use webview2_com::ClearBrowsingDataCompletedHandler;
use webview2_com::FindActiveMatchIndexChangedEventHandler;
use webview2_com::FindMatchCountChangedEventHandler;
use webview2_com::FindStartCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{BOOL, HSTRING, Interface as _};

use super::{BrowserEngine, BrowserEvent};

fn send_find_count(find: &ICoreWebView2Find, events: &UnboundedSender<BrowserEvent>) {
    let (mut total, mut active) = (0i32, 0i32);
    unsafe {
        let _ = find.MatchCount(&mut total);
        let _ = find.ActiveMatchIndex(&mut active);
    }
    let _ = events.unbounded_send(BrowserEvent::FindCount { total, active: if total > 0 { active + 1 } else { 0 } });
}

fn add_find_handlers(find: &ICoreWebView2Find, events: &UnboundedSender<BrowserEvent>) {
    let count_events = events.clone();
    let on_count = FindMatchCountChangedEventHandler::create(Box::new(move |find, _| {
        if let Some(find) = find {
            send_find_count(&find, &count_events);
        }
        Ok(())
    }));
    let index_events = events.clone();
    let on_index = FindActiveMatchIndexChangedEventHandler::create(Box::new(move |find, _| {
        if let Some(find) = find {
            send_find_count(&find, &index_events);
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = find.add_MatchCountChanged(&on_count, &mut token);
        let _ = find.add_ActiveMatchIndexChanged(&on_index, &mut token);
    }
}

impl BrowserEngine {
    /// Goes back with the browser's own history (works from an error page too). False when there is nowhere to go.
    pub(crate) fn go_back_native(&self) -> bool {
        let state = self.state.borrow();
        let Some(webview) = &state.webview else { return false };
        let mut possible = BOOL::default();
        if unsafe { webview.CanGoBack(&mut possible) }.is_err() || !possible.as_bool() {
            return false;
        }
        unsafe { webview.GoBack() }.is_ok()
    }

    pub(crate) fn can_go_forward(&self) -> bool {
        let state = self.state.borrow();
        let Some(webview) = &state.webview else { return false };
        let mut possible = BOOL::default();
        unsafe { webview.CanGoForward(&mut possible) }.is_ok() && possible.as_bool()
    }

    pub(crate) fn go_forward_native(&self) -> bool {
        let state = self.state.borrow();
        let Some(webview) = &state.webview else { return false };
        let mut possible = BOOL::default();
        if unsafe { webview.CanGoForward(&mut possible) }.is_err() || !possible.as_bool() {
            return false;
        }
        unsafe { webview.GoForward() }.is_ok()
    }

    /// The browser's print dialog (with "Save as PDF"). False when this WebView2 is too old for it.
    pub(super) fn show_print_ui(&self) -> bool {
        let state = self.state.borrow();
        let Some(webview16) = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_16>().ok()) else { return false };
        unsafe { webview16.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) }.is_ok()
    }

    /// Deletes cookies, cache and site data of the whole browser profile (every tab).
    pub(crate) fn clear_browsing_data(&self) {
        let state = self.state.borrow();
        let profile = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_13>().ok()).and_then(|webview13| unsafe { webview13.Profile() }.ok());
        let Some(profile2) = profile.and_then(|profile| profile.cast::<ICoreWebView2Profile2>().ok()) else { return };
        let done = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
        if let Err(error) = unsafe { profile2.ClearBrowsingDataAll(&done) } {
            eprintln!("browser: ClearBrowsingDataAll failed: {error}");
        }
    }

    /// Starts or restarts Find with `text` and reports match counts as `BrowserEvent::FindCount`.
    /// False when this WebView2 has no Find API (then the caller falls back to the page's own find).
    pub(crate) fn find_start(&self, text: &str) -> bool {
        let mut state = self.state.borrow_mut();
        let (Some(webview), Some(environment), Some(events)) = (state.webview.clone(), state.environment.clone(), state.events.clone()) else { return false };
        let Some(find) = webview.cast::<ICoreWebView2_28>().ok().and_then(|webview28| unsafe { webview28.Find() }.ok()) else { return false };
        let Some(environment15) = environment.cast::<ICoreWebView2Environment15>().ok() else { return false };
        let Ok(options) = (unsafe { environment15.CreateFindOptions() }) else { return false };
        unsafe {
            let _ = options.SetFindTerm(&HSTRING::from(text));
            let _ = options.SetShouldHighlightAllMatches(true);
            let _ = options.SetSuppressDefaultFindDialog(true);
        }
        if !state.find_handlers_added {
            add_find_handlers(&find, &events);
            state.find_handlers_added = true;
        }
        let started = FindStartCompletedHandler::create(Box::new(|_| Ok(())));
        unsafe { find.Start(&options, &started) }.is_ok()
    }

    /// Moves to the next or previous match. False when this WebView2 has no Find API.
    pub(crate) fn find_next(&self, backwards: bool) -> bool {
        let state = self.state.borrow();
        let Some(find) = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_28>().ok()).and_then(|webview28| unsafe { webview28.Find() }.ok()) else { return false };
        let moved = if backwards { unsafe { find.FindPrevious() } } else { unsafe { find.FindNext() } };
        moved.is_ok()
    }

    pub(crate) fn find_stop(&self) {
        let state = self.state.borrow();
        let Some(find) = state.webview.as_ref().and_then(|webview| webview.cast::<ICoreWebView2_28>().ok()).and_then(|webview28| unsafe { webview28.Find() }.ok()) else { return };
        let _ = unsafe { find.Stop() };
    }
}
