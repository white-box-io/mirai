use super::menu::first_line;
use crate::database::prelude::*;
use gpui_kit::component::dialog::{DialogClose, DialogFooter};
use office::db_templates::DbTemplate;
use ui::kit::shell::icon_button::small_icon_button;

fn manage_footer() -> DialogFooter {
    DialogFooter::new().child(DialogClose::new().child(crate::dialogs::quiet_button("templates-close", "Close")))
}

impl MiraiWindow {
    /// Lists every template with Edit and Delete. Both close this dialog; Delete opens it again.
    pub(crate) fn open_manage_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let templates = self.mysql.page.templates.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let palette = ::theme::palette(cx);
            let mut list = v_flex().gap_1().max_h(px(420.)).overflow_hidden();
            if templates.is_empty() {
                list = list.child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child("No templates yet."));
            }
            for template in &templates {
                list = list.child(manage_row(template, &view, cx));
            }
            dialog.title("Templates").w(px(480.)).child(list).footer(manage_footer())
        });
    }
}

fn manage_row(template: &DbTemplate, view: &Entity<MiraiWindow>, cx: &App) -> impl IntoElement {
    let muted = ::theme::palette(cx).text_muted;
    let (edit_view, delete_view) = (view.clone(), view.clone());
    let (edit_template, delete_id) = (template.clone(), template.id.clone());
    h_flex()
        .gap_2()
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(template.name.clone()))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).truncate().font_family(::theme::CODE_FONT).text_color(muted).child(first_line(&template.sql))),
        )
        .child(small_icon_button(SharedString::from(format!("template-edit-{}", template.id)), "file-text", cx).tooltip("Edit").on_click(move |_, window, cx| {
            window.close_dialog(cx);
            let template = edit_template.clone();
            edit_view.update(cx, |this, cx| this.open_template_dialog(Some(template.clone()), String::new(), window, cx));
        }))
        .child(small_icon_button(SharedString::from(format!("template-delete-{}", template.id)), "trash", cx).tooltip("Delete").on_click(move |_, window, cx| {
            window.close_dialog(cx);
            let id = delete_id.clone();
            delete_view.update(cx, |this, cx| {
                this.delete_template(&id, cx);
                this.open_manage_templates(window, cx);
            });
        }))
}

impl MiraiWindow {
    fn delete_template(&mut self, id: &str, cx: &mut Context<Self>) {
        let remaining: Vec<DbTemplate> = office::db_templates::load().into_iter().filter(|template| template.id != id).collect();
        if let Err(error) = office::db_templates::save(&remaining) {
            self.mysql.tool_output = format!("Could not delete the template: {error:#}");
        }
        self.reload_templates(cx);
    }
}
