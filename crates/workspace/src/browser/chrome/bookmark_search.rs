//! "Search bookmarks…": a small popup with a search field and the matching bookmarks; a click opens one.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser::library::Bookmark;

const MAX_RESULTS: usize = 12;

fn matching(bookmarks: &[Bookmark], query: &str) -> Vec<Bookmark> {
    let query = query.trim().to_lowercase();
    bookmarks.iter().filter(|bookmark| query.is_empty() || bookmark.title.to_lowercase().contains(&query) || bookmark.url.to_lowercase().contains(&query)).take(MAX_RESULTS).cloned().collect()
}

impl MiraiWindow {
    pub(super) fn open_bookmark_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bookmarks = self.browser_shared.library.bookmarks.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search bookmarks"));
        input.read(cx).focus_handle(cx).focus(window, cx);
        cx.subscribe_in(&input, window, |_, _, event: &InputEvent, window, _| {
            if matches!(event, InputEvent::Change) {
                window.refresh();
            }
        })
        .detach();
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let query = input.read(cx).value().to_string();
            let theme = cx.theme().clone();
            let hover_fill = ::theme::palette(cx).menu_hover;
            let rows: Vec<AnyElement> = matching(&bookmarks, &query)
                .into_iter()
                .enumerate()
                .map(|(index, bookmark)| {
                    let (view, url) = (view.clone(), bookmark.url.clone());
                    let label = if bookmark.title.trim().is_empty() { bookmark.url.clone() } else { bookmark.title.clone() };
                    div()
                        .id(("bookmark-search-row", index))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(ui::kit::tokens::radius_md())
                        .cursor_pointer()
                        .hover(move |row| row.bg(hover_fill))
                        .child(div().truncate().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.foreground).child(label))
                        .child(div().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(bookmark.url))
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            view.update(cx, |this, cx| {
                                this.browser_navigate(url.clone(), cx);
                            });
                        })
                        .into_any_element()
                })
                .collect();
            let empty = rows.is_empty().then(|| div().px_2().py_1().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("No bookmarks found"));
            dialog.title("Search bookmarks").w(px(420.)).child(Input::new(&input).h(px(28.))).child(v_flex().mt_2().max_h(px(360.)).overflow_hidden().children(rows).children(empty))
        });
    }
}
