//! Project ⋯ → Memory…: the two rules every session of this project receives, Global rules and Project
//! rules, each with its token count and an edit button.

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::brain;
use agent::project_memory::estimate_tokens;
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{MiraiWindow, short_folder_name};

const SHEET_WIDTH: Pixels = px(440.);

#[derive(Clone, Copy)]
enum Rules {
    Global,
    Project,
}

fn tokens_label(tokens: usize) -> String {
    if tokens >= 1000 { format!("{:.1}k", tokens as f32 / 1000.) } else { tokens.to_string() }
}

impl MiraiWindow {
    pub(crate) fn open_memory_sheet(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let projects = self.hub.read().projects.clone();
        let global_tokens = estimate_tokens(&brain::global_rules());
        let project_tokens = estimate_tokens(&brain::project_rules(&projects, Some(&folder), &folder));
        let view = cx.entity();
        window.open_sheet(cx, move |sheet, _, cx| fill_sheet(sheet, &folder, global_tokens, project_tokens, &view, cx));
    }

    fn edit_rules(&mut self, which: Rules, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        window.close_sheet(cx);
        crate::rules_view::open_rules_drawer_for(self, folder, matches!(which, Rules::Global), window, cx);
    }
}

fn rules_row(which: Rules, index: usize, name: &str, note: &str, tokens: usize, folder: &str, view: &Entity<MiraiWindow>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let view = view.clone();
    let folder = folder.to_string();
    let empty = tokens == 0;
    h_flex()
        .id(("memory-rules", index))
        .gap_3()
        .px_3p5()
        .py_2p5()
        .items_center()
        .when(index > 0, |row| row.border_t_1().border_color(::theme::palette(cx).line))
        .hover({
            let hover = ::theme::palette(cx).hover;
            move |row| row.bg(hover)
        })
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).truncate().child(name.to_string()))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).truncate().child(note.to_string())),
        )
        .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).when(empty, |text| text.opacity(0.7)).child(if empty { "empty".to_string() } else { format!("{} tok", tokens_label(tokens)) }))
        .child(ui::kit::shell::icon_button::small_icon_button(("memory-edit", index), "pencil", cx).tooltip("Edit").on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.edit_rules(which, folder.clone(), window, cx))
        }))
}

fn fill_sheet(sheet: Sheet, folder: &str, global_tokens: usize, project_tokens: usize, view: &Entity<MiraiWindow>, cx: &App) -> Sheet {
    let theme = cx.theme();
    let palette = ::theme::palette(cx);
    let rows = v_flex()
        .rounded(ui::kit::tokens::radius_xl())
        .border_1()
        .border_color(palette.line)
        .bg(palette.raised)
        .overflow_hidden()
        .child(rules_row(Rules::Global, 0, "Global rules", "Every thread, every project", global_tokens, folder, view, cx))
        .child(rules_row(Rules::Project, 1, "Project rules", "Every thread in this project", project_tokens, folder, view, cx));
    let note = div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Sent at the start of every session.");
    sheet.title(format!("Memory · {}", short_folder_name(folder))).size(SHEET_WIDTH).child(div().id("memory-sheet-body").size_full().overflow_y_scrollbar().child(v_flex().gap_3().child(rows).child(note)))
}

#[cfg(test)]
mod tests {
    use super::tokens_label;

    #[::core::prelude::v1::test]
    fn token_labels_read_well() {
        assert_eq!(tokens_label(950), "950");
        assert_eq!(tokens_label(6000), "6.0k");
    }
}
