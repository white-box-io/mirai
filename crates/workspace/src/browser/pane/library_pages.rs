//! Ctrl+H and Ctrl+J: the history page and the downloads page. Each is a small HTML file made from a
//! template in `pages/`, written to `~/.mirai/browser/` and opened in a new tab.

use super::*;
use crate::browser::library::Visit;

const HISTORY_TEMPLATE: &str = include_str!("../pages/history.html");
const DOWNLOADS_TEMPLATE: &str = include_str!("../pages/downloads.html");
const MAX_HISTORY_ROWS: usize = 1500;

#[derive(Clone, Copy)]
pub(crate) enum LibraryPage {
    History,
    Downloads,
}

/// Puts `data` into the template as JSON; the page script builds the rows.
fn fill_template(template: &str, data: &Value) -> String {
    let safe_json = data.to_string().replace("</", "<\\/").replace("<!--", "<\\!--");
    template.replace("{{DATA}}", &safe_json)
}

fn history_data(history: &[Visit]) -> Value {
    let mut recent: Vec<&Visit> = history.iter().collect();
    recent.sort_by(|first, second| second.last_seen.cmp(&first.last_seen));
    let rows: Vec<Value> = recent.into_iter().take(MAX_HISTORY_ROWS).map(|visit| json!({ "url": visit.url, "title": visit.title, "last_seen": visit.last_seen })).collect();
    json!(rows)
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn download_state(download: &Download) -> String {
    match download.finished {
        Some(true) => "done".to_string(),
        Some(false) => "failed".to_string(),
        None if download.total > 0 => format!("{}%", download.received * 100 / download.total),
        None => format!("{} KB", download.received / 1024),
    }
}

fn downloads_data(downloads: &[Download]) -> Value {
    let rows: Vec<Value> = downloads
        .iter()
        .map(|download| {
            let name = if download.path.is_empty() { file_name(&download.url) } else { file_name(&download.path) };
            json!({ "name": name, "path": download.path, "url": download.url, "state": download_state(download), "finished": download.finished, "file_url": normalize_address(&download.path) })
        })
        .collect();
    json!(rows)
}

impl MiraiWindow {
    pub(crate) fn open_library_page(&mut self, page: LibraryPage, window: &mut Window, cx: &mut Context<Self>) {
        let (file_name, html) = match page {
            LibraryPage::History => ("history.html", fill_template(HISTORY_TEMPLATE, &history_data(&self.browser_shared.library.history))),
            LibraryPage::Downloads => ("downloads.html", fill_template(DOWNLOADS_TEMPLATE, &downloads_data(&self.browser_shared.downloads))),
        };
        let path = paths::mirai_dir().join("browser").join(file_name);
        cx.spawn_in(window, async move |this, cx| {
            let write_path = path.clone();
            let written = cx
                .background_executor()
                .spawn(async move {
                    if let Some(folder) = write_path.parent() {
                        std::fs::create_dir_all(folder)?;
                    }
                    std::fs::write(&write_path, html)
                })
                .await;
            if written.is_err() {
                return;
            }
            let address = normalize_address(&path.display().to_string());
            let _ = this.update_in(cx, |this, window, cx| this.new_browser_tab(Some(address), window, cx));
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn template_data_cannot_close_the_script() {
        let page = fill_template("const DATA = {{DATA}};", &json!([{ "title": "</script><b>" }]));
        assert!(!page.contains("</script"));
    }

    #[::core::prelude::v1::test]
    fn newest_history_comes_first() {
        let visit = |url: &str, last_seen| Visit { url: url.to_string(), title: String::new(), visits: 1, last_seen };
        let data = history_data(&[visit("a", 1), visit("b", 9)]);
        assert_eq!(data[0]["url"], "b");
    }
}
