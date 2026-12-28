//! Paged binary hex viewer: reads only the visible 4 KB slice via seek so huge binaries stay tiny in RAM.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::toolbar::{format_file_size, render_toolbar};
use crate::view::MediaView;

pub const PAGE_BYTES: u64 = 4096;
const BYTES_PER_ROW: usize = 16;

#[derive(Clone, Debug)]
pub struct HexPage {
    pub offset: u64,
    pub total_bytes: u64,
    pub bytes: Vec<u8>,
}

pub fn read_page(path: &Path, offset: u64) -> Result<HexPage, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let total_bytes = file.metadata().map_err(|error| error.to_string())?.len();
    let max_offset = total_bytes.saturating_sub(1) / PAGE_BYTES * PAGE_BYTES;
    let aligned = (offset / PAGE_BYTES * PAGE_BYTES).min(max_offset);
    file.seek(SeekFrom::Start(aligned)).map_err(|error| error.to_string())?;
    let mut buf = vec![0u8; PAGE_BYTES as usize];
    let mut read_total = 0;
    while read_total < buf.len() {
        let n = file.read(&mut buf[read_total..]).map_err(|error| error.to_string())?;
        if n == 0 {
            break;
        }
        read_total += n;
    }
    buf.truncate(read_total);
    Ok(HexPage { offset: aligned, total_bytes, bytes: buf })
}

pub fn format_hex_row(offset: u64, chunk: &[u8]) -> (String, String, String) {
    let addr = format!("{offset:08X}");
    let mut hex = String::with_capacity(BYTES_PER_ROW * 3 + 2);
    let mut ascii = String::with_capacity(BYTES_PER_ROW);
    for idx in 0..BYTES_PER_ROW {
        if idx == 8 {
            hex.push(' ');
        }
        if let Some(&byte) = chunk.get(idx) {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02X} ");
            ascii.push(if (0x20..=0x7E).contains(&byte) { byte as char } else { '.' });
        } else {
            hex.push_str("   ");
        }
    }
    (addr, hex, ascii)
}

pub struct HexState {
    path: PathBuf,
    offset: u64,
    page: Option<Result<HexPage, String>>,
}

impl HexState {
    pub fn new(path: PathBuf, window: &mut Window, cx: &mut Context<MediaView>) -> Self {
        let mut state = Self { path, offset: 0, page: None };
        state.spawn_read(window, cx);
        state
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<MediaView>) {
        self.spawn_read(window, cx);
    }

