//! The Notes tab: the team's memory. Groups (Decisions, Facts, To do) with counts, hairline rows with the writer's
//! face and "name · time"; a to-do's circle ticks it. You can remove a note from its row. Agents add notes with
//! the team_note_add tool; you add them with the composer below (Decision · Fact · To do).

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;
use team::{NoteKind, Team, TeamNote};
use ui::kit::team_avatar::team_avatar as avatar;
use ui::kit::team_pieces::team_tones;

use super::colors::hue_of;
use super::icon;
use super::room_view::room_column;
use crate::MiraiWindow;

fn heading_color(kind: NoteKind, cx: &App) -> Hsla {
    let tones = team_tones(cx);
    match kind {
        NoteKind::Decision => tones.accent,
        NoteKind::Fact => cx.theme().foreground,
        NoteKind::Todo => tones.warn,
    }
}

impl MiraiWindow {
    pub(super) fn render_notes_tab(&self, team: &Team, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let live: Vec<&TeamNote> = team.live_notes().collect();
        let intro = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(icon("pencil", 14., theme.muted_foreground))
            .child(div().flex_1().min_w_0().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).text_color(theme.muted_foreground).child("Team memory. Every member reads these before each turn."))
            .child(div().flex_none().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(if live.len() == 1 { "1 note".to_string() } else { format!("{} notes", live.len()) }));
        let mut column = room_column().gap(px(22.)).child(intro);
        for kind in NoteKind::ALL {
            let notes: Vec<&TeamNote> = live.iter().copied().filter(|note| note.kind == kind).collect();
            if notes.is_empty() {
                continue;
            }
            let heading = h_flex()
                .gap(px(6.))
                .items_baseline()
                .pb(px(8.))
                .child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(heading_color(kind, cx)).child(kind.heading()))
                .child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(notes.len().to_string()));
            let mut rows = v_flex().w_full().border_t_1().border_color(tones.line);
            for note in notes {
                rows = rows.child(self.render_note_row(team, note, cx));
            }
            column = column.child(v_flex().w_full().child(heading).child(rows));
        }
        if live.is_empty() {
            column = column.child(div().text_size(ui::kit::scale::TypeStyle::Body.size(cx)).text_color(theme.muted_foreground).child("No notes yet. Add a decision, a fact or a to-do below; members add theirs as they work."));
        }
        div().id("team-notes").size_full().overflow_y_scrollbar().child(column)
    }

    fn render_note_row(&self, team: &Team, note: &TeamNote, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let team_id = team.id.clone();
        let note_id = note.id;
        let group = SharedString::from(format!("team-note-{note_id}"));
        let tick = (note.kind == NoteKind::Todo).then(|| {
            let (team_id, done) = (team_id.clone(), note.done);
            div()
                .id(SharedString::from(format!("team-note-tick-{note_id}")))
                .flex_none()
                .cursor_pointer()
                .child(icon(if done { "check-circle" } else { "circle" }, 16., if done { tones.ok } else { tones.faint }))
                .on_click(cx.listener(move |this, _, _, _| {
                    agent::sounds::play(agent::sounds::Sound::Toggle);
                    this.hub.send(HubCall::TeamNoteDone { team_id: Some(team_id.clone()), caller_thread: None, note_id, done: !done });
                }))
        });
        let time = agent::thread::time_label(note.at).unwrap_or_default();
        let owner = note.owner.as_deref().map(|owner| format!(" → {owner}")).unwrap_or_default();
        let remove = div()
            .id(SharedString::from(format!("team-note-remove-{note_id}")))
            .flex_none()
            .invisible()
            .group_hover(group.clone(), |style| style.visible())
            .cursor_pointer()
            .child(icon("close", 12., theme.muted_foreground))
            .on_click(cx.listener(move |this, _, _, _| {
                agent::sounds::play(agent::sounds::Sound::Removed);
                this.hub.send(HubCall::TeamNoteRemove { team_id: Some(team_id.clone()), caller_thread: None, note_id });
            }));
        h_flex()
            .id(group.clone())
            .group(group)
            .w_full()
            .py(px(10.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(tones.line)
            .children(tick)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(ui::kit::scale::TypeStyle::Title.size(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .when(note.done, |text| text.text_color(theme.muted_foreground).line_through())
                    .child(note.text.clone()),
            )
            .child(avatar(&note.author, hue_of(team, &note.author), px(20.), cx))
            .child(div().flex_none().font_family(theme.mono_font_family.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(format!("{}{owner} · {time}", note.author)))
            .child(remove)
    }
}
