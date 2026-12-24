//! Atlas: the Brain tab's treemap. Each box is a folder or file sized by its lines and coloured by its
//! kind of file (or by today's agent activity). Big folders show their own contents inside them, one
//! level deep, so the shape of the project reads without clicking. A dot with a count marks agent
//! actions today, a warm outline marks the last two minutes, and every box tells more on hover.

use std::collections::HashMap;

use super::layout::{self, Child, Rect};
use super::palette;
use super::*;

/// Space between boxes.
const GAP: f32 = 2.;
/// Height of the name row on a folder that shows its contents.
const FOLDER_HEADER: f32 = 20.;
/// A folder box this big shows its own children inside it.
const NEST_WIDTH: f32 = 150.;
const NEST_HEIGHT: f32 = 96.;
/// Boxes drawn inside one folder box at most.
const INNER_BOXES: usize = 48;
pub(super) const LEGEND_HEIGHT: Pixels = px(30.);

/// What a box needs from the view to draw itself.
struct Lens<'a> {
    color_by: ColorBy,
    now: i64,
    selected: Option<&'a str>,
    purposes: HashMap<&'a str, &'a str>,
}

impl BrainView {
    fn set_color_by(&mut self, color_by: ColorBy, cx: &mut Context<Self>) {
        self.color_by = color_by;
        cx.notify();
    }

