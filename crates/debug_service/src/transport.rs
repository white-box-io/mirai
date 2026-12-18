//! Starting a debug adapter over stdio or a TCP server, and carrying its DAP messages.

use std::io::{BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use vscode_debug::dap::{AdapterCommand, AdapterOutput, AdapterProcess, encode, read_messages};

/// Sends DAP messages to an adapter. The receiver of `AdapterOutput` is returned alongside.
pub trait AdapterConnection: Send {
    fn send(&mut self, message: &Value) -> Result<(), String>;
    fn close(&mut self);
}

/// Opens another connection to the same adapter server, for a child session.
pub type ChildConnector = Box<dyn Fn() -> Result<(Box<dyn AdapterConnection>, Receiver<AdapterOutput>), String> + Send>;

/// What to start: a command, plus the TCP port when the adapter is a server.
#[derive(Clone, Debug)]
pub struct AdapterLaunch {
    pub command: AdapterCommand,
    pub tcp_port: Option<u16>,
}

/// The live connection and any way to open child sessions.
pub struct AdapterStart {
    pub connection: Box<dyn AdapterConnection>,
    pub output: Receiver<AdapterOutput>,
    pub child_connector: Option<ChildConnector>,
}

/// Starts an adapter and returns its connection and message stream.
pub type AdapterLauncher = Box<dyn Fn(&AdapterLaunch, &Path) -> Result<AdapterStart, String> + Send>;

/// Picks a free local port for an adapter server.
pub fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| format!("Couldn't pick a port for the debug adapter: {error}"))?;
    listener.local_addr().map(|address| address.port()).map_err(|error| format!("Couldn't read the debug adapter's port: {error}"))
}

struct ProcessConnection {
    process: AdapterProcess,
}

impl AdapterConnection for ProcessConnection {
    fn send(&mut self, message: &Value) -> Result<(), String> {
        self.process.send(message).map_err(|error| format!("Couldn't send to the debug adapter: {error}"))
    }

    fn close(&mut self) {
        self.process.kill();
    }
}

struct TcpConnection {
    stream: TcpStream,
    child: Option<Child>,
}

impl AdapterConnection for TcpConnection {
    fn send(&mut self, message: &Value) -> Result<(), String> {
        self.stream.write_all(&encode(message)).map_err(|error| format!("Couldn't send to the debug adapter: {error}"))?;
        self.stream.flush().map_err(|error| format!("Couldn't send to the debug adapter: {error}"))
    }

    fn close(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for TcpConnection {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn launch_process(launch: &AdapterLaunch, cwd: &Path) -> Result<AdapterStart, String> {
    match launch.tcp_port {
        Some(port) => spawn_tcp(&launch.command, cwd, port),
        None => spawn_stdio(&launch.command, cwd),
    }
}

pub fn process_launcher() -> AdapterLauncher {
    Box::new(launch_process)
}

fn spawn_stdio(command: &AdapterCommand, cwd: &Path) -> Result<AdapterStart, String> {
    let (process, output) = AdapterProcess::start(command, Some(cwd))?;
    Ok(AdapterStart { connection: Box::new(ProcessConnection { process }), output, child_connector: None })
}

fn spawn_tcp(command: &AdapterCommand, cwd: &Path, port: u16) -> Result<AdapterStart, String> {
    let mut process = Command::new(&command.program);
    process.args(&command.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    process.current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let child = process.spawn().map_err(|error| format!("Couldn't start the debug adapter \"{}\": {error}", command.program))?;
    let stream = match connect_tcp(port) {
        Ok(stream) => stream,
        Err(error) => {
            let mut child = child;
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let (connection, output) = tcp_connection(stream, Some(child))?;
    let connector: ChildConnector = Box::new(move || {
        let stream = connect_tcp(port)?;
        tcp_connection(stream, None)
    });
    Ok(AdapterStart { connection, output, child_connector: Some(connector) })
}

fn connect_tcp(port: u16) -> Result<TcpStream, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => return Ok(stream),
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(format!("Couldn't connect to the debug adapter on port {port}: {error}")),
        }
    }
}

fn tcp_connection(stream: TcpStream, child: Option<Child>) -> Result<(Box<dyn AdapterConnection>, Receiver<AdapterOutput>), String> {
    let reader = match stream.try_clone() {
        Ok(reader) => reader,
        Err(error) => {
            let mut child = child;
            if let Some(child) = child.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            return Err(format!("Couldn't read from the debug adapter: {error}"));
        }
    };
    let (sender, receiver) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("debug-adapter-tcp-reader".into())
        .spawn(move || read_messages(BufReader::new(reader), &sender));
    if let Err(error) = spawned {
        let mut child = child;
        if let Some(child) = child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        return Err(format!("Couldn't start the debug adapter reader: {error}"));
    }
    Ok((Box::new(TcpConnection { stream, child }), receiver))
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::time::Duration;

    use serde_json::json;
    use vscode_debug::dap::Decoder;

    use super::*;

    #[test]
    fn tcp_connection_uses_content_length_framing() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut decoder = Decoder::default();
            let mut buffer = [0u8; 1024];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                if read == 0 {
                    break;
                }
                decoder.push(&buffer[..read]);
                if let Some(Ok(message)) = decoder.next_message() {
                    assert_eq!(message["command"], "initialize");
                    let response = json!({ "type": "response", "seq": 1, "request_seq": message["seq"], "command": "initialize", "success": true });
                    stream.write_all(&encode(&response)).unwrap();
                    stream.flush().unwrap();
                    break;
                }
            }
        });
        let stream = connect_tcp(port).unwrap();
        let (mut connection, output) = tcp_connection(stream, None).unwrap();
        connection.send(&json!({ "type": "request", "seq": 1, "command": "initialize" })).unwrap();
        match output.recv_timeout(Duration::from_secs(2)).unwrap() {
            AdapterOutput::Message(message) => assert_eq!(message["command"], "initialize"),
            other => panic!("unexpected adapter output: {other:?}"),
        }
        connection.close();
        server.join().unwrap();
    }
}
