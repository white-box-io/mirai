//! An agent's upload plan as a card in its thread's chat, above the message box (Lumi: "Upload approval in chat").
//! Waiting: the files that go, the skipped ones folded, Upload / Don't ask again / Cancel. Then each file's mark
//! while it sends, and one line once it is done or refused. Enter (empty box) uploads, Esc cancels.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::upload_gate::{Card, CardState, PlanAction, PlanRow};

use super::ThreadSnapshot;
use super::thread_changes::line_counts;
use crate::{MiraiWindow, NoticeExt as _};

/// A finished or refused card stays under the chat this long.
const FINISHED_SHOWN: Duration = Duration::from_secs(10 * 60);
/// Files that move at once (`office::remote` sends four in parallel).
const SENDING_AT_ONCE: usize = 4;

/// Which folds are open: (card id, part). Part 0 = the skipped files, 1 = a finished card's files.
thread_local! {
    static OPEN: RefCell<HashSet<(u64, u8)>> = RefCell::new(HashSet::new());
}

fn is_open(id: u64, part: u8) -> bool {
    OPEN.with(|open| open.borrow().contains(&(id, part)))
}

fn toggle(id: u64, part: u8) {
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        if !open.remove(&(id, part)) {
            open.insert((id, part));
        }
    });
}

fn files_word(count: usize) -> String {
    if count == 1 { "1 file".to_string() } else { format!("{count} files") }
}

/// `admin/` and `l1_verify.php`: the folder is drawn muted.
fn split_path(file: &str) -> (String, String) {
    let file = file.replace('\\', "/");
    match file.rsplit_once('/') {
        Some((folder, name)) => (format!("{folder}/"), name.to_string()),
        None => (String::new(), file),
    }
}

fn local_path(card: &Card, file: &str) -> PathBuf {
    PathBuf::from(&card.local_root).join(file.replace('/', "\\"))
}

/// Lines the thread changed in this file, when it did.
fn thread_counts(thread: &ThreadSnapshot, path: &PathBuf) -> Option<(usize, usize)> {
    let wanted = path.to_string_lossy().replace('\\', "/").to_lowercase();
    thread.changes.iter().find(|change| change.path.replace('\\', "/").to_lowercase() == wanted).map(|change| (change.added, change.removed))
}

/// A key hint inside a button: "Enter", "Esc".
fn key_hint(text: &'static str, cx: &App) -> Div {
    div().font_family(cx.theme().mono_font_family.clone()).opacity(0.8).child(text)
}

