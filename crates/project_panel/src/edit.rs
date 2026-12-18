//! The inline name box of New File, New Folder and Rename: Enter confirms, Escape cancels, clicking away
//! saves a typed name and drops an empty one.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::file_ops::{is_valid_name, remap_path};
use crate::{ProjectPanel, ProjectPanelEvent};

/// File name of the placeholder row that holds the "new" input. Not a legal Windows name, so it never clashes.
const NEW_ROW_NAME: &str = "<new>";

pub(crate) enum EditKind {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
}

pub(crate) struct PendingEdit {
    pub kind: EditKind,
    pub input: Entity<InputState>,
    _subscription: Subscription,
}

impl PendingEdit {
    /// The row that shows the input: the placeholder row of a new item, or the renamed row itself.
    pub fn row_path(&self) -> PathBuf {
        match &self.kind {
            EditKind::NewFile(parent) | EditKind::NewFolder(parent) => parent.join(NEW_ROW_NAME),
            EditKind::Rename(path) => path.clone(),
        }
    }
}

enum EditOutcome {
    Created { path: PathBuf, is_dir: bool },
    Moved { from: PathBuf, to: PathBuf },
    Unchanged,
}

impl ProjectPanel {
    /// `target` is a folder (create inside) or a file (create beside it).
    pub(crate) fn start_new(&mut self, is_dir: bool, target: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        let parent = if target.is_dir() { target.to_path_buf() } else { target.parent().map(Path::to_path_buf).unwrap_or(root.clone()) };
        if parent != root {
            self.expanded.insert(parent.clone());
        }
        let kind = if is_dir { EditKind::NewFolder(parent) } else { EditKind::NewFile(parent) };
        self.begin_edit(kind, String::new(), window, cx);
    }

    pub(crate) fn start_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = crate::tree::name_of(&path);
        self.begin_edit(EditKind::Rename(path), name, window, cx);
    }

    fn begin_edit(&mut self, kind: EditKind, initial: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            match event {
                InputEvent::PressEnter { .. } => this.confirm_edit(window, cx),
                InputEvent::Blur => this.finish_on_blur(window, cx),
                _ => {}
            }
        });
        let focus_input = input.clone();
        window.defer(cx, move |window, cx| focus_input.update(cx, |input, cx| input.focus(window, cx)));
        self.pending = Some(PendingEdit { kind, input, _subscription: subscription });
        self.reload(cx);
        if let Some(row) = self.pending.as_ref().map(PendingEdit::row_path) {
            self.scroll_to_path(&row);
        }
        cx.notify();
    }

    pub(crate) fn confirm_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.pending.take() else { return };
        let name = edit.input.read(cx).value().trim().to_string();
        match apply_edit(&edit.kind, &name) {
            Err(message) => {
                self.pending = Some(edit);
                cx.emit(ProjectPanelEvent::Notice(message));
            }
            Ok(outcome) => self.finish_edit(outcome, window, cx),
        }
        cx.notify();
    }

    /// Clicked away (like VS Code): a typed name is saved, an empty or bad one is dropped.
    fn finish_on_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.pending.as_ref().map(|edit| edit.input.read(cx).value().trim().to_string()).unwrap_or_default();
        if !typed.is_empty() {
            self.confirm_edit(window, cx);
        }
        self.cancel_edit(window, cx);
    }

    pub(crate) fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.take().is_none() {
            return;
        }
        self.reload(cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn finish_edit(&mut self, outcome: EditOutcome, window: &mut Window, cx: &mut Context<Self>) {
        match &outcome {
            EditOutcome::Created { path, is_dir } => {
                if *is_dir {
                    self.expanded.insert(path.clone());
                }
                self.selected = Some(path.clone());
            }
            EditOutcome::Moved { from, to } => {
                self.expanded = self.expanded.drain().map(|path| remap_path(&path, from, to)).collect();
                self.selected = Some(to.clone());
            }
            EditOutcome::Unchanged => {}
        }
        self.reload(cx);
        self.refresh_git_status(cx);
        if let Some(path) = self.selected.clone() {
            self.scroll_to_path(&path);
        }
        self.focus_handle.focus(window, cx);
        match outcome {
            EditOutcome::Created { path, is_dir: false } => cx.emit(ProjectPanelEvent::OpenFile(path)),
            EditOutcome::Moved { from, to } => cx.emit(ProjectPanelEvent::PathMoved { from, to }),
            _ => {}
        }
    }
}

fn apply_edit(kind: &EditKind, name: &str) -> Result<EditOutcome, String> {
    if !is_valid_name(name) {
        return Err(format!("\"{name}\" is not a valid name"));
    }
    match kind {
        EditKind::NewFile(parent) => {
            let path = parent.join(name);
            std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|error| format!("could not create {}: {error}", path.display()))?;
            Ok(EditOutcome::Created { path, is_dir: false })
        }
        EditKind::NewFolder(parent) => {
            let path = parent.join(name);
            std::fs::create_dir(&path).map_err(|error| format!("could not create {}: {error}", path.display()))?;
            Ok(EditOutcome::Created { path, is_dir: true })
        }
        EditKind::Rename(from) => {
            let to = from.with_file_name(name);
            if &to == from {
                return Ok(EditOutcome::Unchanged);
            }
            let only_case_differs = to.to_string_lossy().eq_ignore_ascii_case(&from.to_string_lossy());
            if to.exists() && !only_case_differs {
                return Err(format!("{name} already exists here"));
            }
            std::fs::rename(from, &to).map_err(|error| format!("could not rename {}: {error}", from.display()))?;
            Ok(EditOutcome::Moved { from: from.clone(), to })
        }
    }
}
