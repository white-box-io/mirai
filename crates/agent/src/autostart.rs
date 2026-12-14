//! Start Mirai when Windows starts: HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Mirai.
//! Points at the installed copy when there is one (`mirai install`), else at the running exe.

use anyhow::Result;
use std::path::PathBuf;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Where `mirai install` puts Mirai.
pub fn install_folder() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Mirai")
}

fn reg(arguments: &[&str]) -> Result<bool> {
    let mut command = std::process::Command::new("reg.exe");
    command.args(arguments);
    crate::orchestration::hide_window(&mut command);
    Ok(command.output()?.status.success())
}

pub fn is_on() -> bool {
    reg(&["query", RUN_KEY, "/v", "Mirai"]).unwrap_or(false)
}

pub fn set(on: bool) -> Result<()> {
    let done = if on {
        let installed = install_folder().join("mirai.exe");
        let exe = if installed.exists() { installed } else { std::env::current_exe()? };
        reg(&["add", RUN_KEY, "/v", "Mirai", "/t", "REG_SZ", "/d", &format!("\"{}\"", exe.display()), "/f"])?
    } else if is_on() {
        reg(&["delete", RUN_KEY, "/v", "Mirai", "/f"])?
    } else {
        true
    };
    anyhow::ensure!(done, "Windows refused the auto-start change");
    Ok(())
}
