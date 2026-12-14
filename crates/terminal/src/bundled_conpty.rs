//! Windows 10's built-in console host redraws TUIs badly once they reach the bottom of the screen.
//! Mirai carries Microsoft's newer `conpty.dll` + `OpenConsole.exe` (NuGet Microsoft.Windows.Console.ConPTY
//! 1.25.261109001, MIT, signed by Microsoft). They are written to `%LOCALAPPDATA%\Mirai\conpty-<version>` and that
//! folder goes first on PATH, where alacritty_terminal looks for conpty.dll.

use std::path::PathBuf;

const VERSION: &str = "1.25.261109001";
const CONPTY_DLL: &[u8] = include_bytes!("../conpty/conpty.dll");
const OPEN_CONSOLE: &[u8] = include_bytes!("../conpty/OpenConsole.exe");

fn folder() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(local).join("Mirai").join(format!("conpty-{VERSION}"))
}

fn write_if_missing(path: &PathBuf, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() == bytes.len() as u64) {
        return Ok(());
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, path)
}

/// Call once at start, before any thread or terminal exists. Falls back to Windows' own ConPTY on any error.
pub fn use_bundled_conpty() {
    let folder = folder();
    let written = std::fs::create_dir_all(&folder)
        .and_then(|_| write_if_missing(&folder.join("conpty.dll"), CONPTY_DLL))
        .and_then(|_| write_if_missing(&folder.join("OpenConsole.exe"), OPEN_CONSOLE));
    if written.is_err() {
        return;
    }
    let path = std::env::var("PATH").unwrap_or_default();
    // SAFETY: called at program start, before other threads read the environment.
    unsafe { std::env::set_var("PATH", format!("{};{path}", folder.display())) };
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::WindowSize;
    use alacritty_terminal::tty;

    /// A pty started after `use_bundled_conpty` runs its console in OpenConsole.exe.
    #[::core::prelude::v1::test]
    #[ignore]
    fn live_pty_uses_open_console() {
        let count = || {
            let list = std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq OpenConsole.exe"]).output().unwrap();
            String::from_utf8_lossy(&list.stdout).matches("OpenConsole.exe").count()
        };
        let before = count();
        super::use_bundled_conpty();
        let options = tty::Options { shell: Some(tty::Shell::new("cmd.exe".into(), vec!["/c".into(), "ping -n 4 127.0.0.1".into()])), escape_args: true, ..Default::default() };
        let size = WindowSize { num_lines: 24, num_cols: 80, cell_width: 8, cell_height: 16 };
        let _pty = tty::new(&options, size, 0).expect("pty");
        std::thread::sleep(std::time::Duration::from_millis(800));
        assert_eq!(count(), before + 1, "no new OpenConsole.exe for the pty");
    }
}
