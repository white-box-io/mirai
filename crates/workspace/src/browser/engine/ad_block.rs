//! A small ad and tracker blocker: requests to hosts in `ad_hosts.txt` (or their subdomains) get an empty 403,
//! so pages load faster and use less memory. Turned off from the browser's ⋯ menu.

use std::collections::HashSet;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{WebResourceRequestedEventHandler, take_pwstr};
use windows::core::{HSTRING, Interface as _, PWSTR};

static BLOCKING: AtomicBool = AtomicBool::new(true);

static AD_HOSTS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| include_str!("ad_hosts.txt").lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect());

pub(crate) fn set_blocking(on: bool) {
    BLOCKING.store(on, Ordering::Relaxed);
}

pub(crate) fn is_blocking() -> bool {
    BLOCKING.load(Ordering::Relaxed)
}

pub(crate) fn host_of(url: &str) -> Option<&str> {
    let after_scheme = url.split("://").nth(1)?;
    let host_and_port = after_scheme.split(['/', '?', '#']).next()?;
    let host = host_and_port.rsplit('@').next()?;
    Some(host.split(':').next().unwrap_or(host))
}

/// True for "doubleclick.net" and "ad.doubleclick.net", not for "notdoubleclick.net".
pub(crate) fn is_ad_url(url: &str) -> bool {
    let Some(host) = host_of(url) else { return false };
    let host = host.to_ascii_lowercase();
    let mut rest = host.as_str();
    loop {
        if AD_HOSTS.contains(rest) {
            return true;
        }
        match rest.split_once('.') {
            Some((_, parent)) if parent.contains('.') => rest = parent,
            _ => return false,
        }
    }
}

fn request_url(args: &ICoreWebView2WebResourceRequestedEventArgs) -> Option<String> {
    let request = unsafe { args.Request() }.ok()?;
    let mut uri = PWSTR::null();
    unsafe { request.Uri(&mut uri) }.ok()?;
    Some(take_pwstr(uri))
}

fn page_allows_ads(webview: &ICoreWebView2) -> bool {
    let mut source = PWSTR::null();
    if unsafe { webview.Source(&mut source) }.is_err() {
        return false;
    }
    super::ad_allowlist::page_allows_ads(&take_pwstr(source))
}

fn block(environment: &ICoreWebView2Environment, args: &ICoreWebView2WebResourceRequestedEventArgs) {
    if let Ok(response) = unsafe { environment.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked"), &HSTRING::new()) } {
        let _ = unsafe { args.SetResponse(&response) };
    }
}

pub(super) fn add_ad_blocker(webview: &ICoreWebView2) {
    let Ok(environment) = webview.cast::<ICoreWebView2_2>().and_then(|webview2| unsafe { webview2.Environment() }) else { return };
    let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
        let Some(args) = args else { return Ok(()) };
        if is_blocking() && request_url(&args).is_some_and(|url| is_ad_url(&url)) && !sender.as_ref().is_some_and(page_allows_ads) {
            block(&environment, &args);
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        let _ = webview.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let _ = webview.add_WebResourceRequested(&handler, &mut token);
    }
}

#[cfg(test)]
mod tests {
    use super::is_ad_url;

    #[test]
    fn matches_listed_hosts_and_subdomains_only() {
        assert!(is_ad_url("https://ad.doubleclick.net/x.js"));
        assert!(is_ad_url("https://doubleclick.net/"));
        assert!(!is_ad_url("https://notdoubleclick.net/"));
        assert!(!is_ad_url("https://github.com/"));
        assert!(!is_ad_url("about:blank"));
    }
}