fn clock(left: Duration) -> String {
    let seconds = left.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl MiraiWindow {
    /// The upload cards of the open thread, oldest first. Finished ones go after `FINISHED_SHOWN`.
    pub(crate) fn render_upload_cards(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        office::upload_gate::cards_for_thread(&thread.id)
            .into_iter()
            .filter(|card| card.ended.is_none_or(|ended| ended.elapsed() < FINISHED_SHOWN))
            .map(|card| match card.state {
                CardState::Waiting | CardState::Sending => self.render_live_upload_card(&card, thread, cx).into_any_element(),
                CardState::Done | CardState::NotSent => self.render_finished_upload_card(&card, thread, cx).into_any_element(),
            })
            .collect()
    }

    /// Enter on an empty message box uploads, Esc cancels, while the open thread has a plan waiting.
    /// True when a plan took the key.
    pub(crate) fn answer_upload_by_key(&mut self, approve: bool, cx: &mut Context<Self>) -> bool {
        let Some(thread_id) = self.selected_thread.clone() else { return false };
        if !self.composer.read(cx).value().trim().is_empty() {
            return false;
        }
        let Some(id) = office::upload_gate::waiting_card_for_thread(&thread_id) else { return false };
        office::upload_gate::answer(id, approve);
        agent::sounds::play(if approve { agent::sounds::Sound::Toggle } else { agent::sounds::Sound::Cancelled });
        cx.notify();
        true
    }

    fn render_live_upload_card(&self, card: &Card, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let going: Vec<&PlanRow> = card.going().collect();
        let waiting = card.state == CardState::Waiting;
        let (title, right) = if waiting {
            (format!("Upload {}?", files_word(going.len())), clock(card.time_left()))
        } else {
            (format!("Uploading {}", files_word(going.len())), format!("{} of {}", card.results.len(), going.len()))
        };
        let head = h_flex()
            .h(px(20.))
            .gap(px(8.))
            .items_center()
            .text_size(ui::synara::ui_size(cx))
            .child(ui::mirai_icon("cloud-upload").text_color(palette.text_soft))
            .child(div().flex_none().text_color(palette.text).font_weight(FontWeight::MEDIUM).child(title))
            .child(div().flex_1())
            .child(div().flex_none().font_family(mono.clone()).text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(right));
        let destination = div().pl(px(24.)).mt(px(-4.)).min_w_0().truncate().font_family(mono).text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(card.destination.clone());

        let mut files = v_flex().w_full().p(px(4.)).rounded(ui::kit::tokens::radius_lg()).border_1().border_color(palette.line);
        let mut in_flight = 0;
        for (index, row) in going.iter().enumerate() {
            let mark = (!waiting).then(|| match card.result_of(&row.file) {
                Some((_, true, _)) => ui::mirai_icon("check").text_color(palette.green).into_any_element(),
                Some((_, false, _)) => ui::mirai_icon("error").text_color(palette.red).into_any_element(),
                None if in_flight < SENDING_AT_ONCE => {
                    in_flight += 1;
                    Spinner::new().xsmall().color(cx.theme().ring).into_any_element()
                }
                None => div().size(px(6.)).rounded_full().bg(palette.line_strong).into_any_element(),
            });
            let right = if waiting { self.planned_change(card, row, thread, cx) } else { self.sent_note(card, row, cx) };
            files = files.child(self.upload_file_row(card, index, row, mark, right, cx));
        }
        let skipped: Vec<&PlanRow> = card.rows.iter().filter(|row| row.action == PlanAction::Skip).collect();
        if !skipped.is_empty() {
            files = files.child(self.skipped_fold(card, &skipped, cx));
        }

        let mut card_view = ui::chat_card(cx).p(px(10.)).gap(px(8.)).child(head).child(destination).child(files);
        if waiting {
            card_view = card_view.child(self.upload_card_buttons(card.id, cx));
        }
        card_view
    }

    /// "+6 −2" when the thread changed the file, "New" for a file the server does not have.
    fn planned_change(&self, card: &Card, row: &PlanRow, thread: &ThreadSnapshot, cx: &App) -> AnyElement {
        let palette = ::theme::palette(cx);
        if row.action == PlanAction::Create {
            return div().flex_none().text_size(ui::synara::ui_sm_size(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.green).child("New").into_any_element();
        }
        match thread_counts(thread, &local_path(card, &row.file)) {
            Some((added, removed)) => line_counts(added, removed, cx).into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// While it sends: "Verified", or why a file did not go.
    fn sent_note(&self, card: &Card, row: &PlanRow, cx: &App) -> AnyElement {
        let palette = ::theme::palette(cx);
        let (text, color) = match card.result_of(&row.file) {
            Some((_, true, _)) => ("Verified".to_string(), palette.text_muted),
            Some((_, false, note)) => (note.clone(), palette.red),
            None => (String::new(), palette.text_muted),
        };
        div().flex_none().max_w(px(220.)).truncate().text_size(ui::synara::ui_sm_size(cx)).text_color(color).child(text).into_any_element()
    }

    /// One file: optional mark, the path with its folder muted, a note on the right. A click opens the
    /// server-vs-local diff.
    fn upload_file_row(&self, card: &Card, index: usize, row: &PlanRow, mark: Option<AnyElement>, right: AnyElement, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = ::theme::palette(cx);
        let hover = palette.hover;
        let (folder, name) = split_path(&row.file);
        let path = local_path(card, &row.file);
        h_flex()
            .id(SharedString::from(format!("upload-card-{}-file-{index}", card.id)))
            .group("upload-file")
            .h(px(28.))
            .pl(px(8.))
            .pr(px(4.))
            .gap(px(8.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            .children(mark.map(|mark| div().size(px(16.)).flex_none().flex().items_center().justify_center().child(mark)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(ui::synara::ui_sm_size(cx))
                    .text_color(palette.text)
                    .child(StyledText::new(format!("{folder}{name}")).with_highlights([(0..folder.len(), HighlightStyle { color: Some(palette.text_muted), ..Default::default() })])),
            )
            .child(right)
            .child(div().flex_none().invisible().group_hover("upload-file", |icon| icon.visible()).child(ui::mirai_icon("chevron-right").text_color(palette.text_muted)))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Compare with the server").build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.diff_with_server(path.clone(), window, cx)))
    }

    /// "1 skipped" and the first reason; open, each skipped file with its reason.
    fn skipped_fold(&self, card: &Card, skipped: &[&PlanRow], cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let hover = palette.hover;
        let id = card.id;
        let open = is_open(id, 0);
        let first_reason = skipped.first().map(|row| format!("{} · {}", row.file.replace('\\', "/"), row.reason)).unwrap_or_default();
        let fold = h_flex()
            .id(SharedString::from(format!("upload-card-{id}-skipped")))
            .h(px(28.))
            .pl(px(4.))
            .pr(px(8.))
            .gap(px(6.))
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .text_size(ui::synara::ui_sm_size(cx))
            .text_color(palette.text_muted)
            .hover(move |row| row.bg(hover).text_color(palette.text_soft))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }))
            .child(div().flex_none().child(format!("{} skipped", skipped.len())))
            .when(!open, |fold| fold.child(div().ml(px(6.)).flex_1().min_w_0().truncate().child(first_reason)))
            .on_click(cx.listener(move |_, _, _, cx| {
                toggle(id, 0);
                cx.notify();
            }));
        let mono = cx.theme().mono_font_family.clone();
        v_flex().w_full().child(fold).when(open, |list| {
            list.children(skipped.iter().map(|row| {
                v_flex()
                    .pl(px(26.))
                    .pr(px(8.))
                    .py(px(4.))
                    .text_size(ui::synara::ui_sm_size(cx))
                    .child(div().truncate().font_family(mono.clone()).text_color(palette.text_soft).child(row.file.replace('\\', "/")))
                    .child(div().text_color(palette.text_muted).child(row.reason.clone()))
            }))
        })
    }

    /// Upload (Enter), Don't ask again (turns on Upload without asking, then uploads), Cancel (Esc).
    fn upload_card_buttons(&self, id: u64, cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let upload = Button::new(("upload-card-ok", id)).primary().small().label("Upload").child(key_hint("Enter", cx)).on_click(cx.listener(move |_, _, _, cx| {
            office::upload_gate::answer(id, true);
            cx.notify();
        }));
        let always = Button::new(("upload-card-always", id))
            .outline()
            .small()
            .label("Don\u{2019}t ask again")
            .tooltip("Turns on Upload without asking (Settings \u{2192} Editor) and uploads these files")
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut preferences = agent::store::load_preferences();
                preferences.upload_without_asking = true;
                agent::store::save_preferences(&preferences);
                office::upload_gate::answer(id, true);
                this.hub.read_notice("Upload without asking is on. Turn it off in Settings \u{2192} Editor.".to_string());
                cx.notify();
            }));
        let cancel = Button::new(("upload-card-cancel", id)).ghost().small().label("Cancel").child(key_hint("Esc", cx)).on_click(cx.listener(move |_, _, _, cx| {
            office::upload_gate::answer(id, false);
            cx.notify();
        }));
        h_flex().w_full().gap(px(6.)).items_center().text_color(palette.text).child(upload).child(always).child(div().flex_1()).child(cancel)
    }

    /// One line once it is over: "Uploaded 3 files · Verified · 1 skipped 7:12 PM", or "Not uploaded".
    /// A click folds the files open with how each went.
    fn render_finished_upload_card(&self, card: &Card, _thread: &ThreadSnapshot, cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let hover = palette.hover;
        let id = card.id;
        let open = is_open(id, 1);
        let going = card.going().count();
        let sent = card.results.iter().filter(|(_, uploaded, _)| *uploaded).count();
        let skipped = card.rows.len() - going;
        let (icon, icon_color, title, rest) = match card.state {
            CardState::NotSent => ("close", palette.text_muted, "Not uploaded".to_string(), "Nothing was sent".to_string()),
            _ if sent == going => {
                let mut rest = vec![if card.without_asking { "Without asking".to_string() } else { "Verified".to_string() }];
                if skipped > 0 {
                    rest.push(format!("{skipped} skipped"));
                }
                ("check", palette.green, format!("Uploaded {}", files_word(going)), rest.join(" \u{b7} "))
            }
            _ => ("warning", palette.red, format!("Uploaded {sent} of {going}"), format!("{} not sent", going - sent)),
        };
        let line = h_flex()
            .id(SharedString::from(format!("upload-card-{id}-line")))
            .h(px(40.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .hover(move |line| line.bg(hover))
            .child(ui::mirai_icon(icon).text_color(icon_color))
            .child(div().flex_none().text_color(palette.text).font_weight(FontWeight::MEDIUM).child(title))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(rest))
            .children(card.finished_at.clone().map(|time| div().flex_none().font_family(cx.theme().mono_font_family.clone()).text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(time)))
            .child(ui::mirai_icon(if open { "chevron-down" } else { "chevron-right" }).text_color(palette.text_muted))
            .on_click(cx.listener(move |_, _, _, cx| {
                toggle(id, 1);
                cx.notify();
            }));
        let mut card_view = ui::chat_card(cx).child(line);
        if open {
            let mut files = v_flex().w_full().p(px(4.)).border_t_1().border_color(palette.line);
            for (index, row) in card.going().enumerate() {
                let mark = match card.result_of(&row.file) {
                    Some((_, true, _)) => Some(ui::mirai_icon("check").text_color(palette.green).into_any_element()),
                    Some((_, false, _)) => Some(ui::mirai_icon("error").text_color(palette.red).into_any_element()),
                    None => None,
                };
                let right = self.sent_note(card, row, cx);
                files = files.child(self.upload_file_row(card, index, row, mark, right, cx));
            }
            card_view = card_view.child(files);
        }
        card_view
    }
}
