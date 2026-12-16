//! Plain FTP through `suppaftp`. No shell: md5 is computed here from downloaded bytes.
//! (Not encrypted: FTPS is not supported yet.)

use anyhow::{Context, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;
use std::net::ToSocketAddrs;
use std::time::Duration;
use suppaftp::FtpStream;
use suppaftp::types::FileType;

use crate::Connection;
use crate::transport::{Transport, folder_chain, md5_by_download};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

pub struct Ftp {
    stream: RefCell<FtpStream>,
}

impl Ftp {
    pub fn connect(connection: &Connection) -> Result<Self> {
        let port = connection.effective_port();
        let address = (connection.host.as_str(), port).to_socket_addrs()?.next().with_context(|| format!("cannot resolve {}", connection.host))?;
        let mut stream = FtpStream::connect_timeout(address, CONNECT_TIMEOUT).with_context(|| format!("cannot reach {}:{}", connection.host, port))?;
        let password = connection.password().with_context(|| format!("no saved password for {}. Enter it in Settings → Connectors.", connection.name))?;
        stream.login(connection.user.as_str(), password.as_str()).context("FTP login failed (wrong user or password?)")?;
        stream.transfer_type(FileType::Binary)?;
        Ok(Self { stream: RefCell::new(stream) })
    }
}

impl Transport for Ftp {
    fn has_shell(&self) -> bool {
        false
    }

    fn read_file(&self, remote_path: &str) -> Result<Vec<u8>> {
        let buffer = self.stream.borrow_mut().retr_as_buffer(remote_path).with_context(|| format!("could not read {remote_path} on the server"))?;
        Ok(buffer.into_inner())
    }

    fn write_file(&self, remote_path: &str, bytes: &[u8]) -> Result<()> {
        let temporary = format!("{remote_path}.mirai-upload");
        let mut stream = self.stream.borrow_mut();
        stream.put_file(temporary.as_str(), &mut Cursor::new(bytes)).with_context(|| format!("could not write {temporary}"))?;
        let _ = stream.rm(remote_path);
        stream.rename(temporary.as_str(), remote_path).context("could not move the upload into place")?;
        Ok(())
    }

    fn md5(&self, remote_paths: &[String]) -> Result<HashMap<String, String>> {
        Ok(md5_by_download(remote_paths, |path| self.read_file(path).ok()))
    }

    fn mkdir_all(&self, remote_folder: &str) -> Result<()> {
        let mut stream = self.stream.borrow_mut();
        for folder in folder_chain(remote_folder) {
            if stream.cwd(folder.as_str()).is_err() {
                // Another parallel upload may have made it a moment ago.
                if let Err(error) = stream.mkdir(folder.as_str()) {
                    if stream.cwd(folder.as_str()).is_err() {
                        return Err(error).with_context(|| format!("could not create {folder}"));
                    }
                }
            }
        }
        let _ = stream.cwd("/");
        Ok(())
    }

    fn chown_like_root(&self, _reference_root: &str, _remote_paths: &[String]) -> Result<()> {
        Ok(())
    }

    fn describe(&self) -> Result<String> {
        let folder = self.stream.borrow_mut().pwd().context("FTP did not answer")?;
        Ok(format!("connected over FTP (start folder {folder})"))
    }
}
