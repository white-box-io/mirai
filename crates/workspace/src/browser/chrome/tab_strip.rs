//! The browser tabs of the editor area's tab row: site icon (or globe), title, a sound button that mutes and
//! the x. Pinned tabs show only their icon.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::tabs::{close_button, close_slot, tab_label, tab_shell};
use ui::kit::tokens;

use super::tab_menu::{TabMenuState, browser_tab_menu};
use crate::MiraiWindow;

const BROWSER_TABS_STRIP: &str = "browser-tabs";
const FAVICON_SIZE: Pixels = px(16.);
const SOUND_BUTTON: Pixels = px(20.);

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

    fn render_sound_button(tab: &TabView, cx: &mut Context<Self>) -> Option<Button> {
        let id = tab.id;
        (tab.playing_audio || tab.muted).then(|| {
            Button::new(("browser-tab-sound", id))
                .ghost()
                .with_size(SOUND_BUTTON)
                .rounded(tokens::radius_sm())
                .icon(ui::mirai_icon(if tab.muted { "browser-muted" } else { "browser-sound" }).size(px(14.)))
                .tooltip(if tab.muted { "Unmute this tab" } else { "Mute this tab" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.browser_toggle_mute(id, cx);
                }))
        })
    }

    fn render_browser_tab(&self, tab: TabView, active: bool, (position, count): (usize, usize), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let color = if active { theme.foreground } else { theme.muted_foreground };
        let id = tab.id;
        let group = SharedString::from(format!("browser-tab-{id}"));
        let sound = Self::render_sound_button(&tab, cx);
        let pinned = tab.pinned;
        let menu_state = TabMenuState { id, pinned, muted: tab.muted, is_last: position + 1 == count, is_only: count == 1 };
        let view = cx.entity();
        let close_view = view.clone();
        let on_close = Box::new(move |_: &mut Window, cx: &mut App| close_view.update(cx, |this, cx| this.close_browser_tab(id, cx)));
        let close = close_button(("browser-tab-close", id), "Close tab (Ctrl+W)", &theme, on_close);
        let title = tab.title.clone();
        let shell = ui::draggable_tab(tab_shell(group.clone(), active, &theme), BROWSER_TABS_STRIP, position, tab.title.clone())
            .on_drop(cx.listener(move |this, dragged: &ui::DraggedTab, _, cx| {
                if dragged.strip == BROWSER_TABS_STRIP {
                    this.reorder_browser_tab(dragged.index, position, cx);
                }
            }))
            .group(group.clone())
            .when(tab.asleep && !active, |shell| shell.opacity(0.7))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(window, cx))
            .child(Self::render_site_icon(&tab, color))
            .when(!pinned, |shell| shell.child(tab_label(tab.title, false)).children(sound).child(close_slot(close, active, group, &theme)))
            .on_click(cx.listener(move |this, _, _, cx| this.select_browser_tab(id, cx)))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_browser_tab(id, cx)));
        shell.context_menu(move |popup, _, _| browser_tab_menu(popup, &view, &menu_state)).into_any_element()
    }

    /// One tab per browser, for the editor area's tab row.
    pub(crate) fn render_browser_row_tabs(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let views = self.browser_tab_views();
        let count = views.len();
        let shown = self.dock.active_tab().map(|tab| tab.id).filter(|_| self.page == crate::Page::Thread);
        views.into_iter().enumerate().map(|(position, tab)| {
            let active = shown == Some(tab.id);
            self.render_browser_tab(tab, active, (position, count), cx)
        }).collect()
    }

}
