//! Editor breakpoint and paused-line synchronization.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use debug_service::breakpoints::Breakpoint;
use gpui_kit::*;

use super::actions::{await_request, set_error};
use crate::MiraiWindow;

impl MiraiWindow {
    /// A gutter click or F9 arrives with a 0-based editor line; breakpoints are 1-based DAP lines.
    pub(crate) fn on_toggle_breakpoint(&mut self, path: PathBuf, line: u32, cx: &mut Context<Self>) {
        let service = self.debug_service(cx);
        let dap_line = line + 1;
        cx.spawn(async move |this, cx| {
            let listed = match await_request(service.breakpoints()).await {
                Ok(listed) => listed,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                    return;
                }
            };
            let existing = listed.iter()
                .find(|breakpoint| same_file(&breakpoint.file, &path) && breakpoint.line == dap_line)
                .map(|breakpoint| breakpoint.id.clone());
            let result = match existing {
                Some(id) => await_request(service.remove_breakpoint(&id)).await,
                None => await_request(service.add_breakpoint(Breakpoint::new(path.to_string_lossy().to_string(), dap_line))).await.map(|_| ()),
            };
            if let Err(error) = result {
                let _ = this.update(cx, |this, cx| set_error(this, error, cx));
                return;
            }
            let updated = await_request(service.breakpoints()).await.unwrap_or(listed);
            let _ = this.update(cx, |this, cx| {
                this.debugger.breakpoints = updated;
                push_file_breakpoints(this, &path, cx);
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

/// Shows a stopped location: open the file at the 1-based DAP line and highlight the 0-based row.
pub(crate) fn show_paused(this: &mut MiraiWindow, file: PathBuf, line: u32, window: &mut Window, cx: &mut Context<MiraiWindow>) {
    let dap_line = line.max(1);
    this.open_file_at(file.clone(), Some(dap_line), window, cx);
    let editor_line = dap_line - 1;
    this.editor_pane.update(cx, |pane, cx| pane.set_paused_line(Some((file, editor_line)), cx));
}

pub(crate) fn clear_paused(this: &mut MiraiWindow, cx: &mut Context<MiraiWindow>) {
    this.editor_pane.update(cx, |pane, cx| pane.set_paused_line(None, cx));
}

pub(crate) fn sync_breakpoints(this: &mut MiraiWindow, cx: &mut Context<MiraiWindow>) {
    let mut per_file: HashMap<PathBuf, Vec<u32>> = HashMap::new();
    for breakpoint in &this.debugger.breakpoints {
        let line = breakpoint.line.saturating_sub(1);
        per_file.entry(PathBuf::from(&breakpoint.file)).or_default().push(line);
    }
    this.editor_pane.update(cx, |pane, cx| {
        for (path, lines) in per_file {
            pane.set_breakpoint_lines(path, lines, cx);
        }
    });
}

fn push_file_breakpoints(this: &mut MiraiWindow, path: &Path, cx: &mut Context<MiraiWindow>) {
    let mut lines: Vec<u32> = this.debugger.breakpoints.iter()
        .filter(|breakpoint| same_file(&breakpoint.file, path))
        .map(|breakpoint| breakpoint.line.saturating_sub(1))
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let path = path.to_path_buf();
    this.editor_pane.update(cx, |pane, cx| pane.set_breakpoint_lines(path, lines, cx));
}

fn same_file(file: &str, path: &Path) -> bool {
    if Path::new(file) == path { return true; }
    let left = file.replace('\\', "/");
    let right = path.to_string_lossy().replace('\\', "/");
    left.eq_ignore_ascii_case(&right)
}
