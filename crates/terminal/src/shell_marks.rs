//! Shell integration. Mirai starts PowerShell and Git Bash with a small prompt hook (shell/mirai.ps1 and
//! shell/mirai.sh) that prints invisible OSC 633 marks with each prompt: the last command's exit code, the
//! current folder, and where the prompt starts and ends. alacritty ignores those sequences, so a thin wrapper
//! around the PTY spots them in the output as it is read. The view then pins each command to the line its
//! prompt ended on, which is what Ctrl+Up/Down, the pass/fail dots and "copy this command's output" use.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite};
use futures::channel::mpsc::UnboundedSender;
use polling::{Event, PollMode, Poller};

use crate::TerminalCommand;

const POWERSHELL_SCRIPT: &str = include_str!("../shell/mirai.ps1");
const BASH_SCRIPT: &str = include_str!("../shell/mirai.sh");
/// A mark longer than this is not one of ours; the scanner gives up on it.
const MAX_MARK_BYTES: usize = 4096;

/// One mark from the prompt hook.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// The command before this prompt finished with this exit code.
    Finished(Option<i32>),
    /// The shell's current folder, as the shell wrote it.
    Cwd(String),
    /// The prompt is about to be printed.
    PromptStart,
    /// The prompt is printed; `prompt_lines` is how many line breaks it took.
    PromptEnd { prompt_lines: usize },
}

#[derive(Clone, Copy, Default)]
enum ScanState {
    #[default]
    Text,
    Escape,
    /// How much of "]633;" after ESC has matched.
    Prefix(usize),
    Payload,
    PayloadEscape,
}

/// Finds OSC 633 marks in output that arrives in pieces of any size.
#[derive(Default)]
pub struct MarkScanner {
    state: ScanState,
    payload: Vec<u8>,
    /// Line breaks seen since the last PromptStart; None outside a prompt.
    prompt_breaks: Option<usize>,
}

impl MarkScanner {
    pub fn feed(&mut self, bytes: &[u8], mut found: impl FnMut(Mark)) {
        const PREFIX: &[u8] = b"]633;";
        for &byte in bytes {
            self.state = match (self.state, byte) {
                (ScanState::Text, 0x1b) => ScanState::Escape,
                (ScanState::Text, b'\n') => {
                    if let Some(breaks) = self.prompt_breaks.as_mut() {
                        *breaks += 1;
                    }
                    ScanState::Text
                }
                (ScanState::Text, _) => ScanState::Text,
                (ScanState::Escape, b']') => ScanState::Prefix(1),
                (ScanState::Escape, 0x1b) => ScanState::Escape,
                (ScanState::Escape, _) => ScanState::Text,
                (ScanState::Prefix(matched), byte) if byte == PREFIX[matched] => {
                    if matched + 1 == PREFIX.len() {
                        self.payload.clear();
                        ScanState::Payload
                    } else {
                        ScanState::Prefix(matched + 1)
                    }
                }
                (ScanState::Prefix(_), 0x1b) => ScanState::Escape,
                (ScanState::Prefix(_), _) => ScanState::Text,
                (ScanState::Payload, 0x07) => self.finish(&mut found),
                (ScanState::Payload, 0x1b) => ScanState::PayloadEscape,
                (ScanState::Payload, byte) if self.payload.len() < MAX_MARK_BYTES => {
                    self.payload.push(byte);
                    ScanState::Payload
                }
                (ScanState::Payload, _) => ScanState::Text,
                (ScanState::PayloadEscape, b'\\') => self.finish(&mut found),
                (ScanState::PayloadEscape, _) => ScanState::Text,
            };
        }
    }

