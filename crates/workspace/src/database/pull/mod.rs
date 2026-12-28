pub(crate) mod format;
pub(crate) mod jobs;
mod panel;
mod run;

use crate::database::prelude::*;
use jobs::JobKind;

impl MiraiWindow {
    /// Queues a pull of the ticked tables (none ticked = the whole database) into the "Into" local database.
    pub(crate) fn start_pull_from_form(&mut self, cx: &mut Context<Self>) {
        let (Some(live), Some(local)) = (connection_by_id(&self.mysql.main.connection), connection_by_id(&self.mysql.other.connection)) else {
            self.mysql.tool_output = "Pick the live source and the local target first.".into();
            return;
        };
        if live.kind != MysqlKind::Live || local.kind != MysqlKind::Local {
            self.mysql.tool_output = "Pull goes from a Live connection into a Local one; Mirai never writes to live.".into();
            return;
        }
        let live_db = self.mysql.main.database.clone();
        if live_db.is_empty() {
            self.mysql.tool_output = "Pick the database to pull.".into();
            return;
        }
        let local_db = if self.mysql.other.database.is_empty() { live_db.clone() } else { self.mysql.other.database.clone() };
        let ticked: Vec<String> = self.mysql.picked.iter().cloned().collect();
        let tables = (!ticked.is_empty()).then_some(ticked);
        self.mysql.tool_output.clear();
        self.enqueue_job(JobKind::Pull { live, live_db, tables, local, local_db }, cx);
    }

    pub(crate) fn render_pulls_button(id: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(id).outline().icon(ui::mirai_icon("clock")).label("Pulls").on_click(cx.listener(|this, _, _, cx| this.open_pulls_drawer(cx)))
    }

    pub(crate) fn render_pull(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tables = self.mysql.main.tables.clone();
        let picked = self.mysql.picked.len();
        let label = if picked == 0 { "Pull whole database".to_string() } else { format!("Pull {picked} tables") };
        v_flex()
            .gap_3()
            .child(self.render_side_pickers(false, "From", cx))
            .child(self.render_side_pickers(true, "Into", cx))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child("From =a Live connection (read-only). Into = a Local connection; no database picked = same name as the source. No tables ticked = the whole database."))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Button::new("db-pull").primary().icon(ui::mirai_icon("download")).label(label).on_click(cx.listener(|this, _, _, cx| this.start_pull_from_form(cx))))
                    .child(Button::new("db-pull-import").outline().icon(ui::mirai_icon("upload")).label("Import .sql").on_click(cx.listener(|this, _, window, cx| this.open_import_dialog(window, cx))))
                    .child(Self::render_pulls_button("db-pull-history", cx)),
            )
            .child(self.render_table_list(&tables, true, cx))
            .child(self.render_jobs_panel(cx))
    }
}
