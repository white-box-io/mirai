//! Settings → Logs: the last lines of mirai.log and crash.log, read off the UI thread.

use std::cell::RefCell;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::*;
use crate::settings_kit::CONTROL_HEIGHT;

const TAIL_LINES: usize = 300;
const TAIL_BYTES: u64 = 256 * 1024;

struct LogsState {
    loaded: bool,
    loading: bool,
    mirai_text: String,
    crash_text: String,
}

thread_local! {
    static STATE: RefCell<LogsState> = const { RefCell::new(LogsState { loaded: false, loading: false, mirai_text: String::new(), crash_text: String::new() }) };
}

fn mirai_log_file() -> PathBuf {
    paths::mirai_dir().join("logs").join("mirai.log")
}

fn last_lines_of(path: &Path) -> String {
    let Ok(mut file) = File::open(path) else { return "No log file yet.".to_string() };
    let length = file.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    if file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES))).is_err() {
        return "Could not read the log file.".to_string();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return "Could not read the log file.".to_string();
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(TAIL_LINES);
    let tail = lines[start..].join("\n");
    if tail.trim().is_empty() { "The log is empty.".to_string() } else { tail }
}

fn copyable_text() -> String {
    STATE.with(|state| {
        let state = state.borrow();
        format!("--- mirai.log ---\n{}\n\n--- crash.log ---\n{}", state.mirai_text, state.crash_text)
    })
}

fn open_log_folder() {
    let folder = paths::mirai_dir().join("logs");
    let _ = std::fs::create_dir_all(&folder);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(&folder).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(&folder).spawn();
}

fn log_block(id: &'static str, text: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(id)
        .w_full()
        .max_h(px(320.))
        .overflow_y_scrollbar()
        .py_3()
        .font_family(theme.mono_font_family.clone())
        .text_size(ui::kit::tokens::text_ui_sm(cx))
        .text_color(theme.foreground)
        .child(text)
        .into_any_element()
}

impl MiraiWindow {
    pub(crate) fn render_logs_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let needs_load = STATE.with(|state| {
            let state = state.borrow();
            !state.loaded && !state.loading
        });
        if needs_load {
            self.reload_logs(cx);
        }
        let (loading, mirai_text, crash_text) = STATE.with(|state| {
            let state = state.borrow();
            (state.loading, state.mirai_text.clone(), state.crash_text.clone())
        });
        let actions = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(Button::new("logs-refresh").outline().h(CONTROL_HEIGHT).label(if loading { "Reading…" } else { "Refresh" }).disabled(loading).on_click(cx.listener(|this, _, _, cx| this.reload_logs(cx))))
            .child(Button::new("logs-open-folder").outline().h(CONTROL_HEIGHT).label("Open log folder").on_click(|_, _, _| open_log_folder()))
            .child(Button::new("logs-copy").outline().h(CONTROL_HEIGHT).label("Copy last 300 lines").on_click(|_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copyable_text()))));
        v_flex()
            .gap_4()
            .child(settings_page_header("Logs", "What Mirai wrote lately. Useful when something goes wrong.", div(), cx))
            .child(settings_section("Actions", "", settings_card(vec![setting_row("Log files", "Last 300 lines of each file.", actions, cx)], cx), cx))
            .child(settings_section("mirai.log", "The app log.", settings_card(vec![log_block("logs-mirai", mirai_text, cx)], cx), cx))
            .child(settings_section("crash.log", "Written when Mirai crashes.", settings_card(vec![log_block("logs-crash", crash_text, cx)], cx), cx))
    }

    fn reload_logs(&mut self, cx: &mut Context<Self>) {
        STATE.with(|state| state.borrow_mut().loading = true);
        cx.spawn(async move |this, cx| {
            let (mirai_text, crash_text) = cx.background_executor().spawn(async { (last_lines_of(&mirai_log_file()), last_lines_of(&paths::crash_log_file())) }).await;
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.mirai_text = mirai_text;
                state.crash_text = crash_text;
                state.loaded = true;
                state.loading = false;
            });
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}
