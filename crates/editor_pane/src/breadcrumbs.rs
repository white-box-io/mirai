//! The path bar above the editor, like VS Code's breadcrumbs: the file's folders from the project root, with
//! the file name last and brightest.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use std::path::{Path, PathBuf};

use crate::EditorPane;

/// The file's path parts below the project root (the whole path when it is outside the root).
pub fn path_parts(path: &Path, root: &Path) -> Vec<String> {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect()
}

const DECLARATION_WORDS: [&str; 10] = ["function", "class", "interface", "trait", "enum", "fn", "def", "impl", "struct", "mod"];
const MODIFIER_WORDS: [&str; 9] = ["pub", "pub(crate)", "public", "private", "protected", "static", "abstract", "final", "async"];

/// The declared name when `line` starts a function, class or similar: "function save(" -> "save".
pub(crate) fn declared_name(line: &str) -> Option<String> {
    let mut words = line.split_whitespace().skip_while(|word| MODIFIER_WORDS.contains(word) || word.starts_with("export"));
    let keyword = words.next()?;
    if !DECLARATION_WORDS.contains(&keyword) {
        return None;
    }
    let name: String = words.next()?.chars().take_while(|character| character.is_alphanumeric() || *character == '_').collect();
    (!name.is_empty()).then_some(name)
}

pub(crate) fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The class and function around `cursor_line`, outermost first, found by indentation (no language server).
pub fn enclosing_symbols(text: &str, cursor_line: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().take(cursor_line + 1).collect();
    let Some(current) = lines.last() else { return Vec::new() };
    let mut limit = if current.trim().is_empty() { usize::MAX } else { indent_of(current) + 1 };
    let mut symbols = Vec::new();
    for line in lines.iter().rev() {
        let trimmed = line.trim();
        let is_brace_or_comment = ["{", "}", "//", "#", "*", "/*"].iter().any(|start| trimmed.starts_with(start));
        if trimmed.is_empty() || is_brace_or_comment || indent_of(line) >= limit {
            continue;
        }
        if let Some(name) = declared_name(line) {
            symbols.insert(0, name);
            if symbols.len() == 2 {
                break;
            }
        }
        limit = indent_of(line);
        if limit == 0 {
            break;
        }
    }
    symbols
}

const MAX_FOLDER_ENTRIES: usize = 300;
/// Menus build their submenus at once, so only this many folder levels open as submenus.
const MAX_SUBMENU_DEPTH: usize = 1;

/// The root the path bar starts from: the project root, or for a file outside it the file's own git
/// project, else its parent folder.
pub fn crumb_root(path: &Path, project_root: &Path) -> PathBuf {
    if path.starts_with(project_root) {
        return project_root.to_path_buf();
    }
    let parent = path.parent().unwrap_or(path);
    parent.ancestors().find(|folder| folder.join(".git").exists()).unwrap_or(parent).to_path_buf()
}

/// The folder's entries, folders first, then files; each group by name.
fn folder_entries(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<(String, PathBuf, bool)> = read
        .flatten()
        .map(|entry| {
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            (entry.file_name().to_string_lossy().into_owned(), entry.path(), is_dir)
        })
        .filter(|(name, _, _)| name != ".git")
        .collect();
    entries.sort_by_key(|(name, _, is_dir)| (!*is_dir, name.to_lowercase()));
    entries.truncate(MAX_FOLDER_ENTRIES);
    entries
}

fn open_from_menu(pane: &WeakEntity<EditorPane>, path: PathBuf, window: &mut Window, cx: &mut App) {
    pane.update(cx, |pane, cx| {
        if let Err(message) = pane.open(path, window, cx) {
            pane.notice = Some(message);
            cx.notify();
        }
    })
    .ok();
}

/// A folder's entries as a menu: files open, folders open a submenu of their own (one level deep).
fn folder_menu(menu: PopupMenu, dir: PathBuf, current: PathBuf, pane: WeakEntity<EditorPane>, depth: usize, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let mut menu = menu.min_w(px(200.)).max_h(::theme::sizes::MENU_MAX_HEIGHT).scrollable(true);
    for (name, path, is_dir) in folder_entries(&dir) {
        if is_dir && depth >= MAX_SUBMENU_DEPTH {
            menu = menu.item(PopupMenuItem::new(format!("{name}/")).disabled(true));
        } else if is_dir {
            let (child_current, child_pane, child_dir) = (current.clone(), pane.clone(), path);
            menu = menu.submenu(name, window, cx, move |submenu, window, cx| folder_menu(submenu, child_dir.clone(), child_current.clone(), child_pane.clone(), depth + 1, window, cx));
        } else {
            let (file_pane, is_current) = (pane.clone(), path == current);
            menu = menu.item(PopupMenuItem::new(name).checked(is_current).on_click(move |_, window, cx| open_from_menu(&file_pane, path.clone(), window, cx)));
        }
    }
    menu
}