    pub(super) fn render_legend(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut row = h_flex().flex_none().h(LEGEND_HEIGHT).px_3().gap_3().items_center().border_b_1().border_color(theme.border).text_xs().overflow_hidden();
        match self.color_by {
            ColorBy::Kind => {
                let kinds = layout::kinds(&self.files, &self.folder);
                let total = kinds.iter().map(|(_, lines)| *lines).sum::<u64>().max(1);
                for (lang, lines) in kinds.iter().take(8) {
                    let share = (*lines as f64 * 100. / total as f64).round() as u32;
                    if share == 0 {
                        continue;
                    }
                    row = row.child(
                        h_flex()
                            .flex_none()
                            .gap_1()
                            .items_center()
                            .child(div().size(px(9.)).rounded(ui::kit::tokens::radius_xs()).bg(palette::kind_color(lang)))
                            .child(div().text_color(theme.foreground).child(palette::kind_label(lang)))
                            .child(div().text_color(theme.muted_foreground).child(format!("{share}%"))),
                    );
                }
            }
            ColorBy::Activity => {
                let mut scale = h_flex().flex_none().gap_0p5().items_center();
                for step in 0..5 {
                    let heat = step as f32 / 4.;
                    let fill = if step == 0 { theme.foreground.opacity(0.05) } else { theme.primary.opacity(0.10 + 0.45 * heat) };
                    scale = scale.child(div().w(px(16.)).h(px(9.)).rounded(ui::kit::tokens::radius_xs()).bg(fill));
                }
                row = row
                    .child(div().flex_none().text_color(theme.muted_foreground).child("Untouched"))
                    .child(scale)
                    .child(div().flex_none().text_color(theme.muted_foreground).child("Most read and edited today"));
            }
        }
        row.child(div().flex_1())
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .text_color(theme.muted_foreground)
                    .child(div().size(px(7.)).rounded_full().bg(theme.primary))
                    .child("agent actions today"),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .text_color(theme.muted_foreground)
                    .child(div().size(px(9.)).rounded(ui::kit::tokens::radius_xs()).border_1().border_color(theme.primary))
                    .child("last 2 min"),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_0p5()
                    .items_center()
                    .child(div().text_color(theme.muted_foreground).mr_1().child("Colour"))
                    .child(Button::new("brain-color-kind").ghost().small().label("Kind").selected(self.color_by == ColorBy::Kind).on_click(cx.listener(|this, _, _, cx| this.set_color_by(ColorBy::Kind, cx))))
                    .child(
                        Button::new("brain-color-activity")
                            .ghost()
                            .small()
                            .label("Activity")
                            .selected(self.color_by == ColorBy::Activity)
                            .on_click(cx.listener(|this, _, _, cx| this.set_color_by(ColorBy::Activity, cx))),
                    ),
            )
    }

    pub(super) fn render_map(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let children = layout::children(&self.files, &self.folder);
        let (width, height) = self.measured_area();
        let boxes = layout::squarify(&children.iter().map(Child::weight).collect::<Vec<_>>(), Rect { x: 0., y: 0., w: width, h: height });
        let lens = Lens {
            color_by: self.color_by,
            now: now_millis(),
            selected: self.selected.as_deref(),
            purposes: self.files.iter().filter(|file| !file.purpose.is_empty()).map(|file| (file.path.as_str(), file.purpose.as_str())).collect(),
        };
        let busiest = children.iter().map(Child::activity).max().unwrap_or(0).max(1);
        let tiles: Vec<AnyElement> = children
            .iter()
            .zip(boxes)
            .filter(|(_, rect)| rect.w >= 1. && rect.h >= 1.)
            .map(|(child, rect)| {
                let nest = child.folder && !child.rest && rect.w >= NEST_WIDTH && rect.h >= NEST_HEIGHT;
                if nest { self.render_folder_box(child, rect, busiest, &lens, cx) } else { self.render_box(child, rect, busiest, &lens, &self.folder, cx) }
            })
            .collect();
        let body = div().relative().flex_1().min_h_0().m_2().overflow_hidden().child(self.measure());
        if tiles.is_empty() {
            return body.child(v_flex().size_full().items_center().justify_center().child(div().text_xs().text_color(theme.muted_foreground).child("Nothing here yet."))).into_any_element();
        }
        body.children(tiles).into_any_element()
    }

    /// A folder big enough to show what is inside it: a name row, then its own treemap.
    fn render_folder_box(&self, child: &Child, rect: Rect, busiest: u32, lens: &Lens, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (w, h) = ((rect.w - GAP).max(1.), (rect.h - GAP).max(1.));
        let activity = child.activity();
        let heat = (activity as f32 / busiest as f32).sqrt();
        let (fill, accent) = box_colors(child, heat, lens.color_by, true, &theme);
        let inner_children = layout::cap(layout::children(&self.files, &child.path), INNER_BOXES);
        let inner_area = Rect { x: 3., y: FOLDER_HEADER, w: (w - 6.).max(1.), h: (h - FOLDER_HEADER - 3.).max(1.) };
        let inner_boxes = layout::squarify(&inner_children.iter().map(Child::weight).collect::<Vec<_>>(), inner_area);
        let inner_busiest = inner_children.iter().map(Child::activity).max().unwrap_or(0).max(1);
        let inner: Vec<AnyElement> = inner_children
            .iter()
            .zip(inner_boxes)
            .filter(|(_, rect)| rect.w >= 1. && rect.h >= 1.)
            .map(|(inner, rect)| self.render_box(inner, rect, inner_busiest, lens, &child.path, cx))
            .collect();
        let fresh = child.last_time > 0 && lens.now - child.last_time < JUST_NOW_MILLIS;
        let border = if fresh { theme.primary.opacity(0.85) } else { accent.opacity(0.45) };
        let detail = format!("{} \u{b7} {} lines", plural(child.files, "file"), thousands(child.lines));
        let path = child.path.clone();
        let tip = tooltip_text(child, lens);
        div()
            .id(SharedString::from(format!("brain-box:{}", child.path)))
            .absolute()
            .left(px(rect.x + GAP / 2.))
            .top(px(rect.y + GAP / 2.))
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(ui::kit::tokens::radius_md())
            .border_1()
            .border_color(border)
            .bg(fill)
            .cursor_pointer()
            .hover(|style| style.border_color(theme.primary.opacity(0.7)))
            .child(
                h_flex()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(FOLDER_HEADER))
                    .px_1p5()
                    .gap_1()
                    .items_center()
                    .min_w_0()
                    .child(ui::mirai_icon("folder").size(px(12.)).flex_none().text_color(accent))
                    .child(div().flex_none().max_w(px((w * 0.55).max(40.))).truncate().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(child.name.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(detail))
                    .when(activity > 0, |row| row.child(activity_badge(activity, true, &theme))),
            )
            .children(inner)
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.open_folder(path.clone(), cx)))
            .into_any_element()
    }

    /// One plain box: a file, a small folder, or the "smaller items" box. `parent` makes its id unique.
    fn render_box(&self, child: &Child, rect: Rect, busiest: u32, lens: &Lens, parent: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let activity = child.activity();
        let heat = (activity as f32 / busiest as f32).sqrt();
        let (fill, accent) = box_colors(child, heat, lens.color_by, false, &theme);
        let fresh = child.last_time > 0 && lens.now - child.last_time < JUST_NOW_MILLIS;
        let selected = !child.folder && lens.selected == Some(child.path.as_str());
        let border = if selected {
            theme.primary
        } else if fresh {
            theme.primary.opacity(0.85)
        } else {
            theme.border.opacity(0.7)
        };
        let (w, h) = ((rect.w - GAP).max(1.), (rect.h - GAP).max(1.));
        let show_name = w >= 40. && h >= 16.;
        let show_detail = w >= 70. && h >= 34.;
        let show_purpose = !child.folder && w >= 150. && h >= 54.;
        let detail = if child.rest || child.folder {
            format!("{} \u{b7} {} lines", plural(child.files, "file"), thousands(child.lines))
        } else {
            format!("{} \u{b7} {} lines", palette::kind_label(&child.lang), thousands(child.lines))
        };
        let purpose = lens.purposes.get(child.path.as_str()).map(|purpose| purpose.to_string()).filter(|_| show_purpose);
        let (path, folder, rest) = (child.path.clone(), child.folder, child.rest);
        let id = if rest { format!("brain-box-rest:{parent}") } else { format!("brain-box:{}", child.path) };
        let tip = tooltip_text(child, lens);
        let stripe = lens.color_by == ColorBy::Kind && !rest && w >= 8.;
        div()
            .id(SharedString::from(id))
            .absolute()
            .left(px(rect.x + GAP / 2.))
            .top(px(rect.y + GAP / 2.))
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(ui::kit::tokens::radius_md())
            .border_1()
            .border_color(border)
            .bg(fill)
            .when(stripe, |tile| tile.child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(accent.opacity(if folder { 0.55 } else { 0.9 }))))
            .when(!rest, |tile| tile.cursor_pointer().hover(|style| style.border_color(theme.primary.opacity(0.7))))
            .when(show_name, |tile| {
                tile.child(
                    v_flex()
                        .pl(px(if stripe { 7. } else { 5. }))
                        .pr_1()
                        .py_0p5()
                        .gap_0p5()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap_1()
                                .items_center()
                                .min_w_0()
                                .when(folder && w >= 70., |row| row.child(ui::mirai_icon("folder").size(px(12.)).flex_none().text_color(theme.muted_foreground)))
                                .child(div().min_w_0().truncate().text_xs().when(folder, |name| name.font_weight(FontWeight::SEMIBOLD)).text_color(theme.foreground).child(child.name.clone())),
                        )
                        .when(show_detail, |stack| stack.child(div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(detail)))
                        .when_some(purpose, |stack, purpose| stack.child(div().min_w_0().text_xs().line_clamp(2).text_color(theme.foreground.opacity(0.75)).child(purpose))),
                )
            })
            .when(activity > 0 && w >= 22. && h >= 14., |tile| tile.child(div().absolute().top(px(3.)).right(px(3.)).child(activity_badge(activity, w >= 64., &theme))))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            .when(!rest, |tile| {
                tile.on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if folder {
                        this.open_folder(path.clone(), cx);
                    } else {
                        this.select(path.clone(), cx);
                    }
                }))
            })
            .into_any_element()
    }
}

