//! The panes beside the graph: branches, remotes, tags and stashes, and the chosen commit's details.

use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::data::{self, RefKind};
use super::paint::avatar;
use super::{GitGraph, WIP, short_hash};
use crate::changes_view::{line_counts_label, split_path};
use crate::panel_pieces::{group_label, list_row, loading_note, meta_text, state_note};

const LEFT_WIDTH: Pixels = px(230.);
const RIGHT_WIDTH: Pixels = px(340.);
const REF_ROW_HEIGHT: Pixels = px(26.);

fn section_title(title: &'static str, count: usize, cx: &App) -> Div {
    group_label(title, cx).gap(px(6.)).child(meta_text(count.to_string(), cx))
}

impl GitGraph {
    pub(super) fn render_refs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let mut list = v_flex().id("git-graph-refs").flex_1().min_h_0().overflow_y_scroll().px(px(6.)).pb_2();
        if let Some(data) = &self.data {
            let groups: [(&'static str, &[RefKind]); 3] = [("Branches", &[RefKind::Head, RefKind::Local]), ("Remotes", &[RefKind::Remote]), ("Tags", &[RefKind::Tag])];
            for (title, kinds) in groups {
                let entries: Vec<_> = data.refs.iter().filter(|entry| kinds.contains(&entry.kind)).collect();
                if entries.is_empty() {
                    continue;
                }
                list = list.child(section_title(title, entries.len(), cx));
                for (index, entry) in entries.into_iter().enumerate() {
                    let hash = entry.hash.clone();
                    let current = entry.kind == RefKind::Head;
                    let selected = self.selected.as_deref() == Some(entry.hash.as_str());
                    let ahead = (entry.ahead > 0).then(|| meta_text(format!("\u{2191}{}", entry.ahead), cx));
                    let behind = (entry.behind > 0).then(|| meta_text(format!("\u{2193}{}", entry.behind), cx));
                    let gone = entry.gone.then(|| meta_text("gone", cx));
                    list = list.child(
                        list_row(SharedString::from(format!("git-ref-{title}-{index}")), selected, cx)
                            .h(REF_ROW_HEIGHT)
                            .child(ui::mirai_icon(if entry.kind == RefKind::Tag { "commit" } else { "branch" }).size(px(14.)).text_color(if current { palette.text } else { palette.text_muted }))
                            .child(div().flex_1().min_w_0().truncate().when(current, |name| name.font_weight(FontWeight::MEDIUM)).child(entry.name.clone()))
                            .children(ahead)
                            .children(behind)
                            .children(gone)
                            .on_click(cx.listener(move |this, _, _, cx| this.jump_to(hash.clone(), cx))),
                    );
                }
            }
            if !data.stashes.is_empty() {
                list = list.child(section_title("Stashes", data.stashes.len(), cx));
                for (index, stash) in data.stashes.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("git-stash", index))
                            .h(REF_ROW_HEIGHT)
                            .flex_none()
                            .px(px(8.))
                            .gap_2()
                            .items_center()
                            .text_size(ui::kit::tokens::text_ui(cx))
                            .child(meta_text(stash.name.clone(), cx))
                            .child(div().flex_1().min_w_0().truncate().text_color(palette.text_soft).child(stash.summary.clone())),
                    );
                }
            }
        }
        v_flex().flex_none().w(LEFT_WIDTH).h_full().border_r_1().border_color(palette.line).bg(palette.panel).child(list)
    }

    pub(super) fn render_detail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let pane = v_flex().flex_none().w(RIGHT_WIDTH).h_full().border_l_1().border_color(palette.line).bg(palette.panel);
        if self.selected.as_deref() == Some(WIP) {
            let changed = self.data.as_ref().map_or(0, |data| data.changed);
            let line = format!("{changed} uncommitted file{}. Open Source control to stage and commit.", if changed == 1 { "" } else { "s" });
            return pane.child(state_note("diff", line, None, cx)).into_any_element();
        }
        if self.detail_loading {
            return pane.child(loading_note("Reading the commit…", cx)).into_any_element();
        }
        let Some(detail) = self.detail.clone() else {
            return pane.child(state_note("commit", "Pick a commit to see its details and files.", None, cx)).into_any_element();
        };
        let (summary, body) = match detail.message.split_once('\n') {
            Some((summary, body)) => (summary.trim().to_string(), body.trim().to_string()),
            None => (detail.message.clone(), String::new()),
        };
        let now = data::now_seconds();
        let files: Vec<AnyElement> = detail
            .files
            .iter()
            .enumerate()
            .map(|(index, (path, counts))| {
                let (name, folder) = split_path(path);
                let (hash, path) = (detail.hash.clone(), path.clone());
                list_row(("git-graph-file", index), false, cx)
                    .child(ui::mirai_icon("diff").small().text_color(palette.text_muted))
                    .child(div().flex_none().max_w_3_5().truncate().child(name.to_string()))
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(folder.to_string()))
                    .child(line_counts_label(*counts, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_diff(hash.clone(), path.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        let meta = |label: &'static str, value: String, code: bool| {
            h_flex()
                .gap_2()
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .child(div().flex_none().w(px(64.)).text_color(palette.text_muted).child(label))
                .child(div().flex_1().min_w_0().truncate().text_color(palette.text).when(code, |value| value.font_family(theme::CODE_FONT)).child(value))
        };
        let parents = detail.parents.iter().map(|parent| short_hash(parent)).collect::<Vec<_>>().join("  ");
        let file_count = detail.files.len();
        let enter_id = ElementId::Name(format!("git-graph-detail-in-{}", detail.hash).into());
        pane.child(ui::motion::pane_enter(
            v_flex()
                .id("git-graph-detail")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .border_b_1()
                        .border_color(palette.line)
                        .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(summary))
                        .when(!body.is_empty(), |card| card.child(v_flex().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).children(body.lines().map(|line| div().min_h(px(14.)).child(line.to_string())))))
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(avatar(&detail.author, &detail.email, px(26.)))
                                .child(v_flex().min_w_0().child(div().text_size(ui::kit::tokens::text_ui(cx)).truncate().text_color(palette.text).child(detail.author.clone())).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).truncate().text_color(palette.text_muted).child(detail.email.clone()))),
                        )
                        .child(meta("Date", data::long_age(now - detail.time), false))
                        .child(meta("Commit", short_hash(&detail.hash), true))
                        .when(!parents.is_empty(), |card| card.child(meta(if detail.parents.len() > 1 { "Parents" } else { "Parent" }, parents, true)))
                        .when(detail.committer != detail.author, |card| card.child(meta("Committer", detail.committer.clone(), false))),
                )
                .child(div().px(px(6.)).child(group_label(format!("{file_count} changed file{}", if file_count == 1 { "" } else { "s" }), cx)).children(files)),
            enter_id,
        ))
        .into_any_element()
    }
}
