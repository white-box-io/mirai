//! WSL folders for Mirai (phase A of remote folders): reading `\\wsl.localhost\<distro>\...` paths,
//! listing distros, and building `wsl.exe` commands that run inside the distro.

mod commands;
mod distros;
mod paths;

pub use commands::{WslCommand, build_terminal_command, linux_paths_to_windows, windows_paths_to_linux};
pub use distros::{Distro, list_distros};
pub use paths::{WslPath, WslPathStyle, is_wsl_path, normalize_linux_path};
