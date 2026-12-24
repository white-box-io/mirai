//! The ASCII mark on Home: stars twinkle (· → ✦ → ✧) and the core pulses (● ↔ ◉), 400 ms a frame,
//! a 1.2 s loop. It holds still while you type.

use std::time::{Duration, Instant};

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;
use crate::window::nav::Page;
use crate::window::regions::Region;

const FRAMES: [&str; 3] = [
    "        .        ·        .\n   ·        ✦        ·\n .     ✦   ( ● )   ✦     .\n   ·        ✦        ·\n        .        ·        .",
    "        ·        .        ·\n   .        ✧        .\n ·     ✧   ( ◉ )   ✧     ·\n   .        ✧        .\n        ·        .        ·",
    "        .        ✦        .\n   ✦        ·        ✦\n .     ·   ( ● )   ·     .\n   ✦        ·        ✦\n        .        ✦        .",
];
const FRAME_TIME: Duration = Duration::from_millis(400);
/// Typing within this long keeps the mark still.
const TYPING_PAUSE: Duration = Duration::from_millis(1200);
const LINE_HEIGHT: Pixels = px(17.);

#[derive(Default)]
pub struct AsciiMark {
    frame: usize,
    last_typed: Option<Instant>,
}

impl AsciiMark {
    pub fn note_typing(&mut self) {
        self.last_typed = Some(Instant::now());
    }

    fn typing(&self) -> bool {
        self.last_typed.is_some_and(|typed| typed.elapsed() < TYPING_PAUSE)
    }

    /// Moves to the next frame unless you are typing; true when it moved.
    fn advance(&mut self) -> bool {
        if self.typing() {
            return false;
        }
        self.frame = (self.frame + 1) % FRAMES.len();
        true
    }

    pub fn render(&self, cx: &App) -> impl IntoElement + use<> {
        let lines = FRAMES[self.frame].lines().map(|line| render_line(line, cx));
        // Lines keep their own spacing, so they line up from the left; the page centres the block.
        v_flex().font_family(look::mono(cx)).text_size(px(13.)).line_height(LINE_HEIGHT).children(lines)
    }
}

/// One line, the core `( ● )` darker than the stars.
fn render_line(line: &str, cx: &App) -> AnyElement {
    let (muted, ink) = (look::muted(cx), look::ink(cx));
    let row = div().flex().whitespace_nowrap().text_color(muted);
    match (line.find('('), line.find(')')) {
        (Some(open), Some(close)) if close > open => {
            let end = close + ')'.len_utf8();
            row.child(line[..open].to_string()).child(div().text_color(ink).child(line[open..end].to_string())).child(line[end..].to_string()).into_any_element()
        }
        _ => row.child(line.to_string()).into_any_element(),
    }
}

/// Ticks the mark while Home shows; other pages cost nothing.
pub fn run_mark(cx: &mut Context<MmwmWindow>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(FRAME_TIME).await;
            let alive = this.update(cx, |this, cx| {
                if this.window_active && this.page() == &Page::Home && this.mark.advance() {
                    this.redraw(Region::Frame, cx);
                }
            });
            if alive.is_err() {
                break;
            }
        }
    })
}
