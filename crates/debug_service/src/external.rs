//! Debug adapters Mirai does not start itself: the ones VS Code extensions bring (Java, Python, MuleSoft and any
//! other `contributes.debuggers`), which run inside the extension host. The window sets a provider once; a launch
//! whose type no built-in adapter takes asks it, and its adapter then works like any other.

use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use vscode_debug::dap::AdapterOutput;

use crate::transport::{AdapterConnection, AdapterStart};

/// An adapter someone else runs: how to send it DAP messages, how to stop it, what it sends back, and the launch
/// configuration as its extension resolved it.
pub struct ExternalAdapter {
    pub send: Box<dyn FnMut(&Value) -> Result<(), String> + Send>,
    pub close: Box<dyn FnMut() + Send>,
    pub output: Receiver<AdapterOutput>,
    pub config: Value,
}

/// Starts the adapter for a launch configuration in a project folder: `None` when no extension takes its type,
/// `Some(Err)` when one does and starting failed, `Some(Ok(None))` when the extension cancelled the launch.
pub type ExternalProvider = Arc<dyn Fn(&Value, &Path) -> Option<Result<Option<ExternalAdapter>, String>> + Send + Sync>;

static PROVIDER: Mutex<Option<ExternalProvider>> = Mutex::new(None);

/// Sets where launches of types Mirai has no adapter for go.
pub fn set_provider(provider: ExternalProvider) {
    *PROVIDER.lock().unwrap() = Some(provider);
}

/// What `start` found for a launch.
pub(crate) enum Started {
    Adapter { start: AdapterStart, config: Value },
    Cancelled,
}

/// The external adapter for `config`; `None` when no provider is set or none takes the type.
pub(crate) fn start(config: &Value, root: &Path) -> Option<Result<Started, String>> {
    let provider = PROVIDER.lock().unwrap().clone()?;
    let found = provider(config, root)?;
    Some(found.map(|adapter| match adapter {
        Some(adapter) => {
            let connection = ExternalConnection { send: adapter.send, close: adapter.close, closed: false };
            Started::Adapter { start: AdapterStart { connection: Box::new(connection), output: adapter.output, child_connector: None }, config: adapter.config }
        }
        None => Started::Cancelled,
    }))
}

struct ExternalConnection {
    send: Box<dyn FnMut(&Value) -> Result<(), String> + Send>,
    close: Box<dyn FnMut() + Send>,
    closed: bool,
}

impl AdapterConnection for ExternalConnection {
    fn send(&mut self, message: &Value) -> Result<(), String> {
        if self.closed {
            return Err("The debug adapter has stopped.".into());
        }
        (self.send)(message)
    }

    fn close(&mut self) {
        if !std::mem::replace(&mut self.closed, true) {
            (self.close)();
        }
    }
}

impl Drop for ExternalConnection {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::mpsc::channel;

    #[test]
    fn a_provider_takes_launches_and_closes_once() {
        let sent: Arc<Mutex<Vec<Value>>> = Arc::default();
        let closes: Arc<Mutex<u32>> = Arc::default();
        let (sent_by, closed_by) = (sent.clone(), closes.clone());
        set_provider(Arc::new(move |config: &Value, _: &Path| {
            if config["type"] != "mule-xml-debugger" {
                return None;
            }
            let (sent, closes) = (sent_by.clone(), closed_by.clone());
            let (_, output) = channel();
            Some(Ok(Some(ExternalAdapter {
                send: Box::new(move |message: &Value| {
                    sent.lock().unwrap().push(message.clone());
                    Ok(())
                }),
                close: Box::new(move || *closes.lock().unwrap() += 1),
                output,
                config: json!({ "type": "mule-xml-debugger", "resolved": true }),
            })))
        }));
        assert!(start(&json!({ "type": "php" }), Path::new("/p")).is_none());
        let Some(Ok(Started::Adapter { start: mut started, config })) = start(&json!({ "type": "mule-xml-debugger" }), Path::new("/p")) else { panic!("adapter expected") };
        assert_eq!(config["resolved"], true);
        started.connection.send(&json!({ "seq": 1 })).unwrap();
        started.connection.close();
        assert!(started.connection.send(&json!({ "seq": 2 })).is_err());
        drop(started);
        assert_eq!(sent.lock().unwrap().len(), 1);
        assert_eq!(*closes.lock().unwrap(), 1);
    }
}
