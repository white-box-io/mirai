//! "Open server terminal": an ssh tab in the terminal pane, in the project's remote folder.
//! It runs the system ssh.exe; a password server gets no key, so ssh asks for the password in the tab.

use gpui_kit::*;
use office::Connector;
use office::connection::{SSH_PROGRAM, connection_ssh_arguments as connection_arguments, server_name, ssh_arguments};
use std::path::PathBuf;

use crate::dock_tabs::DockPane;
use crate::keymap::OpenServerTerminal;
use crate::{MiraiWindow, NoticeExt as _};

fn connector_arguments(connector: &Connector) -> Vec<String> {
    let uses_password = office::connection::effective_auth(&connector.auth) == "password";
    let key_path = (!uses_password).then_some(connector.key_path.as_str());
    ssh_arguments(&connector.user, &connector.host, connector.port, key_path, None)
}

impl MiraiWindow {
    pub(crate) fn on_open_server_terminal(&mut self, _: &OpenServerTerminal, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.project_root.clone();
        self.open_server_terminal(PathBuf::from(folder), window, cx);
    }

    /// An ssh tab for the server the project of `path` is linked to.
    pub(crate) fn open_server_terminal(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = office::connection_for(&path.to_string_lossy()) else {
            self.hub.read_notice("This folder is not linked to a server".to_string());
            return;
        };
        if connection.protocol_name() == "ftp" {
            self.hub.read_notice("FTP servers have no terminal".to_string());
            return;
        }
        let title = format!("ssh · {}", server_name(&connection.connector_id, &connection.host));
        self.start_ssh_tab(title, connection_arguments(&connection), connection.local_root.clone(), window, cx);
    }

    /// An ssh tab for a server from Settings → Servers (login shell, no folder).
    pub(crate) fn open_connector_terminal(&mut self, connector: Connector, window: &mut Window, cx: &mut Context<Self>) {
        if office::connection::effective_protocol(&connector.protocol) == "ftp" {
            self.hub.read_notice("FTP servers have no terminal".to_string());
            return;
        }
        let title = format!("ssh · {}", if connector.name.is_empty() { connector.host.clone() } else { connector.name.clone() });
        let folder = self.project_root.clone();
        self.start_ssh_tab(title, connector_arguments(&connector), folder, window, cx);
    }

    fn start_ssh_tab(&mut self, title: String, arguments: Vec<String>, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dock_pane(DockPane::Terminal, cx);
        let terminal_id = self.dock.active_tab().filter(|tab| tab.pane == DockPane::Terminal).map_or(crate::right_dock::MAIN_TERMINAL_ID, |tab| tab.id);
        self.terminal_panel(terminal_id).update(cx, |panel, cx| panel.open_command_terminal(title, SSH_PROGRAM.to_string(), arguments, folder, window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::ssh_arguments;

    #[test]
    fn key_server_gets_identity_and_remote_folder() {
        let arguments = ssh_arguments("deploy", "10.0.0.5", 2222, Some("C:/keys/id"), Some("/var/www/it's"));
        assert_eq!(arguments[..5], ["-p", "2222", "-i", "C:/keys/id", "-t"]);
        assert_eq!(arguments[5], "deploy@10.0.0.5");
        assert_eq!(arguments[6], "cd '/var/www/it'\\''s' && exec $SHELL -l");
    }

    #[test]
    fn password_server_has_no_identity() {
        let arguments = ssh_arguments("deploy", "10.0.0.5", 22, None, None);
        assert_eq!(arguments, ["-p", "22", "-t", "deploy@10.0.0.5"]);
    }
}
