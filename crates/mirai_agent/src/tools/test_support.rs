use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use std::sync::Arc;

use tokio::sync::watch;

use super::context::ToolContext;

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

pub struct TestDir {
    pub path: PathBuf,
    pub cancel_sender: Arc<watch::Sender<bool>>,
    pub ctx: ToolContext,
}

impl TestDir {
    pub fn new() -> Self {
        let unique = NEXT_FOLDER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("mirai_agent_test_{}_{unique}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create test folder");
        let (cancel_sender, cancel) = watch::channel(false);
        let ctx = ToolContext { cwd: path.clone(), cancel, read_only: false, reads: Default::default(), approver: None };
        Self { path, cancel_sender: Arc::new(cancel_sender), ctx }
    }

    pub fn write_file(&self, relative_path: &str, content: &str) {
        let full_path = self.path.join(relative_path);
        std::fs::create_dir_all(full_path.parent().expect("parent")).expect("create folder");
        std::fs::write(full_path, content).expect("write file");
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