    fn finish(&mut self, found: &mut impl FnMut(Mark)) -> ScanState {
        let payload = String::from_utf8_lossy(&self.payload).into_owned();
        let mark = match payload.split_once(';') {
            None if payload == "A" => Some(Mark::PromptStart),
            None if payload == "B" => Some(Mark::PromptEnd { prompt_lines: self.prompt_breaks.unwrap_or(0) }),
            None if payload == "D" => Some(Mark::Finished(None)),
            Some(("D", code)) => Some(Mark::Finished(code.trim().parse().ok())),
            Some(("P", property)) => property.strip_prefix("Cwd=").map(|folder| Mark::Cwd(folder.to_string())),
            _ => None,
        };
        match mark {
            Some(Mark::PromptStart) => self.prompt_breaks = Some(0),
            Some(Mark::PromptEnd { .. }) => self.prompt_breaks = None,
            _ => {}
        }
        if let Some(mark) = mark {
            found(mark);
        }
        ScanState::Text
    }
}

/// The PTY with a scanner on its output. Bytes pass through unchanged; marks go to `marks` before alacritty
/// parses the same bytes, and alacritty's Wakeup for them follows on the same channel.
pub struct MarkedPty<S: Fn(Mark) + Send + 'static> {
    pty: tty::Pty,
    scanner: MarkScanner,
    send: S,
}

impl<S: Fn(Mark) + Send + 'static> MarkedPty<S> {
    pub fn new(pty: tty::Pty, send: S) -> Self {
        Self { pty, scanner: MarkScanner::default(), send }
    }
}

impl<S: Fn(Mark) + Send + 'static> io::Read for MarkedPty<S> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.pty.reader().read(buffer)?;
        let send = &self.send;
        self.scanner.feed(&buffer[..count], |mark| send(mark));
        Ok(count)
    }
}

impl<S: Fn(Mark) + Send + 'static> EventedReadWrite for MarkedPty<S> {
    type Reader = Self;
    type Writer = <tty::Pty as EventedReadWrite>::Writer;

    unsafe fn register(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> io::Result<()> {
        // SAFETY: the wrapped PTY lives as long as this wrapper, which the event loop keeps registered.
        unsafe { self.pty.register(poll, interest, mode) }
    }

    fn reregister(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> io::Result<()> {
        self.pty.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poll)
    }

    fn reader(&mut self) -> &mut Self::Reader {
        self
    }

    fn writer(&mut self) -> &mut Self::Writer {
        self.pty.writer()
    }
}

impl<S: Fn(Mark) + Send + 'static> EventedPty for MarkedPty<S> {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl<S: Fn(Mark) + Send + 'static> OnResize for MarkedPty<S> {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size)
    }
}

/// One command the shell ran, by absolute line (scrollback lines above plus the screen line), so it stays
/// put while the screen scrolls. `top` is the prompt's first line, `input` the line the command was typed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommandBlock {
    pub top: usize,
    pub input: usize,
    /// The column on the input line where the prompt ended and the typed command starts.
    pub column: usize,
    /// None while it runs, or when the shell didn't say.
    pub exit: Option<i32>,
}

/// What the prompt hook has told the view so far.
#[derive(Default)]
pub struct ShellState {
    pub blocks: Vec<CommandBlock>,
    pub cwd: Option<PathBuf>,
}

impl ShellState {
    /// Applies marks whose output alacritty has now parsed; `cursor_line` is the cursor's absolute line and
    /// `cursor_column` its column, which is where the typed command starts right after a prompt.
    pub fn apply(&mut self, marks: impl IntoIterator<Item = Mark>, cursor_line: usize, cursor_column: usize) {
        for mark in marks {
            match mark {
                Mark::Finished(code) => {
                    if let Some(block) = self.blocks.last_mut() {
                        block.exit = Some(code.unwrap_or(0));
                    }
                }
                Mark::Cwd(folder) => self.cwd = Some(folder_path(&folder)),
                Mark::PromptStart => {}
                Mark::PromptEnd { prompt_lines } => {
                    // A cleared screen or a redrawn prompt can land at or above older blocks; they are gone.
                    self.blocks.retain(|block| block.input < cursor_line);
                    self.blocks.push(CommandBlock { top: cursor_line.saturating_sub(prompt_lines), input: cursor_line, column: cursor_column, exit: None });
                }
            }
        }
        const MAX_BLOCKS: usize = 2000;
        if self.blocks.len() > MAX_BLOCKS {
            self.blocks.drain(..self.blocks.len() - MAX_BLOCKS);
        }
    }

