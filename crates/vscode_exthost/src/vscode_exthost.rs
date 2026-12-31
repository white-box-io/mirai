//! Parent side of the VS Code extension host connection: starts the host process on Node (or Bun), speaks
//! `PersistentProtocol` over a named pipe (a Unix socket elsewhere), and runs the Ready / init data / Initialized
//! handshake. No UI and no workspace: Mirai's workspace drives it through `Supervisor` and `Session`.
//!
//! Copied in large part from rscode's native/crates/exthost (see NOTICE), cut down to what Mirai needs.

pub mod activation_events;
pub mod app_host;
pub mod config;
pub mod console;
pub mod docs;
pub mod features;
pub mod frame;
pub mod main_thread;
#[cfg(windows)]
mod job;
pub mod node;
pub mod node_pty_shim;
pub mod pending;
#[cfg(windows)]
pub mod pipe;
pub mod proxy_ids;
mod raw_calls;
pub mod rpc;
pub mod scan;
pub mod session;
pub mod supervisor;
pub mod url_protocol;
pub mod utc;

use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use frame::{Frame, FrameReader, FrameType, encode_frame};
#[cfg(windows)]
use pipe::{Listener, Stream};

/// The name extensions see as `vscode.env.appName`.
pub const PRODUCT_NAME: &str = "Mirai";

/// The VS Code API version extensions see as `vscode.version`. Extensions check it against their `engines.vscode`
/// range (Intelephense needs ^1.82.0), so it must be the version of the host bundle, never Mirai's own version.
pub const VSCODE_API_VERSION: &str = "1.151.0";

/// Stops a console child of the GUI-subsystem app from opening a console window on Windows: it gets a console with no
/// window, and its own console children (git, language servers) share it.
pub fn hide_console(command: &mut Command) {
    // CREATE_NO_WINDOW
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    #[cfg(not(windows))]
    let _ = command;
}

/// Starts a console child that starts no console program of its own with no console at all on Windows (no
/// conhost.exe). Its stdio must be piped or null.
pub fn detach_console(command: &mut Command) {
    // DETACHED_PROCESS
    #[cfg(windows)]
    command.creation_flags(0x0000_0008);
    #[cfg(not(windows))]
    let _ = command;
}

/// Keep this guard until the child finishes. Windows closes the job, and kills the child with everything it
/// started, when Mirai exits, even if Mirai is killed and never runs its destructors.
#[must_use]
pub struct BackgroundJob {
    #[cfg(windows)]
    _handle: std::os::windows::io::OwnedHandle,
}

impl BackgroundJob {
    /// A console program with piped or null stdio and no console children of its own.
    pub fn spawn_leaf(command: &mut Command) -> std::io::Result<(Child, Self)> {
        detach_console(command);
        Self::spawn(command)
    }

    pub fn spawn(command: &mut Command) -> std::io::Result<(Child, Self)> {
        #[cfg(windows)]
        {
            let (child, handle) = job::spawn(command)?;
            Ok((child, Self { _handle: handle }))
        }
        #[cfg(not(windows))]
        Ok((command.spawn()?, Self {}))
    }
}

/// A random version 4 UUID, lower case with dashes.
pub fn generate_uuid() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the OS has a random source");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// The JavaScript runtime the extension host runs on. Node is Mirai's default (less memory with real extensions,
/// measured Dec 2026); Bun is a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Runtime {
    #[default]
    Node,
    Bun,
}

impl Runtime {
    pub fn name(self) -> &'static str {
        match self {
            Runtime::Node => "node",
            Runtime::Bun => "bun",
        }
    }

    fn runtime_args(self) -> &'static [&'static str] {
        match self {
            // Bun resolves require() of ESM-only packages through "module-sync" only with the flag (Node 22.10+ does
            // it by itself). Bun also loads `.env` from its working directory, which would put a project's keys into
            // every extension's process.env.
            Runtime::Bun => &["--conditions=module-sync", "--no-env-file"],
            Runtime::Node => &[],
        }
    }
}

/// One-byte messages of extensionHostProtocol.ts.
const MESSAGE_INITIALIZED: u8 = 1;
const MESSAGE_READY: u8 = 2;
const MESSAGE_TERMINATE: u8 = 3;

