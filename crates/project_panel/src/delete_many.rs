//! Delete for several selected rows: one confirm dialog, then each row goes to the Recycle Bin off the UI thread.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use std::path::PathBuf;

use crate::file_ops::move_to_recycle_bin;
use crate::tree::name_of;
use crate::{ProjectPanel, ProjectPanelEvent};

const LISTED_NAMES: usize = 5;

pub(crate) fn delete_prompt(names: &[String]) -> String {
    match names {
        [only] => format!("Delete {only}?"),
        _ => format!("Delete {} items?", names.len()),
    }
}

pub(crate) fn delete_listing(names: &[String]) -> String {
    let mut lines: Vec<String> = names.iter().take(LISTED_NAMES).cloned().collect();
    let hidden = names.len().saturating_sub(LISTED_NAMES);
    if hidden > 0 {
        lines.push(format!("and {hidden} more"));
    }
    lines.join("\n")
}

pub(crate) fn failure_notice(failed: &[String]) -> String {
    format!("Could not move to the Recycle Bin: {}", failed.join(", "))
}

fn trash_each(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().filter(|path| move_to_recycle_bin(path).is_err()).map(|path| name_of(path)).collect()
}

impl ProjectPanel {
    /// The selection when the row is selected, else the row alone. The project root is never deleted.
    pub(crate) fn delete_targets(&self, path: PathBuf) -> Vec<PathBuf> {
        if !self.is_row_selected(&path) {
            return vec![path];
        }
        self.selected_paths().into_iter().filter(|target| self.root.as_deref() != Some(target.as_path())).collect()
    }

    pub(crate) fn confirm_delete_many(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let names: Vec<String> = paths.iter().map(|path| name_of(path)).collect();
        let title = delete_prompt(&names);
        let listing = delete_listing(&names);
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let view = view.clone();
            let paths = paths.clone();
            dialog
                .title(title.clone())
                .child(
                    v_flex()
                        .gap_2()
                        .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(::theme::palette(cx).text_soft).child("The items move to the Recycle Bin."))
                        .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(::theme::palette(cx).text_soft).child(listing.clone())),
                )
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("delete-cancel").label("Cancel").ghost().h(px(28.))))
                        .child(DialogAction::new().child(Button::new("delete-ok").label("Delete items").danger().h(px(28.)))),
                )
                .on_ok(move |_, _, cx| {
                    view.update(cx, |panel, cx| panel.delete_many(paths.clone(), cx));
                    true
                })
        });
    }

    fn delete_many(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in &paths {
            cx.emit(ProjectPanelEvent::PathRemoved(path.clone()));
        }
        let removed = paths.clone();
        self.run_job(
            move || Ok(trash_each(&paths)),
            move |panel, failed: Vec<String>, cx| {
                panel.expanded.retain(|folder| !removed.iter().any(|gone| folder.starts_with(gone)));
                if panel.selected.as_ref().is_some_and(|selected| removed.iter().any(|gone| selected.starts_with(gone))) {
                    panel.selected = None;
                }
                panel.extra_selected.clear();
                panel.reload(cx);
                panel.refresh_git_status(cx);
                if failed.is_empty() {
                    panel.notice(format!("Moved {} items to the Recycle Bin", removed.len()), cx);
                } else {
                    panel.notice(failure_notice(&failed), cx);
                }
                cx.notify();
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{delete_listing, delete_prompt, failure_notice};

    fn names(count: usize) -> Vec<String> {
        (1..=count).map(|number| format!("file{number}.txt")).collect()
    }

    #[::core::prelude::v1::test]
    fn one_name_uses_single_wording() {
        assert_eq!(delete_prompt(&names(1)), "Delete file1.txt?");
    }

    #[::core::prelude::v1::test]
    fn three_names_show_count() {
        assert_eq!(delete_prompt(&names(3)), "Delete 3 items?");
    }

    #[::core::prelude::v1::test]
    fn three_names_list_all() {
        assert_eq!(delete_listing(&names(3)), "file1.txt\nfile2.txt\nfile3.txt");
    }

    #[::core::prelude::v1::test]
    fn eight_names_list_five_then_rest() {
        let listing = delete_listing(&names(8));
        assert!(listing.ends_with("file5.txt\nand 3 more"));
        assert!(!listing.contains("file6.txt"));
    }

    #[::core::prelude::v1::test]
    fn failure_names_are_on_one_line() {
        assert_eq!(failure_notice(&names(2)), "Could not move to the Recycle Bin: file1.txt, file2.txt");
    }
}
