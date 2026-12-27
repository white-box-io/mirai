//! Settings → Projects → Checks: commands that run on this computer after an agent turn that changed files.
//! The logic (selection, running, fix rounds) lives in `office::checks` and `hub::project_checks`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use office::ProjectLink;
use office::checks::{CheckCommand, CheckTrigger};
use ui::kit::settings::{LineTone, settings_card, settings_line, settings_list_row};

use super::templates::{field, tick_row};
use super::{ProjectRow, group_box, page_row, page_section};
use crate::dialogs::{dialog_button, quiet_button};
use crate::settings_kit::CONTROL_HEIGHT;
use crate::{MiraiWindow, NoticeExt as _, short_folder_name};

fn trigger_text(check: &CheckCommand) -> String {
    match &check.on {
        CheckTrigger::OnChanged { glob } => format!("When a changed file matches {glob}"),
        CheckTrigger::Always => "After every turn that changed files".to_string(),
    }
}

fn blank_check() -> CheckCommand {
    CheckCommand { name: String::new(), command: String::new(), on: CheckTrigger::OnChanged { glob: "**/*".into() }, enabled: true }
}

impl MiraiWindow {
    fn checks_base_link(&self, row: &ProjectRow) -> ProjectLink {
        let saved = self.project_filters.data.as_ref().and_then(|data| data.link.clone());
        saved.unwrap_or_else(|| ProjectLink { local_root: row.folder.clone(), name: short_folder_name(&row.folder), auto_backup: true, ..Default::default() })
    }

    /// Saves the link with `change` applied (and the remote inputs the page already shows).
    fn save_project_checks(&mut self, base: &ProjectLink, change: impl FnOnce(&mut ProjectLink), cx: &mut Context<Self>) {
        let mut link = self.project_filters.typed_link(base, cx);
        change(&mut link);
        self.save_project_link(link, cx);
    }

