//! Event rows between hairlines (no box, no buttons; the leader acts): a hand-off (09), a reviewer's approval
//! (13), and the conflict guard's pause and release (19).

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use team::{PostKind, RoomPost, Team};
use ui::kit::team_avatar::{member_colors, team_avatar as avatar, team_avatar_stack as avatar_stack};
use ui::kit::team_pieces::{event_row, team_tones};

use super::colors::hue_of;
use super::icon;
use crate::MiraiWindow;

/// One part of an event's title line.
enum Part<'a> {
    /// A member's name, semi-bold in its colour.
    Name(&'a str),
    /// A verb or joining word, muted.
    Word(&'a str),
    /// A file, mono ink.
    File(&'a str),
    /// A task name, semi-bold ink.
    Strong(String),
}

fn title(team: &Team, parts: Vec<Part<'_>>, cx: &App) -> Div {
    let theme = cx.theme();
    let mut row = h_flex().flex_wrap().justify_center().items_baseline().gap(px(4.)).text_size(ui::kit::scale::TypeStyle::Body.size(cx));
    for part in parts {
        row = row.child(match part {
            Part::Name(name) => div().font_weight(FontWeight::SEMIBOLD).text_color(member_colors(hue_of(team, name), cx).name).child(name.to_string()),
            Part::Word(word) => div().text_color(theme.muted_foreground).child(word.to_string()),
            Part::File(file) => div().font_family(theme.mono_font_family.clone()).text_color(theme.foreground).child(file.to_string()),
            Part::Strong(text) => div().font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(text),
        });
    }
    row
}

fn sub_line(text: String, color: Hsla, cx: &App) -> Div {
    div().font_family(cx.theme().mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(color).text_center().child(text)
}

fn face(team: &Team, name: &str, cx: &App) -> Div {
    avatar(name, hue_of(team, name), px(20.), cx)
}

impl MiraiWindow {
    pub(super) fn render_event_row(&self, team: &Team, post: &RoomPost, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let block = match &post.kind {
            PostKind::Handoff { task, from, to, reason, files } => {
                let faces = h_flex().gap(px(6.)).items_center().child(face(team, from, cx)).child(icon("arrow-right", 14., tones.faint)).child(face(team, to, cx));
                let passed = if *files == 1 { "history + 1 file passed".to_string() } else { format!("history + {files} files passed") };
                h_flex().flex_col().items_center().gap(px(4.)).child(faces).child(title(team, vec![Part::Strong(format!("\"{task}\"")), Part::Word("moved from"), Part::Name(from), Part::Word("to"), Part::Name(to)], cx)).child(sub_line(
                    format!("by {} · {reason} · {passed}", post.from),
                    tones.faint,
                    cx,
                ))
            }
            PostKind::Approved { file, fixed, round } => {
                let line = title(team, vec![Part::Name(&post.from), Part::Word("approved"), Part::Strong(file.clone())], cx);
                h_flex().gap(px(8.)).items_center().child(face(team, &post.from, cx)).child(line).child(sub_line(format!("{fixed} fixed · round {round}"), tones.ok, cx))
            }
            PostKind::Conflict { file, holder, waiting } => {
                let faces = avatar_stack(&[(holder.clone(), hue_of(team, holder)), (waiting.clone(), hue_of(team, waiting))], px(20.), px(5.), theme.background, cx);
                h_flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(h_flex().gap(px(6.)).items_center().child(icon("warning", 14., tones.warn)).child(faces))
                    .child(title(team, vec![Part::Name(holder), Part::Word("and"), Part::Name(waiting), Part::Word("both edit"), Part::File(file)], cx))
                    .child(sub_line(format!("{waiting} paused on this file"), tones.warn, cx))
            }
            PostKind::Released { file, holder, waiting } => h_flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .child(h_flex().gap(px(6.)).items_center().child(icon("check", 14., tones.ok)).child(face(team, holder, cx)))
                .child(title(team, vec![Part::Name(holder), Part::Word("released"), Part::File(file)], cx))
                .child(sub_line(format!("{waiting} resumed · no overlap"), tones.ok, cx)),
            _ => h_flex(),
        };
        event_row(block, cx).py(px(4.)).into_any_element()
    }
}
