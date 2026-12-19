//! The live feed: every agent's reads and edits reach the project's brain as they happen, so the brain
//! knows which files are hot, who touched what, and which reads were wasted re-reads.
//! `send` never blocks: events go to one background thread that writes them to the right brain.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::mpsc::{self, Sender};

/// One agent action on a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Read,
    /// A read of a file that had not changed since this agent last read it.
    Reread,
    Edit,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Action::Read => "read",
            Action::Reread => "reread",
            Action::Edit => "edit",
        }
    }
}

struct Event {
    root: PathBuf,
    thread: String,
    agent: String,
    action: Action,
    path: String,
}

static FEED: LazyLock<Option<Sender<Event>>> = LazyLock::new(|| {
    let (sender, receiver) = mpsc::channel::<Event>();
    std::thread::Builder::new()
        .name("brain-feed".into())
        .spawn(move || {
            for event in receiver {
                let Ok(brain) = crate::shared(&event.root) else { continue };
                let mut brain = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Err(error) = brain.record(&event.thread, &event.agent, event.action.name(), &event.path) {
                    eprintln!("brain feed: {error}");
                }
            }
        })
        .ok()
        .map(|_| sender)
});

/// The project a file or folder belongs to: the nearest folder up from it that holds `.git`.
/// None outside a project, so a stray folder (a home folder, a drive root) never gets a brain.
pub fn project_root(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|candidate| candidate.join(".git").exists()).map(Path::to_path_buf)
}

/// Whose brain an agent working in `cwd` feeds: its git project, else the folder itself, which is how
/// the Brain tab and the mirai-brain tools pick it too (a project folder need not be a git repo).
pub fn brain_root(cwd: &Path) -> Option<PathBuf> {
    project_root(cwd).or_else(|| cwd.is_dir().then(|| cwd.to_path_buf()))
}

/// Sends one action to the brain of the project holding `cwd`. Returns at once.
pub fn send(cwd: &str, thread: &str, agent: &str, action: Action, path: &str) {
    if path.trim().is_empty() {
        return;
    }
    let Some(root) = brain_root(Path::new(cwd)) else { return };
    let absolute = if Path::new(path).is_absolute() { PathBuf::from(path) } else { Path::new(cwd).join(path) };
    if !absolute.starts_with(&root) && !absolute.to_string_lossy().to_lowercase().starts_with(&root.to_string_lossy().to_lowercase()) {
        return;
    }
    if let Some(feed) = FEED.as_ref() {
        let _ = feed.send(Event { root, thread: thread.to_string(), agent: agent.to_string(), action, path: absolute.to_string_lossy().into_owned() });
    }
}
