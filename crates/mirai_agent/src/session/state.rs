use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use tokio::sync::watch;

use super::store::SessionStore;
use crate::keys::ProviderChoice;
use crate::mcp::{McpServerConfig, McpToolSet};
use crate::turn::History;

pub struct Session {
    pub id: String,
    pub cwd: PathBuf,
    pub history: RefCell<History>,
    pub provider: RefCell<ProviderChoice>,
    pub cancel: watch::Sender<bool>,
    pub running: Cell<bool>,
    /// Plan-first research: write, edit and shell are refused. Set by `session/set_mode`.
    pub read_only: Cell<bool>,
    pub store: SessionStore,
    /// MCP servers Mirai sent with `session/new` or `session/load`.
    pub mcp_servers: Vec<McpServerConfig>,
    /// Their tools, connected on the first prompt and kept for the session.
    pub mcp_tools: RefCell<Option<Rc<McpToolSet>>>,
    /// Files this session already read, so an unchanged re-read costs a line instead of the file.
    pub reads: crate::tools::context::ReadMemory,
}

impl Session {
    pub fn new(id: String, cwd: PathBuf, history: History, provider: ProviderChoice, store: SessionStore) -> Self {
        let (cancel, _) = watch::channel(false);
        Self {
            id,
            cwd,
            history: RefCell::new(history),
            provider: RefCell::new(provider),
            cancel,
            running: Cell::new(false),
            read_only: Cell::new(false),
            store,
            mcp_servers: Vec::new(),
            mcp_tools: RefCell::new(None),
            reads: Default::default(),
        }
    }

    pub fn with_mcp_servers(mut self, servers: Vec<McpServerConfig>) -> Self {
        self.mcp_servers = servers;
        self
    }
}

pub fn new_session_id(counter: u64) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    format!("ma-{millis:x}-{counter}")
}
