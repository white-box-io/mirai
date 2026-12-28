//! The right-hand panel of an open thread (like Claude's desktop app): context use, the session, files the
//! thread changed (click to open), syntax checks and review state. Toggled from the thread header.

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::thread::Review;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::thread_view::ThreadSnapshot;
use crate::{MiraiWindow, NoticeExt as _};

enum FileDiff {
    Rows(Vec<office::side_by_side::SideRow>),
    NoCheckpoint,
    Unreadable,
}

const MAX_FILES_SHOWN: usize = 12;

/// Extra facts the panel needs beyond the snapshot, read from the hub once per frame.
pub(crate) struct ThreadFacts {
    pub used_tokens: Option<u64>,
    pub window_tokens: Option<u64>,
    pub cost: Option<String>,
    pub turns: usize,
    pub tool_calls: usize,
    pub files_touched: Vec<String>,
    pub checks: Vec<(String, bool)>,
    pub review: Review,
    pub last_turn_seconds: Option<u64>,
}

fn tokens_label(tokens: u64) -> String {
    if tokens >= 1000 { format!("{:.1}k", tokens as f64 / 1000.) } else { tokens.to_string() }
}

fn review_label(review: Review) -> &'static str {
    match review {
        Review::None => "Nothing to review",
        Review::Waiting => "Waiting for review",
        Review::Approved => "Reviewed",
        Review::FixSent => "Fix sent back",
    }
}

fn section(title: &'static str, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .pb_3()
        .mb_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(cx.theme().muted_foreground).child(title))
}

fn fact_row(label: &str, value: String, cx: &App) -> Div {
    h_flex().gap_2().text_size(ui::kit::tokens::text_ui(cx)).child(div().flex_1().text_color(cx.theme().muted_foreground).child(label.to_string())).child(value)
}

impl MiraiWindow {
    pub(crate) fn thread_facts(&self, thread_id: &str) -> Option<ThreadFacts> {
        let hub = self.hub.read();
        let thread = hub.thread(thread_id)?;
        Some(ThreadFacts {
            used_tokens: thread.context.used_tokens,
            window_tokens: thread.context.window_tokens,
            cost: thread.context.cost.clone(),
            turns: thread.turns,
            tool_calls: thread.tool_calls,
            files_touched: thread.files_touched.iter().filter(|path| !std::path::Path::new(path).is_dir()).cloned().collect(),
            checks: thread.checks.iter().map(|check| (check.name.clone(), check.ok)).collect(),
            review: thread.review,
            last_turn_seconds: thread.last_turn.map(|duration| duration.as_secs()),
        })
    }

    pub(crate) fn render_thread_info(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let facts = self.thread_facts(&thread.id);
        let mut panel = v_flex().p_4();
        if let Some(facts) = facts {
            panel = panel
                .child(self.render_context_section(&facts, cx))
                .child(self.render_session_section(thread, &facts, cx))
                .child(self.render_files_section(thread, &facts, cx))
                .children(self.render_pr_section(&thread.id, cx))
                .when(!facts.checks.is_empty(), |panel| panel.child(render_checks_section(&facts, cx)));
        }
        div()
            .id("thread-info")
            .flex_none()
            .w(::theme::sizes::THREAD_SIDE_PANEL_WIDTH)
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .overflow_y_scrollbar()
            .child(panel)
    }

