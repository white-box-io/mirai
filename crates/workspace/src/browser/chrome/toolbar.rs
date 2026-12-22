//! The Browser pane's one-row toolbar: back, forward, reload or stop, the address, Bookmarks, Tools,
//! then device size, Pick, errors, downloads and a "⋯" menu with everything else.
//! Developer tools (F12) and the page tools live in the Tools menu (`browser/tools/menu.rs`).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::browser::library::{CHROME_NAME, EDGE_NAME, browser_has_bookmarks};
use crate::browser_engine::BrowserEngine;
use crate::browser_pane::Device;

pub(crate) const TOOLBAR_HEIGHT: f32 = 44.;
const BROWSER_ICON: Pixels = px(18.);

fn tool_button(id: &'static str, icon: Icon, tooltip: &'static str, cx: &App) -> Button {
    Button::new(id).ghost().with_size(ui::ICON_BUTTON).rounded(tokens::button_radius()).icon(icon.size(BROWSER_ICON).text_color(cx.theme().muted_foreground)).tooltip(tooltip)
}

impl MiraiWindow {
    pub(crate) fn render_browser_toolbar(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(browser) = self.browsers.get(&id) else { return div().into_any_element() };
        let engine = browser.engine.clone();
        let engine_for = |action: fn(&BrowserEngine)| {
            let engine = engine.clone();
            move |_: &ClickEvent, _: &mut Window, _: &mut App| {
                if let Some(engine) = &engine {
                    engine.focus_window();
                    action(engine);
                }
            }
        };
        let loading = browser.loading;
        let can_go_forward = engine.as_ref().is_some_and(|engine| engine.can_go_forward());
        let reload_or_stop = if loading {
            tool_button("browser-stop", ui::mirai_icon("browser-stop"), "Stop loading", cx).on_click(cx.listener(move |this, _, _, cx| this.browser_stop(id, cx)))
        } else {
            tool_button("browser-reload", ui::mirai_icon("browser-reload"), "Reload (F5)", cx).on_click(engine_for(|engine| engine.reload()))
        };
        h_flex()
            .h(px(TOOLBAR_HEIGHT))
            .w_full()
            .flex_none()
            .px_2()
            .gap_1()
            .items_center()
            .bg(cx.theme().background)
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(tool_button("browser-back", ui::mirai_icon("browser-back"), "Back", cx).on_click(engine_for(|engine| engine.go_back())))
            .child(tool_button("browser-forward", ui::mirai_icon("browser-forward"), "Forward", cx).disabled(!can_go_forward).on_click(engine_for(|engine| engine.go_forward())))
            .child(reload_or_stop)
            .child(self.render_address_field(id, window, cx))
            .children(self.render_zoom_reset(id, cx))
            .child(self.render_bookmarks_button(id, cx))
            .child(self.render_tools_button(id, cx))
            .child(self.render_device_menu(id, cx))
            .child(self.render_pick_button(id, cx))
            .child(self.render_errors_button(id, cx))
            .children(self.render_downloads_menu(cx))
            .child(div().w(px(1.)).h(px(20.)).flex_none().mx_1().bg(tokens::border_light(cx)))
            .child(self.render_more_menu(id, cx))
            .into_any_element()
    }

    /// The zoom level, only when not 100%; a click resets it.
    fn render_zoom_reset(&mut self, id: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let label = self.browser_zoom_label(id)?;
        let button = Button::new("browser-zoom")
            .ghost()
            .xsmall()
            .h(ui::ICON_BUTTON)
            .px_1p5()
            .rounded(tokens::button_radius())
            .label(label)
            .tooltip("Zoom for this site. Click to reset (Ctrl+0)")
            .on_click(cx.listener(move |this, _, _, cx| this.browser_zoom(id, None, cx)));
        Some(button.into_any_element())
    }

