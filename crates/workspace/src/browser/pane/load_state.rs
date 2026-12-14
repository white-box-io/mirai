//! Loading, Stop, load timeout, failed loads and crashed pages.

use super::*;

/// Answers every agent waiting for a load with `message` as an error.
fn drain_load_waiters(browser: &mut BrowserState, message: &str) {
    for waiter in std::mem::take(&mut browser.load_waiters) {
        let _ = waiter.send(Err(message.to_string()));
    }
}

impl MiraiWindow {
    /// A load started: show Stop, clear the old error, and give up after `LOAD_TIMEOUT`.
    pub(super) fn on_load_started(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.loading = true;
        browser.load_error = None;
        browser.http_status = None;
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LOAD_TIMEOUT).await;
            let _ = this.update(cx, |this, cx| this.on_load_timed_out(id, cx));
        });
        browser.load_timer = Some(timer);
    }

    pub(super) fn on_load_finished(&mut self, id: u32) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.loading = false;
        browser.load_timer = None;
        if browser.load_error.is_none() {
            browser.crash_reloaded = false;
        }
    }

    fn on_load_timed_out(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if !browser.loading {
            return;
        }
        if let Some(engine) = &browser.engine {
            engine.stop();
        }
        let seconds = LOAD_TIMEOUT.as_secs();
        self.fail_load(id, None, format!("The page did not finish loading in {seconds} seconds."));
        cx.notify();
    }

    /// Shows the error in place of the page and answers agents waiting for the load.
    pub(super) fn fail_load(&mut self, id: u32, url: Option<String>, reason: String) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        let url = url.filter(|url| !url.is_empty()).unwrap_or_else(|| browser.url.clone());
        browser.loading = false;
        browser.load_timer = None;
        for waiter in std::mem::take(&mut browser.load_waiters) {
            let _ = waiter.send(Err(format!("{url}: {reason}")));
        }
        browser.load_error = Some((url, reason));
    }

    /// WebView2 could not start: show the error in the pane and answer every waiting agent now.
    pub(super) fn on_engine_start_failed(&mut self, id: u32, message: String) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.engine = None;
        browser.loading = false;
        browser.load_timer = None;
        drain_load_waiters(browser, &message);
        browser.start_error = Some(message);
    }

    /// First crash: reload by itself. A second crash before a good load: show the error.
    pub(super) fn on_page_crashed(&mut self, id: u32, engine_gone: bool) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if browser.crash_reloaded {
            self.fail_load(id, None, "The page crashed again. Retry to load it once more.".to_string());
            return;
        }
        browser.crash_reloaded = true;
        if engine_gone {
            drain_load_waiters(browser, "the browser crashed; call browser_open again");
            browser.pending_url = Some(browser.url.clone()).filter(|url| !url.is_empty());
            browser.engine = None;
            return;
        }
        if let Some(engine) = &browser.engine {
            engine.reload();
        }
    }

    pub(crate) fn browser_stop(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        if let Some(engine) = &browser.engine {
            engine.stop();
        }
        browser.loading = false;
        browser.load_timer = None;
        cx.notify();
    }

    /// "Go back" on the error page: the page before it, or a blank page when there is none.
    pub(crate) fn browser_leave_error(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.load_error = None;
        browser.loading = false;
        if let Some(engine) = &browser.engine {
            if !engine.go_back_native() {
                engine.navigate("about:blank");
            }
        }
        cx.notify();
    }

    pub(crate) fn browser_retry(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        let Some((url, _)) = browser.load_error.take() else { return };
        browser.crash_reloaded = false;
        match &browser.engine {
            Some(engine) if !url.is_empty() => engine.navigate(&url),
            Some(engine) => engine.reload(),
            None => browser.pending_url = Some(url),
        }
        cx.notify();
    }
}
