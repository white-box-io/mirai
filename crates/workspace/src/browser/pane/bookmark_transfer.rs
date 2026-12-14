//! The ⋯ menu's bookmark import and export: a bookmarks HTML file, or Chrome and Edge's own bookmarks.

use std::path::PathBuf;

use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser::library::browser_bookmarks_file;

impl MiraiWindow {
    fn say_bookmark_notice(&self, notice: String) {
        self.hub.read().notice.replace(notice);
    }

    pub(crate) fn import_bookmarks_from_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Import bookmarks".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else { return };
            let Some(file) = files.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.import_bookmarks_path(file, "file", cx));
        })
        .detach();
    }

    pub(crate) fn import_bookmarks_from_browser(&mut self, browser: &'static str, cx: &mut Context<Self>) {
        match browser_bookmarks_file(browser) {
            Some(file) if file.is_file() => self.import_bookmarks_path(file, browser, cx),
            _ => self.say_bookmark_notice(format!("no {browser} bookmarks found")),
        }
    }

    fn import_bookmarks_path(&mut self, file: PathBuf, source: &'static str, cx: &mut Context<Self>) {
        let reading = cx.background_executor().spawn(async move { std::fs::read_to_string(&file).map_err(|error| format!("could not read the file: {error}")) });
        cx.spawn(async move |this, cx| {
            let text = reading.await;
            let _ = this.update(cx, |this, cx| {
                let outcome = text.and_then(|text| this.browser_shared.library.import_bookmarks_text(&text));
                let notice = match outcome {
                    Ok(added) => {
                        this.browser_shared.library.persist_bookmarks();
                        format!("imported {added} new bookmarks from {source}")
                    }
                    Err(error) => format!("bookmark import failed: {error}"),
                };
                this.say_bookmark_notice(notice);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn export_bookmarks_to_file(&mut self, cx: &mut Context<Self>) {
        let html = self.browser_shared.library.export_bookmarks_html();
        let picked = cx.prompt_for_new_path(&paths::home_dir(), Some("bookmarks.html"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(file))) = picked.await else { return };
            let writing = cx.background_executor().spawn(async move { std::fs::write(&file, html).map(|()| file).map_err(|error| error.to_string()) });
            let notice = match writing.await {
                Ok(file) => format!("bookmarks exported to {}", file.display()),
                Err(error) => format!("bookmark export failed: {error}"),
            };
            let _ = this.update(cx, |this, _| this.say_bookmark_notice(notice));
        })
        .detach();
    }
}
