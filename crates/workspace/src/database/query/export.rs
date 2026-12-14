use crate::database::prelude::*;

const EXPORT_CHUNK_ROWS: usize = 5000;

fn export_file_start(stem: &str) -> (std::path::PathBuf, String) {
    let name = format!("{stem}-{}.xlsx", chrono::Local::now().format("%Y%m%d-%H%M"));
    let downloads = paths::home_dir().join("Downloads");
    let start = if downloads.is_dir() { downloads } else { paths::home_dir() };
    (start, name)
}

impl MiraiWindow {
    /// Saves rows as an .xlsx file the user picks: ticked rows, this page, or every row from the server.
    pub(crate) fn export_result(&mut self, scope: ExportScope, cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let scope = if scope == ExportScope::Selected && result.all_selected { ExportScope::AllRows } else { scope };
        if scope == ExportScope::Selected && result.selected_on_page() == 0 {
            self.mysql.tool_output = "Tick at least one row to export.".into();
            return;
        }
        let stem = self.mysql.table.clone().unwrap_or_else(|| "query".into());
        let location = export_file_start(&stem);
        match scope {
            ExportScope::AllRows => self.export_all_rows(location, cx),
            _ => self.export_loaded_rows(scope, location, cx),
        }
    }

    fn export_loaded_rows(&mut self, scope: ExportScope, (start, name): (std::path::PathBuf, String), cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let (columns, rows) = result.export_data(scope);
        if columns.is_empty() {
            self.mysql.tool_output = "Pick at least one column to export.".into();
            return;
        }
        let picked = cx.prompt_for_new_path(&start, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(file))) = picked.await else { return };
            let count = rows.len();
            let task = cx.background_executor().spawn(async move { office::db_export::write_xlsx(&file, &columns, rows.into_iter()).map(|_| file) });
            let message = match task.await {
                Ok(file) => format!("Exported {count} rows to {}", file.display()),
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

    fn export_all_rows(&mut self, (start, name): (std::path::PathBuf, String), cx: &mut Context<Self>) {
        let Some(connection) = connection_by_id(&self.mysql.main.connection) else { return };
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let (database, sql) = (self.mysql.main.database.clone(), result.sql.clone());
        let column_indexes = result.visible.clone();
        let picked = cx.prompt_for_new_path(&start, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(file))) = picked.await else { return };
            this.update(cx, |this, cx| {
                this.mysql.tool_output = "Exporting every row from the server…".into();
                cx.notify();
            })
            .ok();
            let task = cx.background_executor().spawn(async move { office::db_export::export_all(&connection, &database, &sql, Some(&column_indexes), &file, EXPORT_CHUNK_ROWS, |_| {}).map(|rows| (rows, file)) });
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

    /// Puts the ticked rows (or the whole page) on the clipboard as tab-separated text.
    pub(crate) fn copy_result(&mut self, cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let scope = if result.selected_on_page() > 0 { ExportScope::Selected } else { ExportScope::Page };
        let (columns, rows) = result.export_data(scope);
        let mut lines = vec![columns.join("\t")];
        lines.extend(rows.iter().map(|row| row.join("\t")));
        cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
        self.mysql.tool_output = format!("Copied {} rows.", rows.len());
        cx.notify();
    }
}
