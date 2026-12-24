//! `workspace.applyEdit` from an extension: files are created, renamed and deleted here on disk, in the order
//! given, then the window applies the text edits (open files in their editors, others on disk) and answers.

use std::path::Path;

use gpui_kit::*;
use serde_json::{Value, json};
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::main_thread::workspace_edit::{EditOp, parse_workspace_edit};

use crate::{ExtHost, ExtHostEvent};

fn create_file(path: &Path, overwrite: bool, ignore_if_exists: bool) -> Result<(), String> {
    if path.exists() {
        if ignore_if_exists {
            return Ok(());
        }
        if !overwrite {
            return Err(format!("{} already exists", path.display()));
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, b"").map_err(|error| error.to_string())
}

fn delete_path(path: &Path, recursive: bool, ignore_if_not_exists: bool) -> Result<(), String> {
    if !path.exists() {
        return if ignore_if_not_exists { Ok(()) } else { Err(format!("{} does not exist", path.display())) };
    }
    let outcome = if path.is_dir() {
        if recursive { std::fs::remove_dir_all(path) } else { std::fs::remove_dir(path) }
    } else {
        std::fs::remove_file(path)
    };
    outcome.map_err(|error| error.to_string())
}

fn rename_path(old_path: &Path, new_path: &Path, overwrite: bool, ignore_if_exists: bool) -> Result<(), String> {
    if new_path.exists() {
        if ignore_if_exists {
            return Ok(());
        }
        if !overwrite {
            return Err(format!("{} already exists", new_path.display()));
        }
    }
    if let Some(parent) = new_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::rename(old_path, new_path).map_err(|error| error.to_string())
}

/// Does the file operations of `ops`; the text edits are left for the editor. The first failure stops the rest.
pub(crate) fn apply_file_ops(ops: &[EditOp]) -> Result<(), String> {
    for op in ops {
        match op {
            EditOp::Text { .. } => {}
            EditOp::Create { path, overwrite, ignore_if_exists } => create_file(path, *overwrite, *ignore_if_exists)?,
            EditOp::Delete { path, recursive, ignore_if_not_exists } => delete_path(path, *recursive, *ignore_if_not_exists)?,
            EditOp::Rename { old_path, new_path, overwrite, ignore_if_exists } => rename_path(old_path, new_path, *overwrite, *ignore_if_exists)?,
        }
    }
    Ok(())
}

impl ExtHost {
    pub(crate) fn handle_workspace_edit(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        let edit = request.json(0);
        let ops = parse_workspace_edit(&edit);
        if let Err(reason) = apply_file_ops(&ops) {
            eprintln!("[exthost] workspace edit not applied: {reason}");
            return self.reply(request.req, json!(false));
        }
        if !ops.iter().any(|op| matches!(op, EditOp::Text { .. })) {
            return self.reply(request.req, json!(true));
        }
        cx.emit(ExtHostEvent::ApplyTextEdits { req: request.req, edit });
    }

    /// The window's answer to a workspace edit it applied (or could not).
    pub fn answer_workspace_edit(&self, req: Option<u32>, applied: bool) {
        self.reply(req, Value::Bool(applied));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[::core::prelude::v1::test]
    fn creates_renames_and_deletes_in_order() {
        let folder = std::env::temp_dir().join(format!("mirai-ext-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (made, moved): (PathBuf, PathBuf) = (folder.join("a/new.js"), folder.join("b/moved.js"));
        let ops = vec![
            EditOp::Create { path: made.clone(), overwrite: false, ignore_if_exists: false },
            EditOp::Rename { old_path: made.clone(), new_path: moved.clone(), overwrite: false, ignore_if_exists: false },
        ];
        apply_file_ops(&ops).unwrap();
        assert!(!made.exists() && moved.exists());
        assert!(apply_file_ops(&[EditOp::Create { path: moved.clone(), overwrite: false, ignore_if_exists: false }]).is_err());
        apply_file_ops(&[EditOp::Create { path: moved.clone(), overwrite: false, ignore_if_exists: true }]).unwrap();
        apply_file_ops(&[EditOp::Delete { path: moved.clone(), recursive: false, ignore_if_not_exists: false }]).unwrap();
        assert!(!moved.exists());
        apply_file_ops(&[EditOp::Delete { path: moved, recursive: false, ignore_if_not_exists: true }]).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
    }
}
