//! Page keys: Ctrl+P focuses the table search; 1-9 run the template with that key for the selected table.

use crate::database::prelude::*;

pub(crate) const PAGE_CONTEXT: &str = "DatabasePage";
const NOT_TYPING_CONTEXT: &str = "DatabasePage && !Input";

actions!(mirai, [FocusTableSearch, RunTemplate1, RunTemplate2, RunTemplate3, RunTemplate4, RunTemplate5, RunTemplate6, RunTemplate7, RunTemplate8, RunTemplate9]);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

pub(crate) fn default_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-p", FocusTableSearch, Some(PAGE_CONTEXT)),
        KeyBinding::new("1", RunTemplate1, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("2", RunTemplate2, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("3", RunTemplate3, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("4", RunTemplate4, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("5", RunTemplate5, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("6", RunTemplate6, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("7", RunTemplate7, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("8", RunTemplate8, Some(NOT_TYPING_CONTEXT)),
        KeyBinding::new("9", RunTemplate9, Some(NOT_TYPING_CONTEXT)),
    ]
}

/// Adds the page's key actions to its root element.
pub(crate) fn with_page_actions(page: Stateful<Div>, cx: &mut Context<MiraiWindow>) -> Stateful<Div> {
    page.on_action(cx.listener(|this, _: &FocusTableSearch, window, cx| this.mysql.table_search.update(cx, |search, cx| search.focus(window, cx))))
        .on_action(cx.listener(|this, _: &RunTemplate1, window, cx| this.run_template_key(1, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate2, window, cx| this.run_template_key(2, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate3, window, cx| this.run_template_key(3, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate4, window, cx| this.run_template_key(4, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate5, window, cx| this.run_template_key(5, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate6, window, cx| this.run_template_key(6, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate7, window, cx| this.run_template_key(7, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate8, window, cx| this.run_template_key(8, window, cx)))
        .on_action(cx.listener(|this, _: &RunTemplate9, window, cx| this.run_template_key(9, window, cx)))
}

impl MiraiWindow {
    fn run_template_key(&mut self, key: u8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(table) = self.mysql.table.clone() else { return };
        let Some(template) = self.mysql.page.templates.iter().find(|template| template.key == Some(key)).cloned() else { return };
        self.open_template_query(template, table, window, cx);
    }
}
