//! Drag and drop in the file tree: drag rows onto a folder to move them there, like VS Code.

use super::*;

#[derive(Clone)]
pub struct DraggedPaths {
    pub paths: Vec<PathBuf>,
}

impl Render for DraggedPaths {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .text_size(ui::kit::tokens::text_ui(cx))
            .rounded(ui::kit::tokens::radius_md())
            .bg(theme.tab_active)
            .text_color(theme.tab_active_foreground)
            .border_1()
            .border_color(theme.border)
            .child(drag_label(&self.paths))
    }
}

fn drag_label(paths: &[PathBuf]) -> String {
    match paths {
        [single] => name_of(single),
        _ => format!("{} items", paths.len()),
    }
}

/// The folder a drop lands in: a folder row itself, or the parent folder of a file row.
pub fn drop_target_folder(target: &Path, target_is_dir: bool) -> PathBuf {
    if target_is_dir {
        target.to_path_buf()
    } else {
        target.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

/// False for a folder moved into itself or its own child, and for a move to the parent it already has.
pub fn can_move(source: &Path, into: &Path) -> bool {
    match source.parent() {
        Some(parent) => parent != into && !into.starts_with(source),
        None => false,
    }
}

/// Moves to run, and the names skipped because the target already has them.
fn plan_drop(paths: &[PathBuf], folder: &Path) -> (Vec<(PathBuf, PathBuf)>, Vec<String>) {
    let mut moves = Vec::new();
    let mut clashes = Vec::new();
    for source in paths.iter().filter(|source| source.exists() && can_move(source, folder)) {
        let name = name_of(source);
        let to = folder.join(&name);
        if to.exists() {
            clashes.push(name);
        } else {
            moves.push((source.clone(), to));
        }
    }
    (moves, clashes)
}

impl ProjectPanel {
    pub(super) fn paths_for_drag(&self, path: &Path) -> DraggedPaths {
        let paths = if self.is_row_selected(path) { self.selected_paths() } else { vec![path.to_path_buf()] };
        DraggedPaths { paths }
    }

    pub(super) fn drop_dragged(&mut self, dragged: &DraggedPaths, target: &Path, target_is_dir: bool, cx: &mut Context<Self>) {
        let folder = drop_target_folder(target, target_is_dir);
        let (moves, clashes) = plan_drop(&dragged.paths, &folder);
        if !clashes.is_empty() {
            self.notice(format!("Not moved, name already used in {}: {}", name_of(&folder), clashes.join(", ")), cx);
        }
        if moves.is_empty() {
            return;
        }
        self.transfer(moves, true, Some(folder), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn folder_rows_are_the_drop_folder_and_file_rows_use_their_parent() {
        assert_eq!(drop_target_folder(Path::new("root/src"), true), PathBuf::from("root/src"));
        assert_eq!(drop_target_folder(Path::new("root/src/a.rs"), false), PathBuf::from("root/src"));
    }

    #[::core::prelude::v1::test]
    fn folder_cannot_move_into_itself_or_its_child() {
        assert!(!can_move(Path::new("root/src"), Path::new("root/src")));
        assert!(!can_move(Path::new("root/src"), Path::new("root/src/inner")));
    }

    #[::core::prelude::v1::test]
    fn move_to_the_parent_it_already_has_is_refused() {
        assert!(!can_move(Path::new("root/src/a.rs"), Path::new("root/src")));
    }

    #[::core::prelude::v1::test]
    fn move_to_another_folder_is_allowed() {
        assert!(can_move(Path::new("root/src/a.rs"), Path::new("root/docs")));
        assert!(can_move(Path::new("root/src"), Path::new("root/docs")));
        assert!(!can_move(Path::new("root/src/inner"), Path::new("root/src")));
    }
}