pub fn proxy_id(name: &str) -> u8 {
    let index = proxy_ids::PROXY_NAMES.iter().position(|n| *n == name).unwrap_or_else(|| panic!("unknown proxy {name}"));
    u8::try_from(index + 1).expect("more than 255 proxies")
}

pub fn proxy_name(rpc_id: u8) -> &'static str {
    // The ids are one-based, so 0 is no proxy.
    rpc_id.checked_sub(1).and_then(|index| proxy_ids::PROXY_NAMES.get(index as usize)).copied().unwrap_or("<unknown proxy>")
}

pub enum Incoming {
    Message(Vec<u8>),
    Closed,
    /// Work for the session that came from elsewhere (`Waker::wake`).
    Wake,
}

/// What a session waits on: its host's messages and the wakes of its `Waker`s.
pub struct Inbox {
    sender: Sender<Incoming>,
    receiver: Receiver<Incoming>,
}

impl Default for Inbox {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Inbox { sender, receiver }
    }
}

impl Inbox {
    pub fn waker(&self) -> Waker {
        Waker(self.sender.clone())
    }
}

/// Ends the session's wait for its host after work for it was queued elsewhere.
#[derive(Clone)]
pub struct Waker(Sender<Incoming>);

impl Waker {
    pub fn wake(&self) {
        let _ = self.0.send(Incoming::Wake);
    }
}

struct WriterState {
    stream: Stream,
    outgoing_id: u32,
    incoming_id: u32,
}

/// A started extension host. Dropping it sends Terminate and kills the process.
pub struct ExtensionHost {
    pub child: Child,
    _job: BackgroundJob,
    writer: Arc<Mutex<WriterState>>,
    incoming: Receiver<Incoming>,
    #[cfg_attr(windows, allow(dead_code))]
    socket_path: PathBuf,
}

pub struct HostOptions<'a> {
    pub runtime: Runtime,
    /// The runtime's executable (`node::find` for Node).
    pub executable: &'a Path,
    /// out-exthost/bootstrap-exthost.js
    pub entry: &'a Path,
    pub extra_env: Vec<(String, String)>,
    pub extra_args: Vec<String>,
    pub inbox: Inbox,
    /// How long the host has to connect and finish the handshake.
    pub timeout: Duration,
}

impl ExtensionHost {
    /// Starts the host and completes the handshake with `init_data` (an `IExtensionHostInitData`).
    pub fn start(options: HostOptions, init_data: &serde_json::Value) -> anyhow::Result<Self> {
        #[cfg(unix)]
        let socket_path = std::env::temp_dir().join(format!("mirai-exthost-{}-{}.sock", std::process::id(), generate_uuid()));
        #[cfg(windows)]
        let socket_path = PathBuf::from(pipe::random_ipc_handle());
        let mut listener = Listener::bind(&socket_path)?;

        let mut command = Command::new(options.executable);
        command
            .args(options.runtime.runtime_args())
            .args(options.extra_args)
            .arg(options.entry)
            .arg("--skipWorkspaceStorageLock")
            .env("VSCODE_EXTHOST_IPC_HOOK", &socket_path)
            .env("VSCODE_HANDLES_UNCAUGHT_ERRORS", "true")
            // Bun uploads crash reports unless DO_NOT_TRACK is set; Mirai sends nothing.
            .env("DO_NOT_TRACK", "1")
            .envs(options.extra_env)
            .stdin(std::process::Stdio::null());
        hide_console(&mut command);
        let (child, _job) = BackgroundJob::spawn(&mut command)?;

        let stream = accept_with_timeout(&mut listener, options.timeout)?;
        let reader_stream = stream.try_clone()?;
        let writer = Arc::new(Mutex::new(WriterState { stream, outgoing_id: 0, incoming_id: 0 }));
        let Inbox { sender, receiver: incoming } = options.inbox;
        spawn_reader(reader_stream, writer.clone(), sender);

        let host = ExtensionHost { child, _job, writer, incoming, socket_path };
        host.expect_one_byte(MESSAGE_READY, options.timeout)?;
        host.send(serde_json::to_vec(init_data)?);
        host.expect_one_byte(MESSAGE_INITIALIZED, options.timeout)?;
        Ok(host)
    }

