use crate::database::prelude::*;
use crate::database::templates::menu::template_row;
use office::db_templates::DbTemplate;

const EXPORT_CHUNK_ROWS: usize = 5000;

/// The table right-click menu: templates first, then Open data, Copy name, Pin, Export, Manage templates.
pub(crate) fn table_menu(menu: PopupMenu, view: &Entity<MiraiWindow>, table: &str, pinned: bool, templates: &[DbTemplate]) -> PopupMenu {
    let mut menu = menu;
    for template in templates.iter().filter(|template| template.in_table_menu) {
        let (view, template, table) = (view.clone(), template.clone(), table.to_string());
        menu = menu.item(template_row(&template.clone(), move |window, cx| {
            let (template, table) = (template.clone(), table.clone());
            view.update(cx, |this, cx| this.open_template_query(template, table, window, cx));
        }));
    }
    let (open_view, pin_view, export_view, manage_view) = (view.clone(), view.clone(), view.clone(), view.clone());
    let (open_table, copy_table, pin_table, export_table) = (table.to_string(), table.to_string(), table.to_string(), table.to_string());
    menu.separator()
        .item(PopupMenuItem::new("Open data").on_click(move |_, window, cx| open_view.update(cx, |this, cx| this.open_table_tab(open_table.clone(), window, cx))))
        .item(PopupMenuItem::new("Copy name").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_table.clone()))))
        .item(PopupMenuItem::new(if pinned { "Unpin table" } else { "Pin table" }).on_click(move |_, _, cx| pin_view.update(cx, |this, cx| this.toggle_pin(&pin_table, cx))))
        .item(PopupMenuItem::new("Export to xlsx").on_click(move |_, _, cx| export_view.update(cx, |this, cx| this.export_table(export_table.clone(), cx))))
        .separator()
        .item(PopupMenuItem::new("Manage templates…").on_click(move |_, window, cx| manage_view.update(cx, |this, cx| this.open_manage_templates(window, cx))))
}

impl MiraiWindow {
    /// Streams every row of one table into an .xlsx file the user picks. Live stays read-only (SELECT only).
    pub(crate) fn export_table(&mut self, table: String, cx: &mut Context<Self>) {
        let Some(connection) = connection_by_id(&self.mysql.main.connection) else { return };
        let database = self.mysql.main.database.clone();
        let name = format!("{table}-{}.xlsx", chrono::Local::now().format("%Y%m%d-%H%M"));
        let downloads = paths::home_dir().join("Downloads");
        let start = if downloads.is_dir() { downloads } else { paths::home_dir() };
        let picked = cx.prompt_for_new_path(&start, Some(&name));
        let sql = format!("SELECT * FROM `{}`", table.replace('`', "``"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(file))) = picked.await else { return };
            this.update(cx, |this, cx| {
                this.mysql.tool_output = format!("Exporting {table}…");
                cx.notify();
            })
            .ok();
            let task = cx.background_executor().spawn(async move { office::db_export::export_all(&connection, &database, &sql, None, &file, EXPORT_CHUNK_ROWS, |_| {}).map(|rows| (rows, file)) });
            let message = match task.await {
                Ok((rows, file)) => format!("Exported {rows} rows to {}", file.display()),
                Err(error) => format!("Export failed: {error:#}"),
            };
            this.update(cx, |this, cx| {
                this.mysql.tool_output = message;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
