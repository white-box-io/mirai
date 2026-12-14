//! Windows' own OpenSSH (`ssh.exe`), key only (BatchMode: never asks for a password).
//! Files move as bytes over ssh (`cat`), not scp: OpenSSH 9+ scp talks SFTP and treats shell quotes literally.

use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::Connection;
use crate::transport::Transport;

/// ssh.exe exits 255 when it could not connect; any other code is the remote command's own.
const SSH_CONNECTION_FAILED: i32 = 255;

pub struct KeySsh {
    connection: Connection,
}

impl KeySsh {
    pub fn new(connection: &Connection) -> Result<Self> {
        if !Path::new(&connection.key_path).is_file() {
            bail!("SSH key not found: {}", connection.key_path);
        }
        Ok(Self { connection: connection.clone() })
    }
}

fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn common_options(connection: &Connection) -> Vec<String> {
    vec![
        "-i".into(),
        connection.key_path.clone(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=15".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
    ]
}

/// Drops OpenSSH's own "** WARNING ..." lines (e.g. the post-quantum key exchange notice), keeping real errors.
pub fn without_ssh_warnings(stderr: &str) -> String {
    stderr.lines().filter(|line| !line.starts_with("**")).collect::<Vec<_>>().join("\n").trim().to_string()
}

impl Transport for KeySsh {
    fn run(&self, remote_command: &str, stdin_bytes: Option<&[u8]>) -> Result<(bool, Vec<u8>, String)> {
        let connection = &self.connection;
        let mut command = Command::new("ssh.exe");
        command
            .args(common_options(connection))
            .arg("-p")
            .arg(connection.port.to_string())
            .arg(format!("{}@{}", connection.user, connection.host))
            .arg(remote_command)
            .stdin(if stdin_bytes.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_window(&mut command);
        let mut child = command.spawn().context("start ssh.exe (Windows OpenSSH client)")?;
        if let (Some(bytes), Some(mut stdin)) = (stdin_bytes, child.stdin.take()) {
            use std::io::Write;
            stdin.write_all(bytes)?;
        }
        let output = child.wait_with_output()?;
        if output.status.code() == Some(SSH_CONNECTION_FAILED) {
            bail!("ssh failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok((output.status.success(), output.stdout, without_ssh_warnings(&String::from_utf8_lossy(&output.stderr))))
    }

    fn describe(&self) -> Result<String> {
        describe_by_shell(self)
    }
}

/// "echo mirai-ok; hostname" over a shell transport.
pub fn describe_by_shell(transport: &dyn Transport) -> Result<String> {
    let (ok, stdout, stderr) = transport.run("echo mirai-ok; hostname", None)?;
    let text = String::from_utf8_lossy(&stdout);
    if !ok || !text.contains("mirai-ok") {
        bail!("{}", if stderr.is_empty() { "no answer".to_string() } else { stderr });
    }
    Ok(format!("connected to {}", text.lines().nth(1).unwrap_or("the server").trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_warning_lines_are_dropped() {
        let stderr = "** WARNING: connection is not using a post-quantum key exchange\n** more\nPermission denied\n";
        assert_eq!(without_ssh_warnings(stderr), "Permission denied");
    }
}