    pub(super) fn render_project_checks(&self, row: &ProjectRow, cx: &mut Context<Self>) -> Div {
        let saved_link = self.checks_base_link(row);
        let using_defaults = saved_link.checks.is_empty();
        // Defaults are shown as the list; the first change saves the whole list to the project.
        let link = ProjectLink { checks: office::checks::effective_checks(&saved_link.checks), ..saved_link };
        let globally_on = agent::context_prefs::project_checks_enabled();
        let project_note = if globally_on { "Runs after a turn that changed files." } else { "Checks are switched off for every project (Settings → Models & defaults → Context)." };
        let switch_link = link.clone();
        let project_switch = Switch::new("project-checks-on").checked(!link.checks_off).on_click(cx.listener(move |this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let off = !*on;
            this.save_project_checks(&switch_link, |link| link.checks_off = off, cx);
        }));
        let switch_card = group_box(cx).child(page_row("Run checks for this project", project_note, project_switch, true, cx));

        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, check) in link.checks.iter().enumerate() {
            let (toggle_link, edit_link, delete_link) = (link.clone(), link.clone(), link.clone());
            let toggle = Switch::new(("check-on", index)).checked(check.enabled).on_click(cx.listener(move |this, on: &bool, _, cx| {
                agent::sounds::play(agent::sounds::Sound::Toggle);
                let enabled = *on;
                this.save_project_checks(&toggle_link, |link| link.checks[index].enabled = enabled, cx);
            }));
            let edit = Button::new(("check-edit", index)).outline().h(CONTROL_HEIGHT).label("Edit")
                .on_click(cx.listener(move |this, _, window, cx| this.open_check_editor(edit_link.clone(), Some(index), window, cx)));
            let delete = Button::new(("check-delete", index)).ghost().h(CONTROL_HEIGHT).text_color(cx.theme().danger).label("Delete").on_click(cx.listener(move |this, _, _, cx| {
                this.save_project_checks(&delete_link, |link| { link.checks.remove(index); }, cx);
            }));
            let title = if check.enabled { check.name.clone() } else { format!("{} · off", check.name) };
            let lines = vec![settings_line(check.command.clone(), LineTone::Muted, cx), settings_line(trigger_text(check), LineTone::Muted, cx)];
            rows.push(settings_list_row(None, title, lines, h_flex().gap_2().items_center().child(toggle).child(edit).child(delete), cx).into_any_element());
        }

        let preset_view = cx.entity();
        let preset_link = link.clone();
        let preset_picker = Button::new("check-add-preset").outline().h(CONTROL_HEIGHT).label("Add preset").dropdown_caret(true).dropdown_menu(move |menu, _, _| {
            let missing: Vec<CheckCommand> = office::checks::presets().into_iter().filter(|preset| !preset_link.checks.iter().any(|check| check.name == preset.name)).collect();
            let mut menu = menu;
            if missing.is_empty() {
                menu = menu.label("All presets are added");
            }
            for preset in missing {
                let (view, base) = (preset_view.clone(), preset_link.clone());
                let label = preset.name.clone();
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| this.save_project_checks(&base, |link| link.checks.push(preset.clone()), cx));
                }));
            }
            ui::picker_menu(menu)
        });
        let new_link = link.clone();
        let new_check = Button::new("check-new").ghost().h(CONTROL_HEIGHT).label("New").icon(ui::mirai_icon("plus")).on_click(cx.listener(move |this, _, window, cx| this.open_check_editor(new_link.clone(), None, window, cx)));
        let actions = h_flex().gap_2().child(new_check).child(preset_picker).into_any_element();
        let (title, intro) = if using_defaults {
            ("Default checks", "This project has no checks of its own, so these run. Change anything here to save them to the project. A check is skipped when its tool (php, node) is not installed. ")
        } else {
            ("Checks", "")
        };
        let description = format!("{intro}Each check runs in the project folder on this computer, never on a server. {{file}} in a command runs it once per changed file; builtin:json parses changed JSON files itself. A failing check is sent back to the thread.");
        let list = page_section(title, &description, Some(actions), settings_card(rows, cx), cx);
        v_flex().gap_5().child(page_section("Project", "", None, switch_card, cx)).child(list)
    }

    fn open_check_editor(&mut self, base: ProjectLink, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let seed = index.and_then(|position| base.checks.get(position).cloned()).unwrap_or_else(blank_check);
        let (always, glob) = match &seed.on {
            CheckTrigger::Always => (true, String::new()),
            CheckTrigger::OnChanged { glob } => (false, glob.clone()),
        };
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Name, like php lint").default_value(seed.name.clone()));
        let command_input = cx.new(|cx| InputState::new(window, cx).placeholder("Command, like php -l \"{file}\"").default_value(seed.command.clone()));
        let glob_input = cx.new(|cx| InputState::new(window, cx).placeholder("Files, like **/*.php").default_value(glob));
        let always_state = cx.new(|_| always);
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let always = *always_state.read(cx);
            let toggle_state = always_state.clone();
            let always_row = tick_row("check-always", always, "Run after every turn that changed files".into(), move |checked, cx| toggle_state.update(cx, |value, _| *value = checked));
            let mut form = v_flex().gap_3().child(field("Name", Input::new(&name_input).h(CONTROL_HEIGHT), cx)).child(field("Command", Input::new(&command_input).h(CONTROL_HEIGHT), cx)).child(always_row);
            if !always {
                form = form.child(field("Run when a changed file matches", Input::new(&glob_input).h(CONTROL_HEIGHT), cx));
            }
            let (save_view, save_base, save_always, seed) = (view.clone(), base.clone(), always_state.clone(), seed.clone());
            let inputs = (name_input.clone(), command_input.clone(), glob_input.clone());
            let footer = h_flex()
                .gap_2()
                .justify_end()
                .child(quiet_button("check-editor-cancel", "Cancel").on_click(|_, window, cx| window.close_dialog(cx)))
                .child(dialog_button("check-editor-save", "Save").primary().on_click(move |_, window, cx| {
                    let (name_input, command_input, glob_input) = &inputs;
                    let name = name_input.read(cx).value().trim().to_string();
                    let command = command_input.read(cx).value().trim().to_string();
                    let glob = glob_input.read(cx).value().trim().to_string();
                    let on_every_turn = *save_always.read(cx);
                    let problem = if name.is_empty() || command.is_empty() {
                        Some("Give the check a name and a command.")
                    } else if !on_every_turn && !glob.is_empty() && !office::checks::glob_is_valid(&glob) {
                        Some("That file pattern is not valid.")
                    } else {
                        None
                    };
                    if let Some(problem) = problem {
                        save_view.update(cx, |this, _| this.hub.read_notice(problem.into()));
                        return;
                    }
                    let on = if on_every_turn { CheckTrigger::Always } else { CheckTrigger::OnChanged { glob: if glob.is_empty() { "**/*".into() } else { glob } } };
                    let check = CheckCommand { name, command, on, enabled: seed.enabled };
                    save_view.update(cx, |this, cx| {
                        this.save_project_checks(
                            &save_base,
                            |link| match index {
                                Some(position) if position < link.checks.len() => link.checks[position] = check,
                                _ => link.checks.push(check),
                            },
                            cx,
                        )
                    });
                    window.close_dialog(cx);
                }));
            dialog.title(if index.is_some() { "Edit check" } else { "New check" }).w(px(480.)).child(form).footer(footer)
        });
    }
}
