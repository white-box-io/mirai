//! After "Commit & push" on a GitHub repo: a drawer that creates the pull request with the `gh` CLI.

use std::path::PathBuf;
use git_panel::git_assist;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::drawer::Drawer;
use crate::git_ai;

/// The thread working in the repo, told about the new pull request so its checks are watched.
struct PrOwner {
    hub: hub::HubHandle,
    thread_id: String,
    branch: String,
}

impl PrOwner {
    fn link(&self, top: &std::path::Path, url: &str) {
        let Some(number) = crate::thread_pr::pr_number_from_url(url) else { return };
        let pr = agent::thread::PrLink { number, url: url.to_string(), branch: self.branch.clone(), folder: top.to_string_lossy().into_owned() };
        self.hub.send(hub::HubCall::ThreadSetPr { thread_id: self.thread_id.clone(), pr });
    }
}

enum PrOffer {
    Skip,
    Notice(String),
    Ready { top: PathBuf, branch: String, base: String, title: String },
}

fn check_offer(top: PathBuf) -> PrOffer {
    if !git_assist::remote_is_github(&top) {
        return PrOffer::Skip;
    }
    let branch = git_assist::current_branch(&top);
    let base = git_assist::default_base_branch(&top);
    if branch.is_empty() || branch == "HEAD" || branch == base {
        return PrOffer::Skip;
    }
    if let Err(message) = git_assist::gh_ready() {
        return PrOffer::Notice(message);
    }
    let title = git_assist::last_commit_subject(&top);
    PrOffer::Ready { top, branch, base, title }
}

struct PrView {
    top: PathBuf,
    base: Entity<InputState>,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    draft: bool,
    writing: bool,
    creating: bool,
    result: Option<Result<String, String>>,
    owner: Option<PrOwner>,
    tasks: Vec<Task<()>>,
}

impl PrView {
    fn new(top: PathBuf, base: String, title: String, owner: Option<PrOwner>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let base = cx.new(|cx| InputState::new(window, cx).default_value(base));
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title").default_value(title));
        let body = cx.new(|cx| TextareaState::new(window, cx).rows(8).placeholder("Description"));
        Self { top, base, title, body, draft: false, writing: false, creating: false, result: None, owner, tasks: Vec::new() }
    }

    fn base_name(&self, cx: &App) -> String {
        self.base.read(cx).value().trim().to_string()
    }

    fn write_with_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing {
            return;
        }
        self.writing = true;
        cx.notify();
        let (top, base) = (self.top.clone(), self.base_name(cx));
        let task = cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { git_ai::pull_request_body(&top, &base) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.writing = false;
                match reply {
                    Ok(text) => this.body.update(cx, |body, cx| body.set_value(text, window, cx)),
                    Err(error) => this.result = Some(Err(format!("AI description failed: {error}"))),
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_string();
        let base = self.base_name(cx);
        if title.is_empty() || base.is_empty() {
            self.result = Some(Err("Fill in the base branch and the title".to_string()));
            cx.notify();
            return;
        }
        let body = self.body.read(cx).value().to_string();
        let (top, draft) = (self.top.clone(), self.draft);
        self.creating = true;
        self.result = None;
        cx.notify();
        let task = cx.spawn_in(window, async move |this, cx| {
            let created = cx.background_executor().spawn(async move { git_assist::create_pull_request(&top, &base, &title, &body, draft) }).await;
            let _ = this.update(cx, |this, cx| {
                this.creating = false;
                if let (Ok(url), Some(owner)) = (&created, &this.owner) {
                    owner.link(&this.top, url);
                }
                this.result = Some(created);
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn render_field(&self, label: &'static str, field: impl IntoElement, cx: &App) -> impl IntoElement {
        v_flex().gap_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().muted_foreground).child(label)).child(field)
    }

    fn render_result(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let card = v_flex().gap_2().p_3().rounded(theme.radius).border_1();
        match self.result.clone()? {
            Err(message) => Some(card.border_color(theme.danger).bg(theme.danger.opacity(0.1)).child(div().text_sm().text_color(theme.danger).child(message)).into_any_element()),
            Ok(url) => {
                let url_to_open = url.clone();
                let url_to_copy = url.clone();
                Some(
                    card.border_color(theme.success)
                        .bg(theme.success.opacity(0.1))
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Pull request created"))
                        .child(div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(url))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Button::new("pr-open").primary().icon(ui::mirai_icon("external-link")).label("Open").on_click(move |_, _, cx| cx.open_url(&url_to_open)))
                                .child(Button::new("pr-copy").outline().icon(ui::mirai_icon("copy")).label("Copy link").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(url_to_copy.clone())))),
                        )
                        .into_any_element(),
                )
            }
        }
    }
}

