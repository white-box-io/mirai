//! Shared pieces of the Servers, Databases and MCP servers settings pages: quiet state lines (no dots), the
//! "used by" text, the remembered last test result, and the "Assign…" project picker dialog.

use gpui_kit::component::scroll::ScrollableElement as _;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::Value;

use crate::MiraiWindow;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Health {
    Connected,
    Untested,
    Failed,
}

static TEST_RESULTS: OnceLock<Mutex<HashMap<String, (bool, String)>>> = OnceLock::new();

fn results() -> &'static Mutex<HashMap<String, (bool, String)>> {
    TEST_RESULTS.get_or_init(Default::default)
}

pub(crate) fn remember_test(key: &str, ok: bool, message: &str) {
    if let Ok(mut map) = results().lock() {
        map.insert(key.to_string(), (ok, message.to_string()));
    }
}

pub(crate) fn forget_test(key: &str) {
    if let Ok(mut map) = results().lock() {
        map.remove(key);
    }
}

pub(crate) fn last_test(key: &str) -> Option<(bool, String)> {
    results().lock().ok().and_then(|map| map.get(key).cloned())
}

pub(crate) fn health_of(key: &str) -> Health {
    match last_test(key) {
        Some((true, _)) => Health::Connected,
        Some((false, _)) => Health::Failed,
        None => Health::Untested,
    }
}

/// "Used by A, B +2" or "Not used".
pub(crate) fn used_by_text(names: &[String]) -> String {
    match names.len() {
        0 => "Not used".into(),
        1..=2 => format!("Used by {}", names.join(", ")),
        count => format!("Used by {}, {} +{}", names[0], names[1], count - 2),
    }
}

pub(crate) fn same_folder(first: &str, second: &str) -> bool {
    let normal = |path: &str| path.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    normal(first) == normal(second)
}

pub(crate) fn plural_projects(count: usize) -> String {
    if count == 1 { "1 project".into() } else { format!("{count} projects") }
}

/// One project in the picker: folder, display name, ticked now, ticked before.
#[derive(Clone)]
pub(crate) struct AssignPick {
    pub folder: String,
    pub name: String,
    pub selected: bool,
    pub was_selected: bool,
}

struct AssignState {
    picks: Vec<AssignPick>,
}

type ApplyAssign = Rc<dyn Fn(&mut MiraiWindow, Vec<AssignPick>, &mut Context<MiraiWindow>)>;

impl MiraiWindow {
    /// (folder, name) of every known, non-archived project.
    pub(crate) fn project_choices(&self) -> Vec<(String, String)> {
        let list = self.hub.read().project_list();
        let text = |project: &Value, key: &str| project.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        list.get("projects")
            .and_then(Value::as_array)
            .map(|projects| {
                projects
                    .iter()
                    .filter(|project| !project.get("archived").and_then(Value::as_bool).unwrap_or(false))
                    .map(|project| (text(project, "folder"), text(project, "name")))
                    .filter(|(folder, _)| !folder.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Dialog with a checkbox per project. `linked_folders` are ticked at the start.
    pub(crate) fn open_assign_dialog(
        &mut self,
        title: String,
        linked_folders: Vec<String>,
        apply: impl Fn(&mut MiraiWindow, Vec<AssignPick>, &mut Context<MiraiWindow>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picks: Vec<AssignPick> = self
            .project_choices()
            .into_iter()
            .map(|(folder, name)| {
                let linked = linked_folders.iter().any(|linked| same_folder(linked, &folder));
                AssignPick { folder, name, selected: linked, was_selected: linked }
            })
            .collect();
        let state = cx.new(|_| AssignState { picks });
        let view = cx.entity();
        let apply: ApplyAssign = Rc::new(apply);
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let mut list = v_flex().id("assign-list").gap_1().max_h(px(320.)).overflow_y_scrollbar();
            let picks = state.read(cx).picks.clone();
            if picks.is_empty() {
                list = list.child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("No projects yet."));
            }
            for (index, pick) in picks.iter().enumerate() {
                let state = state.clone();
                list = list.child(
                    h_flex().gap_2().items_center().child(Checkbox::new(("assign-check", index)).checked(pick.selected).on_click(move |checked, window, cx| {
                        state.update(cx, |state, _| state.picks[index].selected = *checked);
                        window.refresh();
                    })).child(div().text_size(ui::kit::tokens::text_ui(cx)).min_w_0().truncate().child(pick.name.clone())),
                );
            }
            let (state, view, apply) = (state.clone(), view.clone(), apply.clone());
            dialog.title(title.clone()).child(list).footer(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(crate::dialogs::quiet_button("assign-cancel", "Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                    .child(crate::dialogs::dialog_button("assign-save", "Save").primary().on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        let picks = state.read(cx).picks.clone();
                        let apply = apply.clone();
                        view.update(cx, |this, cx| {
                            apply(this, picks, cx);
                            cx.notify();
                        });
                    })),
            )
        });
    }
}
