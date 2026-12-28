use super::state::CompareRow;
use crate::database::prelude::*;
use crate::drawer::state_note;
use office::mysql_compare::{DiffKind, Difference};

pub(crate) fn kind_label(kind: DiffKind) -> &'static str {
    match kind {
        DiffKind::MissingTable => "Missing table",
        DiffKind::ExtraTable => "Extra table",
        DiffKind::MissingColumn => "Missing column",
        DiffKind::ExtraColumn => "Extra column",
        DiffKind::TypeDiffers => "Type differs",
        DiffKind::DefaultDiffers => "Default differs",
        DiffKind::NullDiffers => "Null differs",
        DiffKind::MissingIndex => "Missing index",
        DiffKind::IndexDiffers => "Index differs",
        DiffKind::CharsetDiffers => "Charset differs",
    }
}

fn subject(difference: &Difference) -> String {
    if difference.name.is_empty() { difference.table.clone() } else { format!("{}.{}", difference.table, difference.name) }
}

fn values_line(difference: &Difference) -> String {
    match (difference.reference.is_empty(), difference.this_db.is_empty()) {
        (true, true) => String::new(),
        _ => format!("reference: {} · this database: {}", difference.reference, difference.this_db),
    }
}

fn difference_row(position: usize, difference: &Difference, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    v_flex()
        .px_3()
        .py_2()
        .gap_0p5()
        .when(position > 0, |row| row.border_t_1().border_color(palette.line))
        .child(h_flex().gap_2().items_center().child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child(subject(difference))).child(settings_kit::status_badge(kind_label(difference.kind), settings_kit::Tone::Warn, cx)))
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).font_family(::theme::CODE_FONT).child(values_line(difference)))
}

impl MiraiWindow {
    /// The right side of the Compare tab: what differs in the picked database, and the SQL that would fix it.
    pub(crate) fn render_compare_details(&self, row: Option<&CompareRow>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let Some(row) = row else {
            return v_flex().flex_1().min_w_0().child(settings_kit::table(cx).child(state_note("database", "Pick a database in the list to see its differences.", None, cx)));
        };
        let heading = div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(format!("{} · {} differences", row.database, row.difference_count()));
        let body = match &row.outcome {
            Err(error) => settings_kit::table(cx).child(div().p_3().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.red).child(error.clone())),
            Ok(found) if found.is_empty() => settings_kit::table(cx).child(state_note("check-circle", "In sync with the reference.", None, cx)),
            Ok(found) => settings_kit::table(cx).children(found.iter().enumerate().map(|(position, difference)| difference_row(position, difference, cx))),
        };
        let fix = row.fix_sql.clone();
        let copied = fix.clone();
        let fix_block = (!fix.is_empty()).then(|| {
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .items_center()
                        .child(div().flex_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text_muted).child("Fix SQL (run it yourself on this local copy)"))
                        .child(Button::new("db-compare-copy-fix").ghost().icon(ui::mirai_icon("copy")).label("Copy fix SQL").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied.clone())))),
                )
                .child(div().id("db-compare-fix").max_h(px(240.)).overflow_y_scrollbar().p_2().rounded(ui::kit::tokens::radius_md()).bg(palette.recess).font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).child(fix))
        });
        v_flex().flex_1().min_w_0().gap_2().child(heading).child(body).children(fix_block)
    }
}
