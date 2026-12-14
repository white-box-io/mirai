//! The command that starts a language server.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct LspCommand {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl LspCommand {
    /// The program as a path: a relative one means "inside the extension's work folder".
    pub fn program_path(&self, work_dir: &Path) -> PathBuf {
        with_executable_ending(crate::host_calls::absolute_command_path(work_dir, &self.command))
    }
}

/// Extensions name Windows programs without `.exe`; add it when only that file exists.
fn with_executable_ending(path: PathBuf) -> PathBuf {
    let with_exe = path.with_extension("exe");
    if cfg!(windows) && !path.is_file() && with_exe.is_file() { with_exe } else { path }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn relative_commands_live_in_the_work_folder() {
        let command = LspCommand { command: "zls-1/zls".to_string(), args: vec![], env: vec![] };
        assert_eq!(command.program_path(Path::new("C:/work/zig")), Path::new("C:/work/zig/zls-1/zls"));
    }

    #[::core::prelude::v1::test]
    fn absolute_commands_stay_as_they_are() {
        let command = LspCommand { command: "C:/tools/gleam.exe".to_string(), args: vec!["lsp".to_string()], env: vec![] };
        assert_eq!(command.program_path(Path::new("C:/work/gleam")), Path::new("C:/tools/gleam.exe"));
    }
}