/// `trailing` sits at the right end (the markdown Preview / Edit button). `symbols` follow the file name.
/// Clicking a folder lists its entries to open a file or go deeper.
pub fn breadcrumbs(path: &Path, root: &Path, symbols: &[String], trailing: Option<AnyElement>, pane: WeakEntity<EditorPane>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let root = &crumb_root(path, root);
    // Like Zed: the path from the project root, without the project's own name.
    let mut parts = path_parts(path, root);
    let file_index = parts.len().saturating_sub(1);
    let mut folder_dirs: Vec<PathBuf> = path.ancestors().skip(1).take(file_index).map(Path::to_path_buf).collect();
    folder_dirs.reverse();
    parts.extend(symbols.iter().cloned());
    let last = parts.len().saturating_sub(1);
    let mut bar = h_flex()
        .w_full()
        .h(px(32.))
        .flex_none()
        .px_3()
        .items_center()
        .overflow_hidden()
        .text_sm()
        .text_color(theme.muted_foreground);
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            let separator = if index > file_index { " \u{203a} " } else { "/" };
            bar = bar.child(div().flex_none().px(px(1.)).child(separator));
        }
        // Folders shrink first, so a long path never hides the file name or the button at the end.
        let part_box = match index {
            index if index == last => div().flex_none().text_color(theme.foreground),
            index if index >= file_index => div().flex_none(),
            _ => div().min_w_0().truncate(),
        };
        let folder_dir = folder_dirs.get(index).filter(|dir| index < file_index && dir.is_dir()).cloned();
        bar = match folder_dir {
            Some(dir) => {
                let (current, pane) = (path.to_path_buf(), pane.clone());
                let folder_button = Button::new(("crumb-folder", index)).ghost().xsmall().compact().label(part).dropdown_menu(move |menu, window, cx| folder_menu(ui::picker_menu(menu), dir.clone(), current.clone(), pane.clone(), 0, window, cx));
                bar.child(part_box.child(folder_button))
            }
            None => bar.child(part_box.child(part)),
        };
    }
    bar.child(div().flex_1()).children(trailing.map(|button| div().flex_none().child(button)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn parts_are_relative_to_the_root() {
        let parts = path_parts(Path::new("F:/proj/src/app/main.php"), Path::new("F:/proj"));
        assert_eq!(parts, vec!["src", "app", "main.php"]);
    }

    #[::core::prelude::v1::test]
    fn symbols_follow_indentation() {
        let text = "<?php\nclass Cart {\n    public function add($item) {\n        $x = 1;\n    }\n}\nfunction helper() {\n  return 1;\n}";
        assert_eq!(enclosing_symbols(text, 3), vec!["Cart", "add"]);
        assert_eq!(enclosing_symbols(text, 7), vec!["helper"]);
        assert!(enclosing_symbols(text, 0).is_empty());
        let allman = "if (x) {\n    // note\n    function clog($m)\n    {\n        $a = 1;\n    }\n}";
        assert_eq!(enclosing_symbols(allman, 4), vec!["clog"]);
    }

    #[::core::prelude::v1::test]
    fn file_outside_the_project_starts_at_its_own_folder() {
        let root = crumb_root(Path::new("Z:/no-git-here/site/page.php"), Path::new("F:/proj"));
        assert_eq!(root, PathBuf::from("Z:/no-git-here/site"));
        assert_eq!(crumb_root(Path::new("F:/proj/a/b.rs"), Path::new("F:/proj")), PathBuf::from("F:/proj"));
    }

    #[::core::prelude::v1::test]
    fn path_outside_root_keeps_all_parts() {
        let parts = path_parts(Path::new("F:/other/a.txt"), Path::new("F:/proj"));
        assert_eq!(parts.last().map(String::as_str), Some("a.txt"));
    }
}