    /// What this thread changed in one file: from its first "before" checkpoint to now. Without git (or a
    /// checkpoint) the file opens instead, with its inline change marks.
    fn show_thread_file_diff(&mut self, path: String, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let local = std::path::PathBuf::from(&path);
        let work = cx.background_executor().spawn(async move {
            let Some(before) = office::git_checkpoints::text_before_thread(&local, &thread_id) else { return FileDiff::NoCheckpoint };
            match std::fs::read_to_string(&local) {
                Ok(now) => FileDiff::Rows(office::side_by_side::align_lines(&before, &now)),
                Err(_) => FileDiff::Unreadable,
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let diff = work.await;
            this.update_in(cx, |this, window, cx| match diff {
                FileDiff::Rows(rows) => {
                    let title = std::path::Path::new(&path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
                    this.show_git_diff(format!("{title}  before this thread \u{2194} now"), rows, window, cx);
                }
                FileDiff::NoCheckpoint => this.open_reference(&path, window, cx),
                FileDiff::Unreadable => {
                    this.hub.read_notice(format!("Cannot read the file: {path}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn render_context_section(&self, facts: &ThreadFacts, cx: &App) -> Div {
        let theme = cx.theme();
        let mut context = section("Context", cx);
        match (facts.used_tokens, facts.window_tokens) {
            (Some(used), Some(window)) if window > 0 => {
                let share = (used as f32 / window as f32).clamp(0., 1.);
                let bar_color = if share > 0.85 { theme.danger } else if share > 0.6 { theme.warning } else { theme.ring };
                context = context
                    .child(fact_row(&format!("{}% used", (share * 100.).round()), format!("{} / {}", tokens_label(used), tokens_label(window)), cx))
                    .child(div().h(px(4.)).w_full().rounded_full().bg(theme.muted).child(div().h_full().rounded_full().bg(bar_color).w(relative(share))));
            }
            (Some(used), _) => context = context.child(fact_row("Used", format!("{} tokens", tokens_label(used)), cx)),
            _ => context = context.child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("This agent does not report context use.")),
        }
        if let Some(cost) = &facts.cost {
            context = context.child(fact_row("Cost", cost.clone(), cx));
        }
        context
    }

    fn render_session_section(&self, thread: &ThreadSnapshot, facts: &ThreadFacts, cx: &App) -> Div {
        let mut session = section("Session", cx)
            .child(fact_row("Account", thread.agent_name.split(" · ").next().unwrap_or_default().to_string(), cx))
            .child(fact_row("Model", crate::session_chips::short_model_name(thread.model.as_deref()).unwrap_or_else(|| "—".into()), cx))
            .child(fact_row("Turns", facts.turns.to_string(), cx))
            .child(fact_row("Tool calls", facts.tool_calls.to_string(), cx))
            .child(fact_row("Review", review_label(facts.review).to_string(), cx));
        if let Some(seconds) = facts.last_turn_seconds {
            session = session.child(fact_row("Last turn", format!("{}m {}s", seconds / 60, seconds % 60), cx));
        }
        session
    }

    /// "Files", plus "Upload N" when the thread's folder is linked and some changed files are not on the server.
    fn render_files_header(&self, thread_id: &str, has_files: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let review_thread = thread_id.to_string();
        let review_button = has_files.then(|| {
            Button::new("thread-review-hunks")
                .outline()
                .icon(ui::mirai_icon("diff"))
                .label("Review")
                .tooltip("Accept or reject each changed block")
                .on_click(cx.listener(move |this, _, window, cx| this.open_review_drawer(review_thread.clone(), window, cx)))
        });
        let pending = self.thread_uploads.pending_sorted();
        let upload_button = (self.thread_uploads.linked && !pending.is_empty()).then(|| {
            Button::new("thread-upload-all")
                .outline()
                .icon(ui::mirai_icon("upload"))
                .label(format!("Upload {}", pending.len()))
                .tooltip("Upload this thread's changed files (asks first)")
                .on_click(cx.listener(move |this, _, window, cx| this.confirm_upload_list(pending.clone(), window, cx)))
        });
        v_flex().gap_1().pb_3().mb_3().border_b_1().border_color(theme.border).child(
            h_flex()
                .items_center()
                .child(div().flex_1().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child("Files"))
                .child(h_flex().gap_1().children(review_button).children(upload_button)),
        )
    }

    fn render_files_section(&self, thread: &ThreadSnapshot, facts: &ThreadFacts, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let mut files = self.render_files_header(&thread.id, !facts.files_touched.is_empty(), cx);
        if facts.files_touched.is_empty() {
            return files.child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("No files changed yet."));
        }
        let mirai = cx.entity().downgrade();
        let linked = self.thread_uploads.linked;
        for (index, path) in facts.files_touched.iter().take(MAX_FILES_SHOWN).enumerate() {
            let mark = self.upload_mark(index, std::path::Path::new(path), cx);
            let (menu_mirai, menu_path) = (mirai.clone(), std::path::PathBuf::from(path));
            let change = thread.changes.iter().find(|change| &change.path == path);
            let name = std::path::Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
            let (diff_path, diff_thread) = (path.clone(), thread.id.clone());
            files = files.child(
                h_flex()
                    .id(SharedString::from(format!("info-file-{path}")))
                    .h(px(32.))
                    .px_1()
                    .gap_2()
                    .items_center()
                    .rounded(ui::kit::tokens::radius_md())
                    .text_size(ui::kit::tokens::text_ui(cx))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.list_hover))
                    .child(ui::mirai_icon("file-code").text_color(theme.muted_foreground))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .when_some(change, |row, change| {
                        row.child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.success).child(format!("+{}", change.added)))
                            .child(div().font_family(theme.mono_font_family.clone()).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.danger).child(format!("−{}", change.removed)))
                    })
                    .tooltip({
                        let shown = hub::relative_path(path, &thread.cwd);
                        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(shown.clone()).build(window, cx)
                    })
                    .children(mark)
                    .on_click(cx.listener(move |this, _, window, cx| this.show_thread_file_diff(diff_path.clone(), diff_thread.clone(), window, cx)))
                    .context_menu(move |menu, _, _| crate::thread_uploads::file_row_menu(menu, &menu_mirai, &menu_path, linked)),
            );
        }
        let hidden = facts.files_touched.len().saturating_sub(MAX_FILES_SHOWN);
        if hidden > 0 {
            files = files.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("{hidden} more · see the changes view")));
        }
        files
    }
}

fn render_checks_section(facts: &ThreadFacts, cx: &App) -> Div {
    let theme = cx.theme();
    let mut checks = section("Checks", cx);
    for (name, ok) in &facts.checks {
        let name = name.clone();
        checks = checks.child(
            h_flex()
                .gap_2()
                .items_center()
                .text_size(ui::kit::tokens::text_ui(cx))
                .child((if *ok { ui::mirai_icon("check") } else { ui::mirai_icon("close") }).xsmall().text_color(if *ok { theme.success } else { theme.danger }))
                .child(div().flex_1().min_w_0().truncate().child(name)),
        );
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn token_labels_are_short() {
        assert_eq!(tokens_label(950), "950");
        assert_eq!(tokens_label(459_800), "459.8k");
    }
}