    /// The block before or after the one whose top is `from` (an absolute line), for Ctrl+Up/Down.
    pub fn neighbour(&self, from: usize, up: bool) -> Option<&CommandBlock> {
        if up { self.blocks.iter().rev().find(|block| block.top < from) } else { self.blocks.iter().find(|block| block.top > from) }
    }

    /// The lines a finished command printed: after its input line, up to the next prompt.
    pub fn output_lines(&self, index: usize, last_line: usize) -> Option<std::ops::Range<usize>> {
        let block = self.blocks.get(index)?;
        block.exit?;
        let end = self.blocks.get(index + 1).map_or(last_line + 1, |next| next.top);
        Some(block.input + 1..end.max(block.input + 1))
    }
}

/// A sender for marks that the view's event channel accepts.
pub fn mark_sender(events: UnboundedSender<crate::ViewEvent>) -> impl Fn(Mark) + Send + 'static {
    move |mark| {
        let _ = events.unbounded_send(crate::ViewEvent::Mark(mark));
    }
}

/// The command with Mirai's prompt hook added, for PowerShell and Git Bash started the plain way.
/// Anything else (a task, an agent CLI, a shell with its own arguments) is left as it is.
pub fn with_integration(mut command: TerminalCommand) -> TerminalCommand {
    let program = command.program.replace('\\', "/").to_ascii_lowercase();
    let name = program.rsplit('/').next().unwrap_or(&program).trim_end_matches(".exe").to_string();
    let plain_args = |allowed: &[&str]| command.args.iter().all(|arg| allowed.iter().any(|allowed| arg.eq_ignore_ascii_case(allowed)));
    match name.as_str() {
        "pwsh" | "powershell" if plain_args(&["-NoLogo"]) => {
            command.args.extend(["-NoExit".to_string(), "-EncodedCommand".to_string(), encode_powershell(POWERSHELL_SCRIPT)]);
        }
        "bash" if program.contains("/git/") && plain_args(&["--login", "-i"]) => {
            if let Some(script) = write_bash_script() {
                command.args = vec!["--init-file".to_string(), script, "-i".to_string()];
            }
        }
        _ => {}
    }
    command
}

/// Writes the Git Bash hook to ~/.mirai/shell/mirai.sh (only when it changed) and returns its path with
/// forward slashes, which bash accepts. None when it can't be written; bash then starts without the hook.
fn write_bash_script() -> Option<String> {
    let folder = paths::mirai_dir().join("shell");
    let path = folder.join("mirai.sh");
    let script = BASH_SCRIPT.replace("\r\n", "\n");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(script.as_str()) {
        std::fs::create_dir_all(&folder).ok()?;
        std::fs::write(&path, &script).ok()?;
    }
    Some(path.to_string_lossy().replace('\\', "/"))
}

