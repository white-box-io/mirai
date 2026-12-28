use super::state::{CompareFilter, CompareRow};
use crate::database::prelude::*;
use crate::database::pull::format::format_age;
use crate::drawer::state_note;
use ui::kit::shell::icon_button::small_icon_button;

const LIST_WIDTH: Pixels = px(340.);

fn local_connection_options() -> Vec<(String, String)> {
    office::mysql::load().into_iter().filter(|connection| connection.kind == MysqlKind::Local).map(|connection| (connection.id, connection.name)).collect()
}

fn row_summary(row: &CompareRow) -> (String, settings_kit::Tone) {
    if row.not_pulled() {
        return ("Not pulled".into(), settings_kit::Tone::Warn);
    }
    match &row.outcome {
        Err(_) => ("Error".into(), settings_kit::Tone::Bad),
        Ok(found) if found.is_empty() => ("In sync".into(), settings_kit::Tone::Good),
        Ok(found) => (format!("{} differences", found.len()), settings_kit::Tone::Warn),
    }
}

impl MiraiWindow {
    fn render_compare_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let compare = &self.mysql.tools.compare;
        let muted = ::theme::palette(cx).text_muted;
        let connection_name = compare.connection.as_ref().and_then(|id| office::mysql::load().into_iter().find(|connection| connection.id == *id)).map(|connection| connection.name).unwrap_or_else(|| "No local connection".into());
        let reference_options: Vec<(String, String)> = compare.databases.iter().map(|name| (name.clone(), name.clone())).collect();
        let reference_label = compare.reference.clone().unwrap_or_else(|| "Pick reference".into());
        let against_label = if compare.picked.is_empty() { "Picked".to_string() } else { format!("Picked ({})", compare.picked.len()) };
        let running = compare.running;
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(div().w(px(72.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Local"))
                    .child(picker("db-compare-connection", connection_name, local_connection_options(), |this, id, cx| this.pick_compare_connection(id, cx), view.clone()))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Reference"))
                    .child(picker("db-compare-reference", reference_label, reference_options, |this, name, cx| this.pick_compare_reference(name, cx), view)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(div().w(px(72.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("Against"))
                    .child(settings_kit::filter_chip("db-compare-all-local", "All local databases".into(), None, compare.all_local, cx).on_click(cx.listener(|this, _, _, cx| {
                        this.mysql.tools.compare.all_local = true;
                        cx.notify();
                    })))
                    .child(settings_kit::filter_chip("db-compare-picked", against_label, None, !compare.all_local, cx).on_click(cx.listener(|this, _, _, cx| {
                        this.mysql.tools.compare.all_local = false;
                        cx.notify();
                    })))
                    .child(div().w(px(220.)).child(Input::new(&compare.find)))
                    .child(Button::new("db-compare-run").primary().icon(ui::mirai_icon("compare")).label("Run compare").disabled(running).on_click(cx.listener(|this, _, _, cx| this.run_compare_many(cx))))
                    .child(Self::render_pulls_button("db-compare-pulls", cx)),
            )
    }

    fn render_compare_chips(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let compare = &self.mysql.tools.compare;
        let chips = [(CompareFilter::All, "All"), (CompareFilter::InSync, "In sync"), (CompareFilter::OutOfSync, "Out of sync"), (CompareFilter::NotPulled, "Not pulled")];
        h_flex().gap_2().flex_wrap().children(chips.into_iter().map(|(filter, label)| {
            settings_kit::filter_chip(SharedString::from(format!("db-compare-chip-{label}")), label.into(), Some(compare.count_for(filter)), compare.filter == filter, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.mysql.tools.compare.filter = filter;
                cx.notify();
            }))
        }))
    }

    fn render_compare_row(&self, row: &CompareRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let name = row.database.clone();
        let pull_name = name.clone();
        let selected = self.mysql.tools.compare.selected.as_deref() == Some(row.database.as_str());
        let (summary, tone) = row_summary(row);
        let age = row.age_seconds.map(format_age).unwrap_or_else(|| "no local copy".into());
        h_flex()
            .id(SharedString::from(format!("db-compare-row-{name}")))
            .px_3()
            .py_1p5()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .border_t_1()
            .border_color(palette.line)
            .when(selected, |line| line.bg(palette.active))
            .hover(|style| style.bg(palette.hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mysql.tools.compare.selected = Some(name.clone());
                cx.notify();
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(row.database.clone()))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).truncate().child(format!("copy {age}"))),
            )
            .child(settings_kit::status_badge(summary, tone, cx))
            .child(small_icon_button(SharedString::from(format!("db-compare-pull-{pull_name}")), "download", cx).tooltip("Pull from live").on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pull_compare_database(pull_name.clone(), cx);
            })))
    }

    /// Before a run, in "Picked" mode: every local database with a checkbox.
    fn render_pickable_database(&self, name: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let picked = self.mysql.tools.compare.picked.contains(name);
        let database = name.to_string();
        h_flex()
            .px_3()
            .py_1p5()
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(palette.line)
            .child(Checkbox::new(SharedString::from(format!("db-compare-pick-{name}"))).checked(picked).on_click(cx.listener(move |this, _, _, cx| {
                let compare = &mut this.mysql.tools.compare;
                if !compare.picked.remove(&database) {
                    compare.picked.insert(database.clone());
                }
                cx.notify();
            })))
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(name.to_string()))
    }

    fn render_compare_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let compare = &self.mysql.tools.compare;
        let find = compare.find.read(cx).value().to_lowercase();
        let named = |name: &str| find.is_empty() || name.to_lowercase().contains(&find);
        let mut list = settings_kit::table(cx);
        if compare.running {
            let (done, total, name) = compare.progress.lock().map(|slot| slot.clone()).unwrap_or_default();
            let text = format!("Comparing {} of {total}  {name}", (done + 1).min(total.max(1)));
            return list.child(crate::drawer::loading_note(text, cx));
        }
        if !compare.rows.is_empty() {
            let shown: Vec<&CompareRow> = compare.rows.iter().filter(|row| row.matches(compare.filter) && named(&row.database)).collect();
            if shown.is_empty() {
                return list.child(state_note("search", "No database matches this filter.", None, cx));
            }
            for row in shown {
                list = list.child(self.render_compare_row(row, cx));
            }
            return list;
        }
        let candidates: Vec<&String> = compare.databases.iter().filter(|name| Some(name.as_str()) != compare.reference.as_deref() && named(name)).collect();
        if compare.loading_databases {
            return list.child(crate::drawer::loading_note("Loading local databases…", cx));
        }
        if candidates.is_empty() {
            return list.child(state_note("database", "No local databases here yet. Pull one, or import a .sql file.", None, cx));
        }
        if compare.all_local {
            return list.child(state_note("database", format!("{} local databases. Pick a reference, then Run compare.", candidates.len()), None, cx));
        }
        for name in candidates {
            list = list.child(self.render_pickable_database(name, cx));
        }
        list
    }

    fn render_compare_note_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let missing = self.mysql.tools.compare.rows.iter().filter(|row| row.not_pulled()).count();
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .items_center()
            .rounded(ui::kit::tokens::radius_2xl())
            .border_1()
            .border_color(palette.line)
            .bg(palette.raised)
            .child(ui::mirai_icon("info").small().text_color(palette.text_muted))
            .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Compare reads local copies only. Live is never touched."))
            .child(Button::new("db-compare-import").outline().icon(ui::mirai_icon("upload")).label("Import .sql").on_click(cx.listener(|this, _, window, cx| this.open_import_dialog(window, cx))))
            .when(missing > 0, |bar| bar.child(Button::new("db-compare-pull-missing").outline().icon(ui::mirai_icon("download")).label(format!("Pull {missing} missing")).on_click(cx.listener(|this, _, _, cx| this.pull_missing_databases(cx)))))
    }

    pub(crate) fn render_compare(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.ensure_compare_ready(cx);
        let error = self.mysql.tools.compare.error.clone();
        let retry = error.is_some();
        let details = self.render_compare_details(self.mysql.tools.compare.selected_row(), cx);
        v_flex()
            .gap_3()
            .child(self.render_compare_note_bar(cx))
            .child(self.render_compare_toolbar(cx))
            .when_some(error, |column, message| {
                column.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .text_size(ui::kit::tokens::text_ui_sm(cx))
                        .text_color(::theme::palette(cx).red)
                        .child(div().flex_1().child(message))
                        .when(retry, |line| line.child(Button::new("db-compare-retry").outline().label("Retry").on_click(cx.listener(|this, _, _, cx| {
                            this.mysql.tools.compare.error = None;
                            this.mysql.tools.compare.databases_loaded = false;
                            cx.notify();
                        })))),
                )
            })
            .child(self.render_compare_chips(cx))
            .child(h_flex().gap_4().items_start().child(div().w(LIST_WIDTH).flex_none().child(self.render_compare_list(cx))).child(details))
    }
}
