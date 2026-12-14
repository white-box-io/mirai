//! The Outline: symbols of the shown file in a narrow list beside the editor (or in a drawer when space is tight).

use gpui_kit::component::scroll::ScrollableElement as _;
use editor_pane::symbols::Symbol;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crate::drawer::Drawer;
use crate::keymap::ToggleOutline;
use crate::MiraiWindow;

pub(crate) const OUTLINE_WIDTH: Pixels = px(220.);
const NARROW_EDITOR_BELOW: f32 = 700.;
const TYPING_PAUSE: Duration = Duration::from_millis(400);

type JumpTo = Rc<dyn Fn(u32, &mut Window, &mut App)>;

pub(crate) struct OutlineView {
    symbols: Vec<Symbol>,
    stamp: Option<(PathBuf, usize)>,
    cursor_line: u32,
    loading: bool,
    jump: JumpTo,
    task: Option<Task<()>>,
}

impl OutlineView {
    fn new(jump: JumpTo) -> Self {
        Self { symbols: Vec::new(), stamp: None, cursor_line: 0, loading: false, jump, task: None }
    }

    /// Called when the shown file, its length or the cursor line may have changed.
    fn is_stale(&self, stamp: &Option<(PathBuf, usize, u32)>) -> bool {
        let current = stamp.as_ref().map(|(path, length, _)| (path.clone(), *length));
        self.stamp != current
    }

    fn sync(&mut self, stamp: Option<(PathBuf, usize, u32)>, job: Option<editor_pane::symbols::SymbolJob>, cx: &mut Context<Self>) {
        let Some((path, length, line)) = stamp else {
            if self.stamp.take().is_some() {
                self.symbols.clear();
                cx.notify();
            }
            return;
        };
        if self.cursor_line != line {
            self.cursor_line = line;
            cx.notify();
        }
        let next = Some((path, length));
        if self.stamp == next {
            return;
        }
        let same_file = self.stamp.as_ref().map(|(path, _)| path) == next.as_ref().map(|(path, _)| path);
        self.stamp = next;
        if !same_file {
            self.symbols.clear();
        }
        let Some(job) = job else { return };
        self.loading = true;
        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            let symbols = cx.background_executor().spawn(async move { job.run() }).await;
            let _ = this.update(cx, |view, cx| {
                view.symbols = symbols;
                view.loading = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn current_index(&self) -> Option<usize> {
        self.symbols.iter().rposition(|symbol| symbol.line <= self.cursor_line)
    }
}

impl Render for OutlineView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let current = self.current_index();
        let message = if self.symbols.is_empty() { Some(if self.loading { "Reading symbols…" } else { "No symbols" }) } else { None };
        let rows = self.symbols.iter().enumerate().map(|(index, symbol)| {
            let line = symbol.line;
            h_flex()
                .id(("outline-row", index))
                .h(px(24.))
                .w_full()
                .flex_none()
                .pr_2()
                .pl(px(8. + f32::from(symbol.depth) * 10.))
                .gap_2()
                .items_center()
                .cursor_pointer()
                .text_sm()
                .when(current == Some(index), |row| row.bg(theme.list_active).font_weight(FontWeight::SEMIBOLD))
                .hover(|style| style.bg(theme.list_hover))
                .child(div().flex_1().min_w_0().truncate().child(symbol.name.clone()))
                .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(symbol.kind))
                .on_click(cx.listener(move |view, _, window, cx| (view.jump.clone())(line, window, cx)))
        });
        v_flex()
            .id("outline-list")
            .size_full()
            .bg(theme.sidebar)
            .overflow_y_scrollbar()
            .children(message.map(|text| div().p_3().text_xs().text_color(theme.muted_foreground).child(text)))
            .children(rows)
    }
}

impl MiraiWindow {
    fn ensure_outline(&mut self, cx: &mut Context<Self>) -> Entity<OutlineView> {
        if let Some(outline) = &self.outline {
            return outline.clone();
        }
        let mirai = cx.entity().downgrade();
        let jump: JumpTo = Rc::new(move |line, window, cx| {
            let _ = mirai.update(cx, |this, cx| {
                this.close_outline_drawer(cx);
                this.editor_pane.update(cx, |pane, cx| pane.go_to_line(line, 1, window, cx));
            });
        });
        let outline = cx.new(|_| OutlineView::new(jump));
        self.outline = Some(outline.clone());
        outline
    }

    fn close_outline_drawer(&mut self, cx: &mut Context<Self>) {
        if self.outline_in_drawer {
            self.outline_in_drawer = false;
            self.close_drawer(cx);
        }
    }

    pub(crate) fn outline_is_open(&self) -> bool {
        self.outline_open
    }

    pub(crate) fn on_toggle_outline(&mut self, _: &ToggleOutline, window: &mut Window, cx: &mut Context<Self>) {
        if self.outline_open {
            self.outline_open = false;
            cx.notify();
            return;
        }
        let outline = self.ensure_outline(cx);
        self.sync_outline(cx);
        if crate::editor_header::editor_width() < NARROW_EDITOR_BELOW {
            self.outline_in_drawer = true;
            self.open_drawer(Drawer::new("Outline".into(), String::new(), outline.into(), cx), window, cx);
        } else {
            self.outline_open = true;
            cx.notify();
        }
    }

    /// Feeds the outline the shown file; cheap when nothing changed.
    pub(crate) fn sync_outline(&mut self, cx: &mut Context<Self>) {
        let Some(outline) = self.outline.clone() else { return };
        let stamp = self.editor_pane.read(cx).outline_stamp(cx);
        let pane = self.editor_pane.clone();
        let job = outline.read(cx).is_stale(&stamp).then(|| pane.read(cx).symbol_job(cx)).flatten();
        outline.update(cx, |view, cx| view.sync(stamp, job, cx));
    }

    pub(crate) fn render_outline_column(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.outline_open {
            return None;
        }
        let outline = self.ensure_outline(cx);
        self.sync_outline(cx);
        let border = ui::synara::inset_border(cx);
        Some(div().w(OUTLINE_WIDTH).flex_none().h_full().border_l_1().border_color(border).child(outline).into_any_element())
    }
}