    fn expect_one_byte(&self, expected: u8, timeout: Duration) -> anyhow::Result<()> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.incoming.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Incoming::Message(bytes)) if bytes == [expected] => return Ok(()),
                Ok(Incoming::Message(bytes)) => anyhow::bail!("expected handshake message {expected}, got {bytes:?}"),
                Ok(Incoming::Closed) => anyhow::bail!("extension host closed the pipe during the handshake"),
                // The work stays queued for the session's first look after the handshake.
                Ok(Incoming::Wake) => {}
                Err(_) => anyhow::bail!("extension host sent no handshake message {expected} within {timeout:?}"),
            }
        }
    }

    /// Sends one Regular message (an RPC message after the handshake).
    pub fn send(&self, data: Vec<u8>) {
        let mut writer = self.writer.lock().unwrap();
        writer.outgoing_id += 1;
        let frame = Frame { kind: FrameType::Regular, id: writer.outgoing_id, ack: writer.incoming_id, data };
        write_frame(&mut writer.stream, &frame);
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Option<Incoming> {
        self.incoming.recv_timeout(timeout).ok()
    }

    pub fn try_recv(&self) -> Option<Incoming> {
        self.incoming.try_recv().ok()
    }

    /// `MessageType.Terminate`: the host deactivates its extensions (at most 5 s) and exits.
    pub fn terminate(&self) {
        self.send(vec![MESSAGE_TERMINATE]);
    }

    /// Sends Terminate and waits up to `grace` for the host to exit by itself, then kills it.
    pub fn shut_down(&mut self, grace: Duration) {
        self.terminate();
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Drop kills it if it is still running.
    }

    /// Whether the host process has exited, with its exit code when it has one.
    pub fn exited(&mut self) -> Option<Option<i32>> {
        self.child.try_wait().ok().flatten().map(|status| status.code())
    }
}

impl Drop for ExtensionHost {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.terminate();
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

fn spawn_reader(mut stream: Stream, writer: Arc<Mutex<WriterState>>, sender: Sender<Incoming>) {
    std::thread::Builder::new()
        .name("exthost-reader".into())
        .spawn(move || {
            let mut reader = FrameReader::default();
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                let n = match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                reader.push(&chunk[..n]);
                let mut received_regular = false;
                while let Ok(Some(frame)) = reader.next_frame() {
                    if frame.kind != FrameType::Regular {
                        continue;
                    }
                    let mut state = writer.lock().unwrap();
                    if frame.id != state.incoming_id + 1 {
                        continue;
                    }
                    state.incoming_id = frame.id;
                    drop(state);
                    received_regular = true;
                    if sender.send(Incoming::Message(frame.data)).is_err() {
                        return;
                    }
                }
                // Upstream acks within 2 s; on a local pipe an immediate ack per read costs nothing.
                if received_regular {
                    let mut state = writer.lock().unwrap();
                    let ack = Frame { kind: FrameType::Ack, id: 0, ack: state.incoming_id, data: Vec::new() };
                    write_frame(&mut state.stream, &ack);
                }
            }
            let _ = sender.send(Incoming::Closed);
        })
        .expect("spawn exthost reader thread");
}

fn write_frame(stream: &mut Stream, frame: &Frame) {
    let mut bytes = Vec::with_capacity(frame::HEADER_LENGTH + frame.data.len());
    encode_frame(frame, &mut bytes);
    // A failed write means the host is gone; the reader thread reports Closed.
    let _ = stream.write_all(&bytes);
}

#[cfg(windows)]
fn accept_with_timeout(listener: &mut Listener, timeout: Duration) -> anyhow::Result<Stream> {
    Ok(listener.accept(Some(timeout))?)
}

#[cfg(unix)]
fn accept_with_timeout(listener: &mut Listener, timeout: Duration) -> anyhow::Result<Stream> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                return Ok(stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                anyhow::ensure!(Instant::now() < deadline, "extension host did not connect within {timeout:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_version_4() {
        let uuid = generate_uuid();
        assert_eq!(uuid.len(), 36);
        assert_eq!(uuid.as_bytes()[14], b'4');
        assert!(matches!(uuid.as_bytes()[19], b'8' | b'9' | b'a' | b'b'), "{uuid}");
        assert_ne!(uuid, generate_uuid());
    }

    #[test]
    fn proxy_name_tolerates_rpc_id_zero() {
        assert_eq!(proxy_name(0), "<unknown proxy>");
    }

    #[test]
    fn proxy_ids_round_trip() {
        let id = proxy_id("ExtHostExtensionService");
        assert_eq!(proxy_name(id), "ExtHostExtensionService");
    }
}