    fn render_device_menu(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let device = self.browsers.get(&id).map(|browser| browser.device).unwrap_or(Device::Responsive);
        let view = cx.entity();
        Button::new("browser-device")
            .ghost()
            .map(|button| if device == Device::Responsive { button.with_size(ui::ICON_BUTTON) } else { button.xsmall().h(ui::ICON_BUTTON).px_1p5() })
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-devices").size(BROWSER_ICON).text_color(cx.theme().muted_foreground))
            .when(device != Device::Responsive, |button| button.label(device.label()))
            .tooltip("Page width")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let mut menu = menu;
                for option in Device::ALL {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(option.tooltip()).checked(option == device).on_click(move |_, _, cx| view.update(cx, |this, cx| this.browser_set_device(id, option, cx))));
                }
                ui::picker_menu(menu)
            })
            .into_any_element()
    }

    fn render_pick_button(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let picking = self.browsers.get(&id).is_some_and(|browser| browser.picking);
        tool_button("browser-pick", ui::mirai_icon("browser-pick"), "Pick an element and send it to the chat", cx)
            .selected(picking)
            .on_click(cx.listener(move |this, _, _, cx| this.browser_toggle_pick(id, cx)))
            .into_any_element()
    }

    fn render_errors_button(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let (error_count, errors_open) = self.browsers.get(&id).map(|browser| (browser.errors.len(), browser.errors_open)).unwrap_or_default();
        let color = if error_count > 0 { cx.theme().danger } else { cx.theme().muted_foreground };
        Button::new("browser-errors")
            .ghost()
            // With a count it grows wider, but keeps the other icons' height.
            .map(|button| if error_count > 0 { button.h(ui::ICON_BUTTON).px_1p5().label(error_count.to_string()) } else { button.with_size(ui::ICON_BUTTON) })
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-errors").size(BROWSER_ICON).text_color(color))
            .tooltip("Console and network errors")
            .selected(errors_open)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(browser) = this.browsers.get_mut(&id) {
                    browser.errors_open = !browser.errors_open;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// Shown once anything was downloaded: each file with its progress; click opens it or cancels it.
    fn render_downloads_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let downloads = self.browser_shared.downloads.clone();
        if downloads.is_empty() {
            return None;
        }
        let running = downloads.iter().any(|download| download.finished.is_none());
        let view = cx.entity();
        let color = if running { cx.theme().primary } else { cx.theme().muted_foreground };
        let button = Button::new("browser-downloads")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-download").size(BROWSER_ICON).text_color(color))
            .tooltip("Downloads")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let mut menu = menu.min_w(px(280.)).max_h(px(480.)).scrollable(true);
                for download in &downloads {
                    menu = super::downloads_menu::add_download_items(menu, download, &view);
                }
                let folder = downloads.first().and_then(|download| std::path::Path::new(&download.path).parent().map(|folder| folder.to_path_buf()));
                let clear_view = view.clone();
                menu = menu.separator();
                if let Some(folder) = folder {
                    menu = menu.item(PopupMenuItem::new("Open downloads folder").on_click(move |_, _, cx| cx.open_with_system(&folder)));
                }
                ui::picker_menu(menu.item(PopupMenuItem::new("Clear finished").on_click(move |_, _, cx| clear_view.update(cx, |this, cx| this.browser_clear_downloads(cx)))))
            });
        Some(button.into_any_element())
    }

    fn render_more_menu(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let reload_on_save = self.browser_shared.reload_on_save;
        let muted = self.browsers.get(&id).is_some_and(|browser| browser.muted);
        let zoom_percent = self.browsers.get(&id).and_then(|browser| browser.engine.as_ref()).map(|engine| (engine.zoom() * 100.).round() as i32).unwrap_or(100);
        let can_reopen = !self.browser_shared.closed_urls.is_empty();
        let blocking_ads = crate::browser_engine::ad_block::is_blocking();
        let site = self.browser_site(id);
        let has_site = site.is_some();
        let permissions_site = site.clone();
        Button::new("browser-more")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .rounded(tokens::button_radius())
            .icon(ui::mirai_icon("browser-more").size(BROWSER_ICON).text_color(cx.theme().muted_foreground))
            .tooltip("More")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                // Read when the menu opens, not on every frame of the toolbar: these look at files on disk.
                let has_chrome = browser_has_bookmarks(CHROME_NAME);
                let has_edge = browser_has_bookmarks(EDGE_NAME);
                let agents_use_my_logins = agent::store::load_preferences().browser_agents_use_my_logins;
                let save_passwords = crate::browser_engine::saved_passwords::passwords_wanted();
                let site_allows_ads = permissions_site.as_deref().is_some_and(crate::browser_engine::ad_allowlist::site_allows_ads);
                let max_live_tabs = crate::browser_pane::max_live_tabs();
                let act = |label: String, work: Box<dyn Fn(&mut MiraiWindow, &mut Window, &mut Context<MiraiWindow>)>| {
                    let view = view.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| work(this, window, cx)))
                };
                let mut menu: PopupMenu = menu
                    .item(act("New tab  (Ctrl+T)".into(), Box::new(|this, window, cx| this.new_browser_tab(None, window, cx))))
                    .item(act("Reopen closed tab  (Ctrl+Shift+T)".into(), Box::new(move |this, window, cx| this.on_browser_shortcut(id, "ctrl+shift+t", window, cx))).disabled(!can_reopen))
                    .item(act("Find in page  (Ctrl+F)".into(), Box::new(move |this, window, cx| this.open_find_bar(id, window, cx))))
                    .item(act("Print or save as PDF  (Ctrl+P)".into(), Box::new(move |this, _, _| this.browser_print(id))))
                    .item(act("Reader mode".into(), Box::new(move |this, _, _| this.browser_toggle_reader(id))))
                    .item(act("Translate page".into(), Box::new(move |this, _, _| this.browser_translate_page(id))))
                    .item(act("Show original".into(), Box::new(move |this, _, _| this.browser_show_original(id))))
                    .item(act(crate::browser_pane::language_menu_label(), Box::new(|this, _, cx| this.browser_cycle_translate_language(cx))))
                    .item(act("Block ads and trackers".into(), Box::new(|this, _, cx| this.browser_toggle_ad_block(cx))).checked(blocking_ads))
                    .item(act("Allow ads on this site".into(), Box::new(move |this, _, cx| this.browser_toggle_site_ads(id, cx))).checked(site_allows_ads).disabled(!has_site))
                    .separator()
                    .item(act(format!("Zoom in ({zoom_percent}%)"), Box::new(move |this, _, cx| this.browser_zoom(id, Some(0.1), cx))))
                    .item(act("Zoom out".into(), Box::new(move |this, _, cx| this.browser_zoom(id, Some(-0.1), cx))))
                    .item(act("Reset zoom".into(), Box::new(move |this, _, cx| this.browser_zoom(id, None, cx))))
                    .item(act(if muted { "Unmute tab".into() } else { "Mute tab".into() }, Box::new(move |this, _, cx| this.browser_toggle_mute(id, cx))))
                    .separator()
                    .item(act(format!("Max live tabs: {max_live_tabs}  (click to change)"), Box::new(|this, _, cx| this.browser_cycle_max_live_tabs(cx))))
                    .item(act("Reload when a project file is saved".into(), Box::new(|this, _, cx| this.browser_toggle_reload_on_save(cx))).checked(reload_on_save))
                    .item(act("Open in external browser".into(), Box::new(move |this, _, cx| this.browser_open_external(id, cx))))
                    .separator()
                    .item(act("History  (Ctrl+H)".into(), Box::new(move |this, window, cx| this.on_browser_shortcut(id, "ctrl+h", window, cx))))
                    .item(act("Downloads  (Ctrl+J)".into(), Box::new(move |this, window, cx| this.on_browser_shortcut(id, "ctrl+j", window, cx))))
                    .item(act("Clear browsing data...".into(), Box::new(move |this, _, cx| this.ask_clear_browsing_data(id, cx))))
                    .separator()
                    .item(act("Import from Chrome".into(), Box::new(|this, _, cx| this.import_bookmarks_from_browser(CHROME_NAME, cx))).disabled(!has_chrome))
                    .item(act("Import from Edge".into(), Box::new(|this, _, cx| this.import_bookmarks_from_browser(EDGE_NAME, cx))).disabled(!has_edge))
                    .separator()
                    .item(act("Agents use my logins".into(), Box::new(|this, _, cx| this.browser_toggle_agents_use_my_logins(cx))).checked(agents_use_my_logins))
                    .item(act("Save passwords".into(), Box::new(|this, _, cx| this.browser_toggle_save_passwords(cx))).checked(save_passwords));
                menu = super::site_permissions_menu::site_permissions_item(menu, &view, permissions_site.clone(), window, cx);
                ui::picker_menu(menu.max_h(px(520.)).scrollable(true))
            })
            .into_any_element()
    }
}