/// Fill and accent of a box: the kind's colour, faded, or today's heat.
fn box_colors(child: &Child, heat: f32, color_by: ColorBy, holds_boxes: bool, theme: &gpui_kit::component::Theme) -> (Hsla, Hsla) {
    if child.rest {
        return (theme.foreground.opacity(0.04), theme.muted_foreground);
    }
    match color_by {
        ColorBy::Kind => {
            let base = palette::kind_color(&child.lang);
            let strength = if holds_boxes {
                0.07
            } else if child.folder {
                0.16
            } else {
                0.24
            };
            (base.opacity(strength), base)
        }
        ColorBy::Activity if child.activity() > 0 => (theme.primary.opacity(if holds_boxes { 0.05 + 0.12 * heat } else { 0.10 + 0.45 * heat }), theme.primary),
        ColorBy::Activity => (theme.foreground.opacity(if holds_boxes { 0.025 } else { 0.045 }), theme.muted_foreground),
    }
}

/// A warm dot with today's count of agent actions.
fn activity_badge(activity: u32, with_count: bool, theme: &gpui_kit::component::Theme) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .gap_0p5()
        .items_center()
        .px_1()
        .rounded_full()
        .when(with_count, |badge| badge.bg(theme.background.opacity(0.85)))
        .child(div().size(px(6.)).rounded_full().bg(theme.primary))
        .when(with_count, |badge| badge.child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.primary).child(activity.to_string())))
}

fn tooltip_text(child: &Child, lens: &Lens) -> String {
    if child.rest {
        return format!("{} \u{b7} {} \u{b7} {} lines. Open a smaller folder to see them.", child.name, plural(child.files, "file"), thousands(child.lines));
    }
    let mut lines = vec![child.path.trim_end_matches('/').to_string()];
    if child.folder {
        lines.push(format!("Folder \u{b7} {} \u{b7} {} lines \u{b7} mostly {}", plural(child.files, "file"), thousands(child.lines), palette::kind_label(&child.lang)));
    } else {
        lines.push(format!("{} \u{b7} {} lines", palette::kind_label(&child.lang), thousands(child.lines)));
        if let Some(purpose) = lens.purposes.get(child.path.as_str()) {
            lines.push((*purpose).to_string());
        }
    }
    if child.activity() > 0 {
        let mut today = format!("Today: {} reads", child.reads);
        if child.rereads > 0 {
            today.push_str(&format!(", {} re-reads", child.rereads));
        }
        today.push_str(&format!(", {} edits", child.edits));
        if child.last_time > 0 {
            today.push_str(&format!(" \u{b7} last {}", age(lens.now - child.last_time)));
        }
        lines.push(today);
    } else {
        lines.push("No agent actions today".into());
    }
    lines.push(if child.folder { "Click to open".into() } else { "Click for its brain card".into() });
    lines.join("\n")
}