/// PowerShell's -EncodedCommand text: the script as UTF-16LE, in base64. Inline code is not a script file,
/// so an execution policy that blocks profiles doesn't block the hook.
fn encode_powershell(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                text.push(ALPHABET[(value >> (18 - 6 * index) & 63) as usize] as char);
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// A folder from the hook as a Windows path: Git Bash says /c/Users/a, PowerShell already says C:\Users\a.
pub fn folder_path(folder: &str) -> PathBuf {
    let bytes = folder.as_bytes();
    let is_msys_drive = bytes.len() >= 2 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && (bytes.len() == 2 || bytes[2] == b'/');
    if cfg!(windows) && is_msys_drive {
        let rest = folder[2..].trim_start_matches('/').replace('/', "\\");
        return Path::new(&format!("{}:\\", (bytes[1] as char).to_ascii_uppercase())).join(rest);
    }
    PathBuf::from(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(pieces: &[&[u8]]) -> Vec<Mark> {
        let mut scanner = MarkScanner::default();
        let mut marks = Vec::new();
        for piece in pieces {
            scanner.feed(piece, |mark| marks.push(mark));
        }
        marks
    }

    #[::core::prelude::v1::test]
    fn marks_are_found_across_pieces() {
        let marks = scan(&[b"out\r\n\x1b]633;D;2\x07\x1b]63", b"3;P;Cwd=C:\\p\x07\x1b]633;A\x07line one\r\nPS> \x1b]633;B\x1b\\"]);
        assert_eq!(marks, [Mark::Finished(Some(2)), Mark::Cwd("C:\\p".into()), Mark::PromptStart, Mark::PromptEnd { prompt_lines: 1 }]);
    }

    #[::core::prelude::v1::test]
    fn other_escape_sequences_are_ignored() {
        let marks = scan(&[b"\x1b]0;title\x07\x1b[31mred\x1b]133;A\x07\x1b]633;X\x07"]);
        assert!(marks.is_empty());
    }

    #[::core::prelude::v1::test]
    fn plain_shells_get_the_hook_and_others_do_not() {
        let command = |program: &str, args: &[&str]| TerminalCommand { program: program.into(), args: args.iter().map(|arg| arg.to_string()).collect(), cwd: PathBuf::new(), env: Default::default() };
        let pwsh = with_integration(command("C:\\Program Files\\PowerShell\\7\\pwsh.exe", &["-NoLogo"]));
        assert_eq!(&pwsh.args[..2], ["-NoLogo", "-NoExit"]);
        assert_eq!(pwsh.args[2], "-EncodedCommand");
        let task = with_integration(command("pwsh.exe", &["-Command", "cargo build"]));
        assert_eq!(task.args, ["-Command", "cargo build"]);
        let wsl_bash = with_integration(command("C:\\Windows\\System32\\bash.exe", &["--login", "-i"]));
        assert_eq!(wsl_bash.args, ["--login", "-i"]);
    }

    #[::core::prelude::v1::test]
    fn commands_get_their_exit_codes_and_a_clear_drops_old_ones() {
        let mut shell = ShellState::default();
        shell.apply([Mark::PromptStart, Mark::PromptEnd { prompt_lines: 1 }], 1, 2);
        shell.apply([Mark::Finished(Some(1)), Mark::Cwd("C:\\a".into()), Mark::PromptStart, Mark::PromptEnd { prompt_lines: 1 }], 6, 2);
        assert_eq!(shell.blocks, [CommandBlock { top: 0, input: 1, column: 2, exit: Some(1) }, CommandBlock { top: 5, input: 6, column: 2, exit: None }]);
        assert_eq!(shell.output_lines(0, 9), Some(2..5));
        assert_eq!(shell.output_lines(1, 9), None);
        assert_eq!(shell.neighbour(6, true).map(|block| block.top), Some(5));
        assert_eq!(shell.neighbour(5, true).map(|block| block.top), Some(0));
        assert_eq!(shell.cwd.as_deref(), Some(Path::new("C:\\a")));
        shell.apply([Mark::Finished(Some(0)), Mark::PromptStart, Mark::PromptEnd { prompt_lines: 0 }], 1, 2);
        assert_eq!(shell.blocks, [CommandBlock { top: 1, input: 1, column: 2, exit: None }]);
    }

    #[::core::prelude::v1::test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(encode_powershell("a"), "YQA=");
    }

    #[::core::prelude::v1::test]
    fn git_bash_folders_become_windows_paths() {
        if cfg!(windows) {
            assert_eq!(folder_path("/c/Users/a"), PathBuf::from("C:\\Users\\a"));
            assert_eq!(folder_path("/d"), PathBuf::from("D:\\"));
        }
        assert_eq!(folder_path("C:\\work"), PathBuf::from("C:\\work"));
    }
}
