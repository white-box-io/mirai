//! QR code for this page: scan it with a phone to open the same address.

use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::*;

use super::close_footer;
use super::qr_matrix::{QrRows, qr_rows};
use crate::MiraiWindow;
use crate::window_notices::NoticeExt as _;

const PICTURE_SIZE: f32 = 320.;
const QUIET_ZONE: usize = 2;

fn qr_picture(code: &QrRows) -> Div {
    let modules = code.width + QUIET_ZONE * 2;
    let module_size = (PICTURE_SIZE / modules as f32).floor().clamp(3., 8.);
    let side = modules as f32 * module_size;
    let mut picture = div().relative().flex_none().w(px(side)).h(px(side)).bg(rgb(0xffffff));
    for (row_index, runs) in code.rows.iter().enumerate() {
        for (start, length) in runs {
            let left = (start + QUIET_ZONE) as f32 * module_size;
            let top = (row_index + QUIET_ZONE) as f32 * module_size;
            picture = picture.child(div().absolute().left(px(left)).top(px(top)).w(px(*length as f32 * module_size)).h(px(module_size)).bg(rgb(0x000000)));
        }
    }
    picture
}

impl MiraiWindow {
    pub(crate) fn browser_tool_qr_code(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(url) = self.browsers.get(&id).map(|browser| browser.url.clone()).filter(|url| url.starts_with("http") || url.starts_with("file")) else {
            self.hub.read_notice("Open a web page first".to_string());
            return;
        };
        let code = qr_rows(&url);
        window.open_dialog(cx, move |dialog, _, cx| {
            let muted = cx.theme().muted_foreground;
            let body = match &code {
                Ok(code) => v_flex().gap_3().items_center().child(qr_picture(code)).into_any_element(),
                Err(message) => div().text_sm().text_color(muted).child(message.clone()).into_any_element(),
            };
            let copied_url = url.clone();
            let copy = Button::new("qr-copy-url").label("Copy URL").outline().on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied_url.clone())));
            dialog
                .title("QR code for this page")
                .w(px(440.))
                .child(v_flex().gap_3().items_center().child(body).child(div().w_full().text_xs().text_color(muted).child(url.clone())).child(copy))
                .footer(close_footer())
        });
    }
}
