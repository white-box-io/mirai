//! The Browser pane's own tab strip: square tabs edge to edge, the open one on the toolbar colour with a
//! blue line on top. Site icon, title, a sound icon that mutes, a close x, a "+" right after the last tab.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use super::tab_menu::{TabMenuState, browser_tab_menu};
use crate::MiraiWindow;

const BROWSER_TABS_STRIP: &str = "browser-tabs";
const PINNED_TAB_WIDTH: Pixels = px(40.);

pub(super) const STRIP_HEIGHT: f32 = 34.;
const TAB_WIDTH: Pixels = px(208.);
const TAB_MIN_WIDTH: Pixels = px(96.);
const ACTIVE_LINE: Pixels = px(2.);
const FAVICON_SIZE: Pixels = px(14.);

struct TabView {
    id: u32,
    title: String,
    favicon: Option<std::sync::Arc<Image>>,
    playing_audio: bool,
    muted: bool,
    loading: bool,
    asleep: bool,
    pinned: bool,
}

impl MiraiWindow {
    fn browser_tab_views(&mut self) -> Vec<TabView> {
        self.browser_tab_ids()
            .into_iter()
            .filter_map(|id| {
                let browser = self.browsers.get(&id)?;
                let url = browser.saved_url();
                let known_title = browser.title.trim().is_empty().then(|| self.browser_shared.library.title_for(&url)).flatten();
                let favicon = browser.favicon.clone().or_else(|| self.browser_shared.sites.icon_for(&url));
                let title = known_title.or_else(|| browser.page_label()).unwrap_or_else(|| "New tab".to_string());
                Some(TabView {
                    id,
                    title: if browser.agent_profile { format!("Agent: {title}") } else { title },
                    favicon,
                    playing_audio: browser.playing_audio,
                    muted: browser.muted,
                    loading: browser.loading,
                    asleep: browser.suspended || browser.engine.is_none(),
                    pinned: self.browser_tab_is_pinned(id),
                })
            })
            .collect()
    }

    fn render_site_icon(tab: &TabView, color: Hsla) -> AnyElement {
        if tab.loading {
            return svg().path("mirai-icons/loader.svg").size(FAVICON_SIZE).flex_none().text_color(color).into_any_element();
        }
        match &tab.favicon {
            Some(image) => img(image.clone()).size(FAVICON_SIZE).flex_none().into_any_element(),
            None => ui::mirai_icon("globe").size(FAVICON_SIZE).text_color(color).into_any_element(),
        }
    }

    fn render_tab_close(&self, id: u32, active: bool, cx: &mut Context<Self>) -> Button {
        let dim = if active { cx.theme().muted_foreground } else { cx.theme().muted_foreground.opacity(0.55) };
        Button::new(("browser-tab-close", id))
            .ghost()
            .with_size(px(20.))
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-close-tab").size(px(13.)).text_color(dim))
            .tooltip("Close tab (Ctrl+W)")
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.close_browser_tab(id, cx);
            }))
    }

    fn render_browser_tab(&self, tab: TabView, active: bool, (position, count): (usize, usize), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let color = if active { tokens::foreground(cx) } else { theme.muted_foreground };
        let id = tab.id;
        let sound = (tab.playing_audio || tab.muted).then(|| {
            Button::new(("browser-tab-sound", id))
                .ghost()
                .with_size(px(20.))
                .rounded(tokens::button_radius())
                .icon(ui::mirai_icon(if tab.muted { "browser-muted" } else { "browser-sound" }).size(px(13.)).text_color(color))
                .tooltip(if tab.muted { "Unmute this tab" } else { "Mute this tab" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.browser_toggle_mute(id, cx);
                }))
        });
        let close = self.render_tab_close(id, active, cx);
        let pinned = tab.pinned;
        let menu_state = TabMenuState { id, pinned, muted: tab.muted, is_last: position + 1 == count, is_only: count == 1 };
        let view = cx.entity();
        let shell = ui::draggable_tab(h_flex().id(("browser-tab", id)), BROWSER_TABS_STRIP, position, tab.title.clone())
            .on_drop(cx.listener(move |this, dragged: &ui::DraggedTab, _, cx| {
                if dragged.strip == BROWSER_TABS_STRIP {
                    this.reorder_browser_tab(dragged.index, position, cx);
                }
            }))
            .h_full()
            .flex_none()
            .items_center()
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .text_color(color)
            .relative()
            .when(pinned, |tab| tab.w(PINNED_TAB_WIDTH).justify_center())
            .when(!pinned, |tab| tab.w(TAB_WIDTH).min_w(TAB_MIN_WIDTH).flex_shrink(1.).pl_3().pr_1().gap_2())
            .when(active, |tab| tab.bg(theme.background))
            .when(!active, |tab| tab.hover(|tab| tab.bg(theme.secondary_hover)))
            .when(active, |tab| tab.child(div().absolute().top_0().left_0().right_0().h(ACTIVE_LINE).bg(theme.primary)))
            .when(tab.asleep && !active, |tab| tab.opacity(0.7))
            .tooltip({
                let title = tab.title.clone();
                move |window, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(window, cx)
            })
            .child(Self::render_site_icon(&tab, color))
            .when(!pinned, |tab_shell| {
                tab_shell
                    .child(div().flex_1().min_w_0().truncate().child(tab.title))
                    .children(sound)
                    .child(div().flex_none().child(close))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.select_browser_tab(id, cx)))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_browser_tab(id, cx)));
        shell.context_menu(move |popup, _, _| browser_tab_menu(popup, &view, &menu_state)).into_any_element()
    }

    pub(crate) fn render_browser_tab_strip(&mut self, active_id: u32, cx: &mut Context<Self>) -> AnyElement {
        let views = self.browser_tab_views();
        let count = views.len();
        let active_position = views.iter().position(|tab| tab.id == active_id);
        let mut tabs: Vec<AnyElement> = Vec::new();
        for (position, tab) in views.into_iter().enumerate() {
            let active = tab.id == active_id;
            tabs.push(self.render_browser_tab(tab, active, (position, count), cx));
            let touches_active = active || active_position == Some(position + 1);
            if position + 1 < count && !touches_active {
                tabs.push(div().w(px(1.)).h_full().flex_none().bg(tokens::border_light(cx)).into_any_element());
            }
        }
        let new_tab = Button::new("browser-new-tab")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-new-tab").size(px(17.)).text_color(cx.theme().muted_foreground))
            .tooltip("New tab (Ctrl+T)")
            .on_click(cx.listener(|this, _, window, cx| this.new_browser_tab(None, window, cx)));
        h_flex()
            .h(px(STRIP_HEIGHT))
            .w_full()
            .flex_none()
            .items_center()
            .bg(cx.theme().muted)
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(h_flex().id("browser-tabs").h_full().min_w_0().flex_shrink(1.).items_center().overflow_x_scroll().children(tabs).child(div().flex_none().px_1().child(new_tab)))
            .into_any_element()
    }
}