impl Render for PrView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let writing = self.writing;
        let ai_button = Button::new("pr-write-ai")
            .ghost()
            .icon(ui::mirai_icon("sparkle"))
            .label(if writing { "Writing\u{2026}" } else { "Write with AI" })
            .disabled(writing)
            .on_click(cx.listener(|this, _, window, cx| this.write_with_ai(window, cx)));
        let body_header = h_flex()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child("Description"))
            .children(writing.then(|| ui::spinner(theme.primary)))
            .child(ai_button);
        let draft_row = h_flex()
            .gap_2()
            .items_center()
            .child(Switch::new("pr-draft").checked(self.draft).on_click(cx.listener(|this, on: &bool, _, cx| {
                agent::sounds::play(agent::sounds::Sound::Toggle);
                this.draft = *on;
                cx.notify();
            })))
            .child(div().text_sm().child("Open as draft"));
        let base_field = self.render_field("Base branch", Input::new(&self.base), cx);
        let title_field = self.render_field("Title", Input::new(&self.title), cx);
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(base_field)
            .child(title_field)
            .child(v_flex().gap_1().child(body_header).child(Textarea::new(&self.body)))
            .child(draft_row)
            .when_some(self.render_result(cx), |column, result| column.child(result))
    }
}

struct PrFooter {
    view: Entity<PrView>,
}

impl Render for PrFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (creating, created) = {
            let view = self.view.read(cx);
            (view.creating, matches!(view.result, Some(Ok(_))))
        };
        let view = self.view.clone();
        h_flex().size_full().px_4().gap_2().items_center().justify_end().child(
            Button::new("pr-create")
                .primary()
                .label(if creating { "Creating\u{2026}" } else { "Create pull request" })
                .disabled(creating || created)
                .on_click(move |_, window, cx| view.update(cx, |view, cx| view.create(window, cx))),
        )
    }
}

impl MiraiWindow {
    /// Checks off the UI thread that the repo is on GitHub and `gh` is ready, then opens the drawer.
    pub(crate) fn offer_pull_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.git_panel.read(cx).repo_top() else { return };
        cx.spawn_in(window, async move |this, cx| {
            let offer = cx.background_executor().spawn(async move { check_offer(top) }).await;
            let _ = this.update_in(cx, |this, window, cx| match offer {
                PrOffer::Skip => {}
                PrOffer::Notice(message) => {
                    this.hub.read().notice = Some(message);
                    cx.notify();
                }
                PrOffer::Ready { top, branch, base, title } => this.open_pull_request_drawer(top, branch, base, title, window, cx),
            });
        })
        .detach();
    }

    fn open_pull_request_drawer(&mut self, top: PathBuf, branch: String, base: String, title: String, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.thread_for_folder(&top).map(|thread_id| PrOwner { hub: self.hub.clone(), thread_id, branch: branch.clone() });
        let view = cx.new(|cx| PrView::new(top, base, title, owner, window, cx));
        let footer = cx.new(|cx| {
            cx.observe(&view, |_, _, cx| cx.notify()).detach();
            PrFooter { view: view.clone() }
        });
        let drawer = Drawer::new("Create pull request".into(), branch, view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
    }
}
