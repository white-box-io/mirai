//! Merge conflict helper: one conflicted file in a drawer, each hunk as Ours / Base / Result / Theirs. When a hunk's
//! base text is known, the merge model (ported from VS Code through rscode) offers to combine both sides' changes.

use std::path::PathBuf;

use git_panel::conflicts::{self, Hunk, HunkMerge, Segment};
use git_panel::{GitPanel, GitPanelEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::dialogs::dialog_button;
use crate::drawer::{Drawer, card, state_note};
use crate::git_ai;
use crate::settings_kit::CONTROL_HEIGHT;

const COLUMN_MAX_HEIGHT: Pixels = px(180.);
const CONTEXT_SHOWN_LINES: usize = 6;

struct ConflictView {
    top: PathBuf,
    path: String,
    segments: Vec<Segment>,
    /// The merge model's reading of each hunk; None where the base text is unknown.
    merges: Vec<Option<HunkMerge>>,
    resolutions: Vec<Option<String>>,
    proposals: Vec<Option<String>>,
    asking: Option<usize>,
    load_error: Option<String>,
    saving: bool,
    panel: Entity<GitPanel>,
    mirai: WeakEntity<MiraiWindow>,
    scroll: ScrollHandle,
    tasks: Vec<Task<()>>,
}

impl ConflictView {
    /// Reads the file again after it could not be read.
    fn reload(&mut self, cx: &mut Context<Self>) {
        *self = Self::new(self.top.clone(), self.path.clone(), self.panel.clone(), self.mirai.clone());
        cx.notify();
    }

    fn new(top: PathBuf, path: String, panel: Entity<GitPanel>, mirai: WeakEntity<MiraiWindow>) -> Self {
        let (mut segments, load_error) = match conflicts::read_file(&top, &path) {
            Ok(text) => (conflicts::parse(&text), None),
            Err(error) => (Vec::new(), Some(error)),
        };
        conflicts::fill_bases(&top, &path, &mut segments);
        let merges = segments
            .iter()
            .filter_map(|segment| match segment {
                Segment::Conflict(hunk) => Some(conflicts::merge(hunk)),
                Segment::Text(_) => None,
            })
            .collect();
        let hunk_total = conflicts::hunk_count(&segments);
        Self {
            top,
            path,
            segments,
            merges,
            resolutions: vec![None; hunk_total],
            proposals: vec![None; hunk_total],
            asking: None,
            load_error,
            saving: false,
            panel,
            mirai,
            scroll: ScrollHandle::new(),
            tasks: Vec::new(),
        }
    }

    fn tell(&self, text: String, cx: &mut Context<Self>) {
        self.panel.update(cx, |_, cx| cx.emit(GitPanelEvent::Notice(text)));
    }

    fn hunks(&self) -> Vec<&Hunk> {
        self.segments
            .iter()
            .filter_map(|segment| match segment {
                Segment::Conflict(hunk) => Some(hunk),
                Segment::Text(_) => None,
            })
            .collect()
    }

    fn unresolved_count(&self) -> usize {
        self.resolutions.iter().filter(|resolution| resolution.is_none()).count()
    }

    fn resolve(&mut self, hunk_index: usize, text: String, cx: &mut Context<Self>) {
        self.resolutions[hunk_index] = Some(text);
        self.proposals[hunk_index] = None;
        cx.notify();
    }

    fn accept_ours(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        let text = self.hunks()[hunk_index].ours.clone();
        self.resolve(hunk_index, text, cx);
    }

    fn accept_theirs(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        let text = self.hunks()[hunk_index].theirs.clone();
        self.resolve(hunk_index, text, cx);
    }

    fn accept_both(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        let hunk = self.hunks()[hunk_index];
        let text = conflicts::both_sides(&hunk.ours, &hunk.theirs);
        self.resolve(hunk_index, text, cx);
    }

    /// Both sides' changes applied to the base; `theirs_first` picks the order where they start at the same place.
    fn accept_combined(&mut self, hunk_index: usize, theirs_first: bool, cx: &mut Context<Self>) {
        let text = self.merges[hunk_index].as_ref().and_then(|merge| {
            let combined = if theirs_first { merge.combined_theirs_first.clone() } else { merge.combined.clone() };
            merge.auto.clone().filter(|_| !theirs_first).or(combined)
        });
        if let Some(text) = text {
            self.resolve(hunk_index, text, cx);
        }
    }

    /// Resolves every open hunk that has no real conflict (one side changed it, or both made the same change).
    fn accept_all_simple(&mut self, cx: &mut Context<Self>) {
        for hunk_index in 0..self.resolutions.len() {
            if self.resolutions[hunk_index].is_none()
                && let Some(text) = self.merges[hunk_index].as_ref().and_then(|merge| merge.auto.clone())
            {
                self.resolutions[hunk_index] = Some(text);
                self.proposals[hunk_index] = None;
            }
        }
        cx.notify();
    }

    fn simple_open_count(&self) -> usize {
        self.resolutions.iter().zip(&self.merges).filter(|(resolution, merge)| resolution.is_none() && merge.as_ref().is_some_and(|merge| merge.auto.is_some())).count()
    }

    fn accept_proposal(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        if let Some(text) = self.proposals[hunk_index].clone() {
            self.resolve(hunk_index, text, cx);
        }
    }

    fn discard_proposal(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        self.proposals[hunk_index] = None;
        cx.notify();
    }

    fn reset(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        self.resolutions[hunk_index] = None;
        cx.notify();
    }

    /// The plain text just before and after the n-th hunk.
    fn context_around(&self, hunk_index: usize) -> (String, String) {
        let mut seen = 0;
        for (position, segment) in self.segments.iter().enumerate() {
            if matches!(segment, Segment::Conflict(_)) {
                if seen == hunk_index {
                    let text_at = |position: Option<usize>| match position.and_then(|position| self.segments.get(position)) {
                        Some(Segment::Text(text)) => text.clone(),
                        _ => String::new(),
                    };
                    return (text_at(position.checked_sub(1)), text_at(Some(position + 1)));
                }
                seen += 1;
            }
        }
        (String::new(), String::new())
    }

    fn ask_ai(&mut self, hunk_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking.is_some() {
            return;
        }
        let hunk = self.hunks()[hunk_index].clone();
        let (before, after) = self.context_around(hunk_index);
        let path = self.path.clone();
        self.asking = Some(hunk_index);
        cx.notify();
        let task = cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { git_ai::resolve_hunk(&path, &before, &hunk.ours, &hunk.theirs, &after) }).await;
            let _ = this.update(cx, |this, cx| {
                this.asking = None;
                match reply {
                    Ok(text) => this.proposals[hunk_index] = Some(text),
                    Err(error) => this.tell(format!("AI resolve failed: {error}"), cx),
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        cx.notify();
        let text = conflicts::assemble(&self.segments, &self.resolutions);
        let (top, path, left) = (self.top.clone(), self.path.clone(), self.unresolved_count());
        let task = cx.spawn_in(window, async move |this, cx| {
            let saved = cx.background_executor().spawn({
                let (top, path) = (top.clone(), path.clone());
                async move { conflicts::save_file(&top, &path, &text) }
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match saved {
                    Ok(true) => {
                        this.tell(format!("Resolved and staged {path}"), cx);
                        this.panel.update(cx, |panel, cx| panel.refresh(cx));
                        let _ = this.mirai.update(cx, |mirai, cx| mirai.close_drawer(cx));
                    }
                    Ok(false) => this.tell(format!("Saved {path}: {left} conflict(s) still open"), cx),
                    Err(error) => this.tell(format!("Save failed: {error}"), cx),
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn render_context(&self, text: &str, id: usize, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let lines: Vec<&str> = text.lines().collect();
        let shown = if lines.len() > CONTEXT_SHOWN_LINES {
            let half = CONTEXT_SHOWN_LINES / 2;
            format!("{}\n\u{22EF}\n{}", lines[..half].join("\n"), lines[lines.len() - half..].join("\n"))
        } else {
            lines.join("\n")
        };
        div().id(("conflict-context", id)).px_3().py_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_family(theme.mono_font_family.clone()).text_color(::theme::palette(cx).text_muted).child(shown)
    }

    fn render_column(&self, id: (&'static str, usize), label: &'static str, text: String, accent: Hsla, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let palette = ::theme::palette(cx);
        let placeholder = text.is_empty();
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(accent).child(label))
            .child(
                div()
                    .id(id)
                    .max_h(COLUMN_MAX_HEIGHT)
                    .overflow_y_scrollbar()
                    .p_2()
                    .rounded(ui::kit::tokens::radius_lg())
                    .border_1()
                    .border_color(palette.line)
                    .bg(palette.recess)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .when(placeholder, |column| column.text_color(palette.text_muted))
                    .child(if placeholder { "(empty)".to_string() } else { text }),
            )
    }

    fn render_hunk(&self, hunk_index: usize, hunk: &Hunk, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let resolution = self.resolutions[hunk_index].clone();
        let proposal = self.proposals[hunk_index].clone();
        let asking = self.asking == Some(hunk_index);
        let (status, status_color) = match (&resolution, &proposal) {
            (_, Some(_)) => ("AI proposal", palette.text),
            (Some(_), None) => ("Resolved", palette.green),
            (None, None) => ("Unresolved", palette.red),
        };
        let (result_label, result_text) = match (&proposal, &resolution) {
            (Some(text), _) => ("Result (AI proposal)", text.clone()),
            (None, Some(text)) => ("Result", text.clone()),
            (None, None) => ("Result", String::new()),
        };
        let header = h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(format!("Conflict {} of {}", hunk_index + 1, self.resolutions.len())))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(status_color).child(status));
        let base_column = hunk.base.clone().map(|base| self.render_column(("conflict-base", hunk_index), "Base", base, palette.text_muted, cx));
        let columns = h_flex()
            .gap_2()
            .items_start()
            .child(self.render_column(("conflict-ours", hunk_index), "Ours", hunk.ours.clone(), palette.green, cx))
            .children(base_column)
            .child(self.render_column(("conflict-result", hunk_index), result_label, result_text, status_color, cx))
            .child(self.render_column(("conflict-theirs", hunk_index), "Theirs", hunk.theirs.clone(), palette.amber, cx));
        let ours = Button::new(("conflict-accept-ours", hunk_index)).h(CONTROL_HEIGHT).outline().label("Accept ours").on_click(cx.listener(move |this, _, _, cx| this.accept_ours(hunk_index, cx)));
        let theirs = Button::new(("conflict-accept-theirs", hunk_index)).h(CONTROL_HEIGHT).outline().label("Accept theirs").on_click(cx.listener(move |this, _, _, cx| this.accept_theirs(hunk_index, cx)));
        let both = Button::new(("conflict-accept-both", hunk_index)).h(CONTROL_HEIGHT).outline().label("Accept both").on_click(cx.listener(move |this, _, _, cx| this.accept_both(hunk_index, cx)));
        let merge = self.merges[hunk_index].clone();
        let simple = merge.as_ref().is_some_and(|merge| merge.auto.is_some());
        let can_combine = merge.as_ref().is_some_and(|merge| merge.auto.is_some() || merge.combined.is_some());
        let can_combine_theirs_first = merge.as_ref().is_some_and(|merge| merge.auto.is_none() && merge.combined_theirs_first.is_some());
        let combine = can_combine.then(|| {
            Button::new(("conflict-combine", hunk_index))
                .h(CONTROL_HEIGHT)
                .outline()
                .label(if simple { "Merge automatically" } else { "Combine" })
                .tooltip(if simple { "Only one side changed these lines, or both made the same change" } else { "Apply both sides' changes to the base text" })
                .on_click(cx.listener(move |this, _, _, cx| this.accept_combined(hunk_index, false, cx)))
        });
        let combine_theirs_first = can_combine_theirs_first.then(|| {
            Button::new(("conflict-combine-theirs-first", hunk_index))
                .h(CONTROL_HEIGHT)
                .ghost()
                .label("Combine, theirs first")
                .on_click(cx.listener(move |this, _, _, cx| this.accept_combined(hunk_index, true, cx)))
        });
        let ai = Button::new(("conflict-ai", hunk_index))
            .h(CONTROL_HEIGHT)
            .ghost()
            .icon(ui::mirai_icon("bot"))
            .label(if asking { "Asking\u{2026}" } else { "Resolve with AI" })
            .disabled(self.asking.is_some())
            .on_click(cx.listener(move |this, _, window, cx| this.ask_ai(hunk_index, window, cx)));
        let proposal_buttons = proposal.is_some().then(|| {
            h_flex()
                .gap_2()
                .child(Button::new(("conflict-accept-ai", hunk_index)).h(CONTROL_HEIGHT).outline().label("Accept AI result").on_click(cx.listener(move |this, _, _, cx| this.accept_proposal(hunk_index, cx))))
                .child(Button::new(("conflict-discard-ai", hunk_index)).h(CONTROL_HEIGHT).ghost().label("Discard").on_click(cx.listener(move |this, _, _, cx| this.discard_proposal(hunk_index, cx))))
        });
        let reset = resolution.is_some().then(|| Button::new(("conflict-reset", hunk_index)).h(CONTROL_HEIGHT).ghost().label("Undo").on_click(cx.listener(move |this, _, _, cx| this.reset(hunk_index, cx))));
        let buttons = h_flex().gap_2().flex_wrap().items_center().child(ours).child(theirs).child(both).children(combine).children(combine_theirs_first).child(ai).children(asking.then(|| ui::spinner(palette.text_muted))).children(reset).children(proposal_buttons);
        card(cx).gap_2().p_3().mx_3().my_1().child(header).child(columns).child(buttons)
    }
}

impl Render for ConflictView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(error) = self.load_error.clone() {
            let retry = dialog_button("conflict-reload", "Retry").outline().on_click(cx.listener(|this, _, _, cx| this.reload(cx)));
            return state_note("warning", error, Some(retry.into_any_element()), cx).size_full().into_any_element();
        }
        let hunks: Vec<Hunk> = self.hunks().into_iter().cloned().collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut hunk_index = 0;
        for (position, segment) in self.segments.clone().iter().enumerate() {
            match segment {
                Segment::Text(text) => rows.push(self.render_context(text, position, cx).into_any_element()),
                Segment::Conflict(_) => {
                    rows.push(self.render_hunk(hunk_index, &hunks[hunk_index], cx).into_any_element());
                    hunk_index += 1;
                }
            }
        }
        div()
            .relative()
            .size_full()
            .child(v_flex().id("conflict-scroll").size_full().py_2().overflow_y_scroll().track_scroll(&self.scroll).children(rows))
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

struct ConflictFooter {
    view: Entity<ConflictView>,
}

impl Render for ConflictFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let (left, saving, empty, simple) = {
            let view = self.view.read(cx);
            (view.unresolved_count(), view.saving, view.resolutions.is_empty(), view.simple_open_count())
        };
        let status = if left == 0 { "All conflicts resolved".to_string() } else { format!("{left} unresolved") };
        let view = self.view.clone();
        let simple_button = (simple > 0).then(|| {
            let view = view.clone();
            dialog_button("conflict-merge-simple", "")
                .outline()
                .label(format!("Merge {simple} simple"))
                .tooltip("Resolve the conflicts where only one side changed the lines, or both made the same change")
                .on_click(move |_, _, cx| view.update(cx, |view, cx| view.accept_all_simple(cx)))
        });
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child(status))
            .children(simple_button)
            .child(
                dialog_button("conflict-save", "")
                    .primary()
                    .label(if left == 0 { "Save and stage" } else { "Save" })
                    .disabled(saving || empty)
                    .on_click(move |_, window, cx| view.update(cx, |view, cx| view.save(window, cx))),
            )
    }
}

impl MiraiWindow {
    pub(crate) fn open_conflict_drawer(&mut self, top: PathBuf, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.git_panel.clone();
        let mirai = cx.entity().downgrade();
        let title_path = path.clone();
        let view = cx.new(|_| ConflictView::new(top, path, panel, mirai));
        let footer = cx.new(|cx| {
            cx.observe(&view, |_, _, cx| cx.notify()).detach();
            ConflictFooter { view: view.clone() }
        });
        let drawer = Drawer::new("Resolve conflicts".into(), title_path, view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }
}
