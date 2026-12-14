//! Headless check of the terminal engine with a real CLI: no window, no keystrokes to the desktop.
//! `MIRAI_LIVE_PROGRAM=<exe> MIRAI_LIVE_PROMPT=<text> cargo test -p terminal live_cli -- --ignored --nocapture`
//! `MIRAI_LIVE_RESIZE=1` shrinks and grows the screen after the reply, the way the window does when a panel moves.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use alacritty_terminal::event::{Event, EventListener, Notify as _, OnResize as _, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, Notifier};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty;

#[derive(Clone)]
struct Replies(Arc<Mutex<Option<Notifier>>>);

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event
            && let Some(notifier) = self.0.lock().unwrap().as_ref()
        {
            notifier.notify(text.into_bytes());
        }
    }
}

#[derive(Clone, Copy)]
struct Size {
    columns: usize,
    lines: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

fn window_size(size: Size) -> WindowSize {
    WindowSize { num_lines: size.lines as u16, num_cols: size.columns as u16, cell_width: 8, cell_height: 16 }
}

fn screen_text(term: &Term<Replies>) -> String {
    let mut text = String::new();
    for line in 0..term.screen_lines() as i32 {
        let row: String = (0..term.columns()).map(|column| term.grid()[Point::new(Line(line), Column(column))].c).collect();
        text.push_str(&format!("{line:02}|{}\n", row.trim_end()));
    }
    let cursor = term.grid().cursor.point;
    text.push_str(&format!("cursor: line {} column {}\n", cursor.line.0, cursor.column.0));
    text
}

fn resize(term: &FairMutex<Term<Replies>>, notifier: &mut Notifier, size: Size) {
    term.lock().resize(size);
    notifier.on_resize(window_size(size));
}

#[::core::prelude::v1::test]
#[ignore]
fn live_cli_screen_and_cursor() {
    crate::use_bundled_conpty();
    let program = std::env::var("MIRAI_LIVE_PROGRAM").expect("MIRAI_LIVE_PROGRAM");
    let prompt = std::env::var("MIRAI_LIVE_PROMPT").unwrap_or_default();
    let wait_seconds: u64 = std::env::var("MIRAI_LIVE_WAIT").ok().and_then(|value| value.parse().ok()).unwrap_or(60);
    let mut args = vec!["--dangerously-skip-permissions".to_string()];
    if let Ok(model) = std::env::var("MIRAI_LIVE_MODEL") {
        args.extend(["--model".to_string(), model]);
    }
    if !prompt.is_empty() {
        args.extend(["--prompt-interactive".to_string(), prompt]);
    }
    let size = Size { columns: 100, lines: 30 };
    let notifier_slot = Arc::new(Mutex::new(None));
    let listener = Replies(notifier_slot.clone());
    let term = Arc::new(FairMutex::new(Term::new(Config::default(), &size, listener.clone())));
    let options = tty::Options { shell: Some(tty::Shell::new(program, args)), working_directory: std::env::var("MIRAI_LIVE_CWD").ok().map(Into::into), escape_args: true, ..Default::default() };
    let pty = tty::new(&options, window_size(size), 0).expect("pty");
    let event_loop = EventLoop::new(term.clone(), listener, pty, false, false).expect("event loop");
    let mut notifier = Notifier(event_loop.channel());
    *notifier_slot.lock().unwrap() = Some(Notifier(event_loop.channel()));
    let _io = event_loop.spawn();

    std::thread::sleep(Duration::from_secs(wait_seconds));
    println!("=== after reply ===\n{}", screen_text(&term.lock()));
    if std::env::var("MIRAI_LIVE_RESIZE").is_ok() {
        for step in [Size { columns: 90, lines: 27 }, Size { columns: 100, lines: 30 }] {
            resize(&term, &mut notifier, step);
            std::thread::sleep(Duration::from_secs(2));
        }
        println!("=== after resize ===\n{}", screen_text(&term.lock()));
    }
    for chunk in ["typing ", "after ", "the ", "reply"] {
        notifier.notify(chunk.as_bytes().to_vec());
        std::thread::sleep(Duration::from_millis(400));
    }
    std::thread::sleep(Duration::from_secs(2));
    println!("=== after typing ===\n{}", screen_text(&term.lock()));
}
