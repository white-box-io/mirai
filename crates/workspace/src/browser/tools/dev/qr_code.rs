//! Open on your phone: a QR code of this page to scan, copy the address, or download the code as a PNG
//! (saved in Downloads/Mirai, like full-page screenshots). A localhost address becomes this PC's network
//! address, so a local dev server opens on a phone on the same Wi-Fi.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::close_footer;
use super::phone_url::{network_address, with_network_host};
use super::qr_matrix::{QrRows, qr_rows};
use crate::MiraiWindow;
use crate::browser::tools::everyday::screenshot::saved_dialog;
use crate::browser::tools::everyday::screenshot_files::{screenshot_folder, site_name};
use crate::window_notices::NoticeExt as _;

const PICTURE_SIZE: f32 = 320.;
const QUIET_ZONE: usize = 2;
/// The downloaded PNG: 12 px per module and the standard 4-module white border, so phones read it from print too.
const PNG_MODULE: u32 = 12;
const PNG_QUIET_ZONE: usize = 4;

/// The code as a black-on-white PNG.
pub(super) fn qr_png(code: &QrRows) -> Result<Vec<u8>, String> {
    let side = (code.width + PNG_QUIET_ZONE * 2) as u32 * PNG_MODULE;
    let mut picture = image::GrayImage::from_pixel(side, side, image::Luma([255]));
    for (row_index, runs) in code.rows.iter().enumerate() {
        let top = (row_index + PNG_QUIET_ZONE) as u32 * PNG_MODULE;
        for (start, length) in runs {
            let left = (start + PNG_QUIET_ZONE) as u32 * PNG_MODULE;
            for y in top..top + PNG_MODULE {
                for x in left..left + *length as u32 * PNG_MODULE {
                    picture.put_pixel(x, y, image::Luma([0]));
                }
            }
        }
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, image::ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok(bytes.into_inner())
}

fn qr_file_name(url: &str, now: chrono::NaiveDateTime) -> String {
    format!("qr-{}-{}.png", site_name(url), now.format("%Y%m%d-%H%M%S"))
}

fn save_qr_png(code: &QrRows, url: &str) -> Result<PathBuf, String> {
    let bytes = qr_png(code)?;
    let folder = screenshot_folder().ok_or("no Downloads folder found")?;
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let path = folder.join(qr_file_name(url, chrono::Local::now().naive_local()));
    std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
    Ok(path)
}

/// The address for the phone, and a note when localhost was swapped or could not be.
fn phone_address(url: &str) -> (String, Option<String>) {
    let loopback = with_network_host(url, std::net::IpAddr::from([127, 0, 0, 1])).is_some();
    if !loopback {
        return (url.to_string(), None);
    }
    match network_address().and_then(|address| with_network_host(url, address)) {
        Some(phone_url) => (phone_url, Some("localhost is replaced with this PC's network address. The phone must be on the same Wi-Fi, and the server must listen on all addresses (0.0.0.0).".to_string())),
        None => (url.to_string(), Some("This PC has no network address, so a phone cannot reach localhost.".to_string())),
    }
}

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
        let Some(page_url) = self.browsers.get(&id).map(|browser| browser.url.clone()).filter(|url| url.starts_with("http")) else {
            self.hub.read_notice("Open a web page first".to_string());
            return;
        };
        let (url, note) = phone_address(&page_url);
        let code = Rc::new(qr_rows(&url));
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let muted = cx.theme().muted_foreground;
            let body = match code.as_ref() {
                Ok(code) => v_flex().gap_3().items_center().child(qr_picture(code)).into_any_element(),
                Err(message) => div().text_size(ui::kit::tokens::text_ui(cx)).text_color(muted).child(message.clone()).into_any_element(),
            };
            let copied_url = url.clone();
            let copy = Button::new("qr-copy-url").label("Copy URL").outline().h(px(28.)).on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied_url.clone())));
            let (saved_code, saved_url, notice_view) = (code.clone(), url.clone(), view.clone());
            let download = Button::new("qr-download").label("Download PNG").icon(ui::mirai_icon("download")).primary().h(px(28.)).disabled(code.is_err()).on_click(move |_, window, cx| {
                let Ok(code) = saved_code.as_ref() else { return };
                match save_qr_png(code, &saved_url) {
                    Ok(path) => {
                        window.close_dialog(cx);
                        saved_dialog("QR code saved", path, window, cx);
                    }
                    Err(error) => notice_view.update(cx, |this, _| this.hub.read_notice(format!("Could not save the QR code: {error}"))),
                }
            });
            let note = note.clone().map(|note| div().w_full().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(note));
            dialog
                .title("Open on your phone")
                .w(px(440.))
                .child(v_flex().gap_3().items_center().child(body).child(div().w_full().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(url.clone())).children(note).child(h_flex().gap_2().child(download).child(copy)))
                .footer(close_footer())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_png_is_a_square_code_with_a_white_border() {
        let code = qr_rows("https://example.com/").expect("qr");
        let picture = image::load_from_memory(&qr_png(&code).expect("png")).expect("decodes").to_luma8();
        let side = (code.width + PNG_QUIET_ZONE * 2) as u32 * PNG_MODULE;
        assert_eq!(picture.dimensions(), (side, side));
        assert_eq!(picture.get_pixel(0, 0).0, [255], "the border is white");
        let corner = PNG_QUIET_ZONE as u32 * PNG_MODULE;
        assert_eq!(picture.get_pixel(corner, corner).0, [0], "a finder pattern starts the code");
    }

    #[::core::prelude::v1::test]
    fn the_file_name_has_site_and_time() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap().and_hms_opt(20, 1, 2).unwrap();
        assert_eq!(qr_file_name("https://example.com/a", now), "qr-example.com-20261214-200102.png");
    }
}
