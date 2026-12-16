//! SSH with a password, and SFTP (password or key), through the pure-library `ssh2` (libssh2, no ssh.exe).
//! New hosts are accepted once and remembered in `~/.mirai/known_hosts`; a changed host key is refused.

use anyhow::{Context, Result, bail};
use ssh2::{HashType, RenameFlags, Session, Sftp as Ssh2Sftp};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use crate::Connection;
use crate::key_ssh::describe_by_shell;
use crate::known_hosts::{fingerprint_hex, verify_and_remember};
use crate::transport::{RemoteEntry, Transport, folder_chain, md5_by_download};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const IO_TIMEOUT_MILLISECONDS: u32 = 60_000;

fn open_session(connection: &Connection) -> Result<Session> {
    let address = (connection.host.as_str(), connection.port).to_socket_addrs()?.next().with_context(|| format!("cannot resolve {}", connection.host))?;
    let tcp = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).with_context(|| format!("cannot reach {}:{}", connection.host, connection.port))?;
    let mut session = Session::new()?;
    session.set_tcp_stream(tcp);
    session.set_timeout(IO_TIMEOUT_MILLISECONDS);
    session.handshake().context("SSH handshake failed")?;
    let hash = session.host_key_hash(HashType::Sha256).context("server sent no host key")?;
    verify_and_remember(&connection.host, connection.port, &fingerprint_hex(hash))?;
    login(&session, connection)?;
    Ok(session)
}

fn login(session: &Session, connection: &Connection) -> Result<()> {
    if connection.uses_password() {
        let password = connection.password().with_context(|| format!("no saved password for {}. Enter it in Settings → Connectors.", connection.name))?;
        session.userauth_password(&connection.user, &password).context("login failed (wrong user or password?)")?;
    } else {
        if !Path::new(&connection.key_path).is_file() {
            bail!("SSH key not found: {}", connection.key_path);
        }
        session.userauth_pubkey_file(&connection.user, None, Path::new(&connection.key_path), None).context("login with the key failed")?;
    }
    if !session.authenticated() {
        bail!("login was not accepted");
    }
    Ok(())
}

pub struct PasswordSsh {
    session: Session,
}

impl PasswordSsh {
    pub fn connect(connection: &Connection) -> Result<Self> {
        Ok(Self { session: open_session(connection)? })
    }
}

impl Transport for PasswordSsh {
    fn run(&self, command: &str, stdin: Option<&[u8]>) -> Result<(bool, Vec<u8>, String)> {
        let mut channel = self.session.channel_session()?;
        channel.exec(command)?;
        if let Some(bytes) = stdin {
            channel.write_all(bytes)?;
            channel.send_eof()?;
        }
        let mut stdout = Vec::new();
        channel.read_to_end(&mut stdout)?;
        let mut stderr = Vec::new();
        channel.stderr().read_to_end(&mut stderr)?;
        channel.wait_close()?;
        let ok = channel.exit_status()? == 0;
        Ok((ok, stdout, String::from_utf8_lossy(&stderr).trim().to_string()))
    }

    fn describe(&self) -> Result<String> {
        describe_by_shell(self)
    }
}

pub struct Sftp {
    sftp: Ssh2Sftp,
    // The sftp subsystem borrows the session's connection; keep the session alive with it.
    _session: Session,
}

impl Sftp {
    pub fn connect(connection: &Connection) -> Result<Self> {
        let session = open_session(connection)?;
        let sftp = session.sftp().context("the server does not offer SFTP")?;
        Ok(Self { sftp, _session: session })
    }
}

impl Transport for Sftp {
    fn has_shell(&self) -> bool {
        false
    }

    fn read_file(&self, remote_path: &str) -> Result<Vec<u8>> {
        let mut file = self.sftp.open(Path::new(remote_path)).with_context(|| format!("could not read {remote_path} on the server"))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn write_file(&self, remote_path: &str, bytes: &[u8]) -> Result<()> {
        let temporary = format!("{remote_path}.mirai-upload");
        let mut file = self.sftp.create(Path::new(&temporary)).with_context(|| format!("could not write {temporary}"))?;
        file.write_all(bytes)?;
        drop(file);
        let flags = RenameFlags::OVERWRITE | RenameFlags::ATOMIC | RenameFlags::NATIVE;
        if self.sftp.rename(Path::new(&temporary), Path::new(remote_path), Some(flags)).is_ok() {
            return Ok(());
        }
        // OpenSSH speaks SFTP v3, whose rename never replaces an existing file: remove it, then rename.
        let _ = self.sftp.unlink(Path::new(remote_path));
        self.sftp.rename(Path::new(&temporary), Path::new(remote_path), None).context("could not move the upload into place")?;
        Ok(())
    }

    fn md5(&self, remote_paths: &[String]) -> Result<HashMap<String, String>> {
        Ok(md5_by_download(remote_paths, |path| self.read_file(path).ok()))
    }

    fn mkdir_all(&self, remote_folder: &str) -> Result<()> {
        for folder in folder_chain(remote_folder) {
            if self.sftp.stat(Path::new(&folder)).is_err() {
                // Another parallel upload may have made it a moment ago.
                if let Err(error) = self.sftp.mkdir(Path::new(&folder), 0o755) {
                    if self.sftp.stat(Path::new(&folder)).is_err() {
                        return Err(error).with_context(|| format!("could not create {folder}"));
                    }
                }
            }
        }
        Ok(())
    }

    fn chown_like_root(&self, _reference_root: &str, _remote_paths: &[String]) -> Result<()> {
        Ok(())
    }

    fn list_folder(&self, remote_folder: &str) -> Result<Vec<RemoteEntry>> {
        let entries = self.sftp.readdir(Path::new(remote_folder)).with_context(|| format!("could not list {remote_folder}"))?;
        Ok(entries
            .into_iter()
            .filter_map(|(path, stat)| {
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some(RemoteEntry { name, is_folder: stat.is_dir(), size: stat.size.unwrap_or(0) })
            })
            .collect())
    }

    fn describe(&self) -> Result<String> {
        let home = self.sftp.realpath(Path::new(".")).context("SFTP did not answer")?;
        Ok(format!("connected over SFTP (start folder {})", home.display()))
    }
}
