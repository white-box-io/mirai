use crate::database::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivityRange {
    All,
    Today,
    Yesterday,
    Week,
}

impl ActivityRange {
    pub(crate) fn includes(self, day: chrono::NaiveDate, today: chrono::NaiveDate) -> bool {
        let days_ago = (today - day).num_days();
        match self {
            ActivityRange::All => true,
            ActivityRange::Today => days_ago == 0,
            ActivityRange::Yesterday => days_ago == 1,
            ActivityRange::Week => days_ago < 7,
        }
    }
}

pub(crate) fn day_of(at: u64) -> chrono::NaiveDate {
    chrono::DateTime::from_timestamp(at as i64, 0).map(|moment| moment.with_timezone(&chrono::Local).date_naive()).unwrap_or_default()
}

pub(crate) fn day_label(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        _ => day.format("%a, %d %b %Y").to_string(),
    }
}

impl MiraiWindow {
    pub(crate) fn render_activity(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let range = self.mysql.activity_range;
        let oldest_first = self.mysql.activity_oldest_first;
        let today = chrono::Local::now().date_naive();
        let mut log: Vec<office::mysql::QueryLogEntry> = office::mysql::query_log().into_iter().filter(|entry| range.includes(day_of(entry.at), today)).collect();
        if oldest_first {
            log.reverse();
        }
        let mut toolbar = h_flex().gap_2().items_center();
        for (value, label) in [(ActivityRange::All, "All"), (ActivityRange::Today, "Today"), (ActivityRange::Yesterday, "Yesterday"), (ActivityRange::Week, "Last 7 days")] {
            toolbar = toolbar.child(settings_kit::filter_chip(SharedString::from(format!("db-range-{label}")), label.into(), None, range == value, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.mysql.activity_range = value;
                cx.notify();
            })));
        }
        toolbar = toolbar
            .child(div().flex_1())
            .child(Button::new("db-log-sort").ghost().icon(if oldest_first { ui::mirai_icon("arrow-up") } else { ui::mirai_icon("arrow-down") }).label(if oldest_first { "Oldest first" } else { "Newest first" }).on_click(cx.listener(|this, _, _, cx| {
                this.mysql.activity_oldest_first = !this.mysql.activity_oldest_first;
                cx.notify();
            })))
            .child(Button::new("db-log-clear").ghost().icon(ui::mirai_icon("trash")).label("Clear").on_click(cx.listener(|this, _, _, cx| {
                office::mysql::clear_query_log();
                this.mysql.expanded.clear();
                cx.notify();
            })));
        let mut table = settings_kit::table(cx);
        if log.is_empty() {
            table = table.child(crate::drawer::state_note("clock", "No queries here. Yours, Claude's and the workers' show as they run.", None, cx));
        }
        let mut last_day = None;
        for (position, entry) in log.iter().enumerate() {
            let day = day_of(entry.at);
            if last_day != Some(day) {
                last_day = Some(day);
                table = table.child(
                    div()
                        .px_3()
                        .py_1()
                        .when(position > 0, |row| row.border_t_1().border_color(palette.line))
                        .bg(palette.recess)
                        .text_size(ui::kit::tokens::text_ui_sm(cx))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_muted)
                        .child(day_label(day, today)),
                );
            }
            table = table.child(self.render_activity_entry(entry, cx));
        }
        v_flex().gap_2().child(toolbar).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("{} queries this session. Click one to see its result.", log.len()))).child(table)
    }

    pub(crate) fn render_activity_entry(&self, entry: &office::mysql::QueryLogEntry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let id = entry.id;
        let open = self.mysql.expanded.contains(&id);
        let (label, tone) = match &entry.error {
            Some(_) => ("Error".to_string(), settings_kit::Tone::Bad),
            None => (format!("{} rows", entry.rows), settings_kit::Tone::Good),
        };
        let time = chrono::DateTime::from_timestamp(entry.at as i64, 0).map(|moment| moment.with_timezone(&chrono::Local).format("%H:%M:%S").to_string()).unwrap_or_default();
        let sql = entry.sql.clone();
        v_flex()
            .border_t_1()
            .border_color(palette.line)
            .child(
                v_flex()
                    .id(SharedString::from(format!("db-log-{id}")))
                    .px_3()
                    .py_2()
                    .gap_1()
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.mysql.expanded.remove(&id) {
                            this.mysql.expanded.insert(id);
                        }
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .text_size(ui::kit::tokens::text_ui_sm(cx))
                            .child((if open { ui::mirai_icon("chevron-down") } else { ui::mirai_icon("chevron-right") }).xsmall().text_color(palette.text_muted))
                            .child(div().font_weight(FontWeight::MEDIUM).child(entry.source.clone()))
                            .child(div().text_color(palette.text_muted).child(format!("{} · {} · {time} · {} ms", entry.connection, entry.database, entry.millis)))
                            .when(entry.live, |row| row.child(settings_kit::status_badge("Live", settings_kit::Tone::Warn, cx)))
                            .child(div().flex_1())
                            .child(settings_kit::status_badge(label, tone, cx))
                            .child(Button::new(SharedString::from(format!("db-log-open-{id}"))).ghost().label("Open in Query").on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_query_tab(sql.clone(), false, window, cx);
                            }))),
                    )
                    .child(div().font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).when(!open, |text| text.truncate()).child(entry.sql.clone()))
                    .when_some(entry.error.clone(), |row, error| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.red).child(error))),
            )
            .when(open, |column| {
                column.child(div().px_3().pb_3().child(match &entry.preview {
                    Some(grid) if !grid.columns.is_empty() => {
                        let note = if entry.rows > grid.rows.len() { format!("First {} of {} rows. Open in Query for all.", grid.rows.len(), entry.rows) } else { String::new() };
                        v_flex().gap_1().child(render_grid(grid.clone(), cx)).when(!note.is_empty(), |column| column.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(note))).into_any_element()
                    }
                    Some(_) => div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Done. No rows returned.").into_any_element(),
                    None => div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("No result (the query failed).").into_any_element(),
                }))
            })
    }

}
