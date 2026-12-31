//! Registers `mirai://` with Windows for the current user, so a browser can hand an extension's sign-in back to
//! Mirai (VS Code's installer does the same for `vscode://`). Done the first time an extension registers a URI
//! handler, at most once per run, and only from mirai.exe itself (not the probe). The value written is
//! `"<this mirai.exe>" "%1"` under HKCU\Software\Classes\mirai; a second mirai.exe started with the link hands it to
//! the running one (see `mirai::run_app`).

use std::sync::atomic::{AtomicBool, Ordering};

static DONE: AtomicBool = AtomicBool::new(false);

/// Starts the registration on a thread of its own (reg.exe must not hold up the session).
pub fn register_once() {
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    if !exe.file_stem().is_some_and(|stem| stem.eq_ignore_ascii_case("mirai")) {
        return;
    }
    let _ = std::thread::Builder::new().name("mirai-url-protocol".into()).spawn(move || {
        if let Err(error) = register(&exe) {
            eprintln!("[exthost] could not register {}:// links with Windows: {error}", crate::session::URL_PROTOCOL);
        }
    });
}

/// The registry value for `exe`.
fn open_command(exe: &std::path::Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

#[cfg(windows)]
fn register(exe: &std::path::Path) -> std::io::Result<()> {
    let key = format!(r"HKCU\Software\Classes\{}", crate::session::URL_PROTOCOL);
    let command_key = format!(r"{key}\shell\open\command");
    let command = open_command(exe);
    // Already pointing at this exe: nothing to write.
    if reg(&["query", &command_key, "/ve"])?.contains(&exe.display().to_string()) {
        return Ok(());
    }
    reg(&["add", &key, "/ve", "/d", "URL:Mirai", "/f"])?;
    reg(&["add", &key, "/v", "URL Protocol", "/d", "", "/f"])?;
    reg(&["add", &command_key, "/ve", "/d", &command, "/f"])?;
    Ok(())
}

#[cfg(not(windows))]
fn register(_exe: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

/// Runs reg.exe without a console window; its output (empty when the key is missing).
#[cfg(windows)]
fn reg(arguments: &[&str]) -> std::io::Result<String> {
    let mut command = std::process::Command::new("reg.exe");
    command.args(arguments);
    crate::hide_console(&mut command);
    let output = command.output()?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_quotes_the_exe_and_the_link() {
        assert_eq!(open_command(std::path::Path::new(r"C:\Apps\Mirai\mirai.exe")), r#""C:\Apps\Mirai\mirai.exe" "%1""#);
    }
}