    fn spawn_read(&mut self, window: &mut Window, cx: &mut Context<MediaView>) {
        let path = self.path.clone();
        let offset = self.offset;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(async move { read_page(&path, offset) }).await;
            let _ = this.update(cx, |view, cx| {
                view.set_hex_page(result);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_page(&mut self, result: Result<HexPage, String>) {
        if let Ok(page) = &result {
            self.offset = page.offset;
        }
        self.page = Some(result);
    }

    fn total_bytes(&self) -> u64 {
        self.page.as_ref().and_then(|res| res.as_ref().ok()).map(|page| page.total_bytes).unwrap_or(0)
    }

    fn last_offset(&self) -> u64 {
        self.total_bytes().saturating_sub(1) / PAGE_BYTES * PAGE_BYTES
    }

    fn go_to(&mut self, offset: u64, window: &mut Window, cx: &mut Context<MediaView>) {
        let next = offset.min(self.last_offset()) / PAGE_BYTES * PAGE_BYTES;
        if next != self.offset {
            self.offset = next;
            self.spawn_read(window, cx);
            cx.notify();
        }
    }

    fn copy_page_hex(&self, cx: &mut Context<MediaView>) {
        let Some(Ok(page)) = &self.page else { return };
        let text: String = page
            .bytes
            .chunks(BYTES_PER_ROW)
            .enumerate()
            .map(|(row_idx, chunk)| {
                let (addr, hex, ascii) = format_hex_row(page.offset + (row_idx * BYTES_PER_ROW) as u64, chunk);
                format!("{addr}: {hex} |{ascii}|")
            })
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    pub fn render(&self, cx: &mut Context<MediaView>) -> AnyElement {
        let theme = cx.theme();
        let subtitle = self.page.as_ref().and_then(|res| res.as_ref().ok()).map(|page| {
            let end = page.offset + page.bytes.len() as u64;
            format!("{} \u{2022} 0x{:08X}..0x{:08X}", format_file_size(page.total_bytes), page.offset, end)
        });
        let can_prev = self.offset > 0;
        let can_next = self.offset < self.last_offset();
        let controls = vec![
            Button::new("hex-first")
                .ghost()
                .small()
                .disabled(!can_prev)
                .label("Start")
                .on_click(cx.listener(|view, _, window, cx| {
                    if let Some(hex) = view.as_hex_mut() {
                        hex.go_to(0, window, cx);
                    }
                }))
                .into_any_element(),
            Button::new("hex-prev")
                .ghost()
                .small()
                .disabled(!can_prev)
                .icon(ui::mirai_icon("chevron-left").size(ui::kit::tokens::ICON_14))
                .tooltip("Previous 4 KB")
                .on_click(cx.listener(|view, _, window, cx| {
                    if let Some(hex) = view.as_hex_mut() {
                        let prev = hex.offset.saturating_sub(PAGE_BYTES);
                        hex.go_to(prev, window, cx);
                    }
                }))
                .into_any_element(),
            Button::new("hex-next")
                .ghost()
                .small()
                .disabled(!can_next)
                .icon(ui::mirai_icon("chevron-right").size(ui::kit::tokens::ICON_14))
                .tooltip("Next 4 KB")
                .on_click(cx.listener(|view, _, window, cx| {
                    if let Some(hex) = view.as_hex_mut() {
                        let next = hex.offset.saturating_add(PAGE_BYTES);
                        hex.go_to(next, window, cx);
                    }
                }))
                .into_any_element(),
            Button::new("hex-last")
                .ghost()
                .small()
                .disabled(!can_next)
                .label("End")
                .on_click(cx.listener(|view, _, window, cx| {
                    if let Some(hex) = view.as_hex_mut() {
                        let last = hex.last_offset();
                        hex.go_to(last, window, cx);
                    }
                }))
                .into_any_element(),
            Button::new("hex-copy")
                .ghost()
                .small()
                .icon(ui::mirai_icon("copy").size(ui::kit::tokens::ICON_14))
                .tooltip("Copy visible hex")
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(hex) = view.as_hex_mut() {
                        hex.copy_page_hex(cx);
                    }
                }))
                .into_any_element(),
        ];

        let toolbar = render_toolbar(&self.path, subtitle, controls, cx);
        let body = match &self.page {
            None => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(ui::spinner(theme.ring))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("Reading bytes\u{2026}"))
                .into_any_element(),
            Some(Err(err)) => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.foreground).child("Cannot read binary file"))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(err.clone()))
                .into_any_element(),
            Some(Ok(page)) if page.bytes.is_empty() => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("Empty file (0 bytes)"))
                .into_any_element(),
            Some(Ok(page)) => {
                let rows = page.bytes.chunks(BYTES_PER_ROW).enumerate().map(|(row_idx, chunk)| {
                    let (addr, hex, ascii) = format_hex_row(page.offset + (row_idx * BYTES_PER_ROW) as u64, chunk);
                    h_flex()
                        .gap_4()
                        .px_3()
                        .py(px(1.5))
                        .font_family(::theme::CODE_FONT)
                        .text_size(px(12.5))
                        .child(div().text_color(theme.muted_foreground).child(addr))
                        .child(div().text_color(theme.foreground).whitespace_nowrap().child(hex))
                        .child(div().text_color(theme.muted_foreground).whitespace_nowrap().child(ascii))
                });
                div()
                    .id("media-hex-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .py_2()
                    .child(v_flex().children(rows))
                    .into_any_element()
            }
        };

        v_flex().size_full().min_h_0().bg(theme.background).child(toolbar).child(body).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn formats_partial_and_full_hex_rows() {
        let (addr, hex, ascii) = format_hex_row(16, b"MZ\x00\x01Hello!");
        assert_eq!(addr, "00000010");
        assert!(hex.starts_with("4D 5A 00 01 48 65 6C 6C  6F 21"));
        assert_eq!(ascii, "MZ..Hello!");
    }

    #[::core::prelude::v1::test]
    fn reads_paged_slices_from_real_binary_file() {
        let path = std::env::temp_dir().join("mirai_media_view_hex_test.bin");
        let mut data = vec![0xAA_u8; PAGE_BYTES as usize + 12];
        data[PAGE_BYTES as usize] = 0x4D;
        data[PAGE_BYTES as usize + 1] = 0x5A;
        std::fs::write(&path, &data).expect("write hex test bin");
        let page2 = read_page(&path, PAGE_BYTES).expect("read second page");
        assert_eq!(page2.offset, PAGE_BYTES);
        assert_eq!(page2.total_bytes, PAGE_BYTES + 12);
        assert_eq!(page2.bytes.len(), 12);
        assert_eq!(&page2.bytes[..2], &[0x4D, 0x5A]);
        let _ = std::fs::remove_file(&path);
    }
}
