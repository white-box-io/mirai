//! The shell dropdown next to "+": lists installed shells, opens one, and saves the default shell
//! in `~/.mirai/terminal_shell.json`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::*;
use terminal::shells::{self, ShellSpec};

use crate::ClaudePanel;

fn default_file() -> std::path::PathBuf {
    paths::mirai_dir().join("terminal_shell.json")
}

fn read_default_key_from_disk() -> Option<String> {
    let text = std::fs::read_to_string(default_file()).ok()?;
    serde_json::from_str::<String>(&text).ok()
}

fn default_key_cache() -> &'static std::sync::Mutex<Option<Option<String>>> {
    static CACHE: std::sync::Mutex<Option<Option<String>>> = std::sync::Mutex::new(None);
    &CACHE
}

/// Read from disk once, then served from memory; `save_default_key` refreshes it.
pub(crate) fn load_default_key() -> Option<String> {
    let mut cache = default_key_cache().lock().ok()?;
    cache.get_or_insert_with(read_default_key_from_disk).clone()
}

fn save_default_key(key: &str) {
    if let Ok(mut cache) = default_key_cache().lock() {
        *cache = Some(Some(key.to_string()));
    }
    let Ok(text) = serde_json::to_string(key) else { return };
    let path = default_file();
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, &path);
    }
}

const SCROLLBACK_CHOICES: [(&str, usize); 4] = [("1k", 1_000), ("5k", 5_000), ("10k", 10_000), ("50k", 50_000)];

fn scrollback_file() -> std::path::PathBuf {
    paths::mirai_dir().join("terminal_scrollback.json")
}

/// Reads the saved scrollback size and gives it to the terminal crate; new terminals use it.
pub(crate) fn apply_saved_scrollback() {
    let saved = std::fs::read_to_string(scrollback_file()).ok().and_then(|text| serde_json::from_str::<usize>(&text).ok());
    if let Some(lines) = saved {
        terminal::set_scrollback_lines(lines);
    }
}

fn save_scrollback(lines: usize) {
    terminal::set_scrollback_lines(lines);
    let Ok(text) = serde_json::to_string(&lines) else { return };
    let path = scrollback_file();
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, &path);
    }
}

fn scrollback_items(menu: PopupMenu, panel: &Entity<ClaudePanel>) -> PopupMenu {
    let mut menu = menu;
    let current = terminal::scrollback_lines();
    for (label, lines) in SCROLLBACK_CHOICES {
        let panel = panel.clone();
        let text = if lines == current { format!("Scrollback {label} (current)") } else { format!("Scrollback {label} lines") };
        menu = menu.item(PopupMenuItem::new(text).on_click(move |_, _, cx| {
            save_scrollback(lines);
            panel.update(cx, |_, cx| cx.notify());
        }));
    }
    menu
}

fn shell_menu(menu: PopupMenu, shells: &[ShellSpec], default_key: Option<&str>, panel: &Entity<ClaudePanel>) -> PopupMenu {
    let mut menu = menu;
    for shell in shells {
        let (open_panel, open_shell) = (panel.clone(), shell.clone());
        let label = if default_key == Some(shell.key) { format!("{} (default)", shell.label) } else { shell.label.to_string() };
        menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
            open_panel.update(cx, |panel, cx| panel.open_shell(&open_shell, window, cx));
        }));
    }
    for shell in shells.iter().filter(|shell| default_key != Some(shell.key)) {
        let (default_panel, key) = (panel.clone(), shell.key);
        menu = menu.item(PopupMenuItem::new(format!("Set {} as default", shell.label)).on_click(move |_, _, cx| {
            save_default_key(key);
            default_panel.update(cx, |_, cx| cx.notify());
        }));
    }
    ui::picker_menu(scrollback_items(menu, panel))
}

impl ClaudePanel {
    pub(crate) fn shell_folder(&self) -> String {
        match self.current_project() {
            Some((folder, _)) => folder,
            None => {
                let working_folder = self.hub.read().working_folder.clone();
                if working_folder.is_empty() { std::env::var("USERPROFILE").unwrap_or_default() } else { working_folder }
            }
        }
    }

    pub(crate) fn open_shell(&mut self, shell: &ShellSpec, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.shell_folder();
        let command = shell_command(shell, &folder);
        let args = command.args.clone();
        self.open_command_tab(shell.label.to_string(), shell.program.clone(), args, folder, window, cx);
    }

    /// The saved default shell (else the first installed) in `folder`, for a split pane.
    pub(crate) fn default_shell_command(&self, folder: &str) -> Option<terminal::TerminalCommand> {
        let installed = installed_shells();
        let key = load_default_key();
        shells::pick_default(&installed, key.as_deref()).map(|shell| shell_command(shell, folder))
    }

    /// "+" : the default shell when one is saved, else the launcher.
    pub(crate) fn open_default_or_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = load_default_key() else { return self.show_launcher(window, cx) };
        let installed = installed_shells();
        match shells::pick_default(&installed, Some(&key)).filter(|shell| shell.key == key).cloned() {
            Some(shell) => self.open_shell(&shell, window, cx),
            None => self.show_launcher(window, cx),
        }
    }

    pub(crate) fn shell_dropdown_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let panel = cx.entity();
        let installed = installed_shells();
        let default_key = load_default_key();
        let chevron = Button::new("claude-terminal-shells")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(ui::mirai_icon("chevron-down"))
            .tooltip("Choose shell")
            .dropdown_menu(move |menu, _, _| shell_menu(menu, &installed, default_key.as_deref(), &panel));
        h_flex().flex_none().w(ui::ICON_BUTTON).overflow_hidden().child(chevron)
    }
}

fn shell_command(shell: &ShellSpec, folder: &str) -> terminal::TerminalCommand {
    let mut args = shell.args.clone();
    if shell.key == "wsl" {
        args.extend(["--cd".to_string(), folder.to_string()]);
    }
    let mut env: std::collections::HashMap<String, String> = std::env::vars().collect();
    env.insert("TERM".into(), "xterm-256color".into());
    env.insert("COLORTERM".into(), "truecolor".into());
    terminal::TerminalCommand { program: shell.program.clone(), args, cwd: std::path::PathBuf::from(folder), env }
}

/// Shell detection checks the disk, so it runs once per app start, not on every frame.
fn installed_shells() -> Vec<ShellSpec> {
    static INSTALLED: std::sync::OnceLock<Vec<ShellSpec>> = std::sync::OnceLock::new();
    INSTALLED.get_or_init(shells::detect_shells).clone()
}
