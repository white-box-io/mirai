use crate::database::prelude::*;
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use office::db_templates::DbTemplate;

fn new_template_id() -> String {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0);
    format!("template-{stamp:x}")
}

fn dialog_footer() -> DialogFooter {
    DialogFooter::new()
        .child(DialogClose::new().child(crate::dialogs::quiet_button("template-cancel", "Cancel")))
        .child(DialogAction::new().child(crate::dialogs::dialog_button("template-save", "Save template").primary()))
}

/// A key is one digit 1–9, or empty for none.
fn parse_key(text: &str) -> Result<Option<u8>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u8>() {
        Ok(key) if (1..=9).contains(&key) => Ok(Some(key)),
        _ => Err("The key must be a digit from 1 to 9.".into()),
    }
}

/// Replaces the template with the same id, or adds it at the end; saves the file.
fn store_template(template: DbTemplate) -> anyhow::Result<()> {
    let mut all = office::db_templates::load();
    match all.iter_mut().find(|saved| saved.id == template.id) {
        Some(saved) => *saved = template,
        None => all.push(template),
    }
    office::db_templates::save(&all)
}

impl MiraiWindow {
    /// The "Save as template" dialog. `existing` edits that template; `sql` is the text to start from.
    pub(crate) fn open_template_dialog(&mut self, existing: Option<DbTemplate>, sql: String, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let name_text = existing.as_ref().map(|template| template.name.clone()).unwrap_or_default();
        let key_text = existing.as_ref().and_then(|template| template.key).map(|key| key.to_string()).unwrap_or_default();
        let sql_text = existing.as_ref().map(|template| template.sql.clone()).unwrap_or(sql);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name, e.g. Latest 100").default_value(name_text));
        let key = cx.new(|cx| InputState::new(window, cx).placeholder("Key 1-9 (optional)").default_value(key_text));
        let body = cx.new(|cx| TextareaState::new(window, cx).rows(8).placeholder("SELECT * FROM {table}").default_value(sql_text));
        let title = if existing.is_some() { "Edit template" } else { "Save as template" };
        window.open_dialog(cx, move |dialog, _, cx| {
            let (name, key, body, view, existing) = (name.clone(), key.clone(), body.clone(), view.clone(), existing.clone());
            let hint = "Placeholders: {table} {columns} {database} {selection}";
            dialog
                .title(title)
                .w(px(480.))
                .child(
                    v_flex()
                        .gap_2()
                        .child(Input::new(&name).h(px(28.)))
                        .child(Input::new(&key).h(px(28.)))
                        .child(Textarea::new(&body))
                        .child(crate::dialogs::body_text(hint, cx)),
                )
                .footer(dialog_footer())
                .on_ok(move |_, window, cx| {
                    let template_name = name.read(cx).value().trim().to_string();
                    let sql = body.read(cx).value().to_string();
                    let key_typed = key.read(cx).value().to_string();
                    let key_value = match parse_key(&key_typed) {
                        Ok(key_value) => key_value,
                        Err(message) => return fail_with(message, window, cx),
                    };
                    if template_name.is_empty() || sql.trim().is_empty() {
                        return fail_with("A template needs a name and some SQL.".into(), window, cx);
                    }
                    let template = DbTemplate {
                        id: existing.as_ref().map(|template| template.id.clone()).unwrap_or_else(new_template_id),
                        name: template_name,
                        sql,
                        key: key_value,
                        in_table_menu: existing.as_ref().map(|template| template.in_table_menu).unwrap_or(true),
                    };
                    match store_template(template) {
                        Ok(()) => {
                            view.update(cx, |this, cx| this.reload_templates(cx));
                            true
                        }
                        Err(error) => fail_with(format!("Could not save the template: {error:#}"), window, cx),
                    }
                })
        });
    }
}

/// Keeps the dialog open and shows the reason as a toast.
fn fail_with(message: String, window: &mut Window, cx: &mut App) -> bool {
    window.push_notification(message, cx);
    false
}
