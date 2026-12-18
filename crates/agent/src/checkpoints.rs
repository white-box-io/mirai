//! Restore points taken before each agent turn, so "Restore to here" can put the project's files back.
//!
//! In a git repo the snapshot is a commit (never on a branch) under `refs/mirai/checkpoints/<thread>/<turn>`,
//! built with a private index file: your index, branches and stash are never touched. Outside git the files
//! are copied to `~/.mirai/checkpoints/<thread>/<turn>/`. `<turn>` is the chat item index of the user message
//! that started the turn. The last `KEEP_PER_THREAD` points of a thread are kept.

use anyhow::{Context as _, Result, bail};
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

const KEEP_PER_THREAD: usize = 20;
const MAX_COPY_FILES: usize = 3000;
const MAX_COPY_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_COPY_TOTAL_BYTES: u64 = 100 * 1024 * 1024;
const SKIPPED_FOLDERS: [&str; 9] = [".git", "node_modules", "target", "vendor", ".next", "dist", "build", "__pycache__", ".venv"];

/// One git or copy job at a time: two turns must not write the same private index.
static WORK_LOCK: Mutex<()> = Mutex::new(());
/// Turns that have a restore point, per thread, so the chat can ask without touching the disk each frame.
static KNOWN_TURNS: Mutex<Option<HashMap<String, Vec<usize>>>> = Mutex::new(None);

/// What a restore would do, relative to the folder the snapshot was taken in.
pub struct RestorePlan {
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

impl RestorePlan {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty()
    }
}

fn thread_dir(thread_id: &str) -> PathBuf {
    let safe: String = thread_id.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' { letter } else { '_' }).collect();
    paths::mirai_dir().join("checkpoints").join(safe)
}

fn meta_path(thread_id: &str) -> PathBuf {
    thread_dir(thread_id).join("meta.json")
}

fn read_meta(thread_id: &str) -> serde_json::Value {
    std::fs::read_to_string(meta_path(thread_id)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| serde_json::json!({}))
}

fn write_meta(thread_id: &str, folder: &str, turns: &[usize]) {
    let meta = serde_json::json!({ "folder": folder, "turns": turns });
    let _ = std::fs::create_dir_all(thread_dir(thread_id));
    let _ = std::fs::write(meta_path(thread_id), meta.to_string());
}

fn turns_from_meta(meta: &serde_json::Value) -> Vec<usize> {
    meta["turns"].as_array().map(|turns| turns.iter().filter_map(|turn| turn.as_u64().map(|turn| turn as usize)).collect()).unwrap_or_default()
}

/// True when a restore point exists for the turn that started at chat item `turn`.
pub fn has(thread_id: &str, turn: usize) -> bool {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let known = known.get_or_insert_with(HashMap::new);
    known.entry(thread_id.to_string()).or_insert_with(|| turns_from_meta(&read_meta(thread_id))).contains(&turn)
}

fn remember_turns(thread_id: &str, turns: &[usize]) {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.get_or_insert_with(HashMap::new).insert(thread_id.to_string(), turns.to_vec());
}

/// Drops the cached turn list and checkpoint folder of a deleted thread.
pub fn forget_thread(thread_id: &str) {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(known) = known.as_mut() {
        known.remove(thread_id);
    }
    let _ = std::fs::remove_dir_all(thread_dir(thread_id));
}

/// Drops cached turn lists of threads no longer in the hub.
pub fn prune_absent_threads(active: &std::collections::HashSet<&str>) {
    let mut known = KNOWN_TURNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(known) = known.as_mut() {
        known.retain(|thread_id, _| active.contains(thread_id.as_str()));
    }
}

fn git(root: &Path, index_file: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(["-c", "user.name=Mirai", "-c", "user.email=mirai@localhost", "-c", "core.autocrlf=false", "-c", "core.safecrlf=false"]);
    command.env("GIT_INDEX_FILE", index_file);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run_git(root: &Path, index_file: &Path, args: &[&str]) -> Result<String> {
    let output = git(root, index_file).args(args).output()?;
    if !output.status.success() {
        bail!("git {}: {}", args.first().copied().unwrap_or_default(), String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn repo_root(folder: &Path) -> Option<PathBuf> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(["rev-parse", "--show-toplevel"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok().filter(|output| output.status.success())?;
    Some(PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()))
}

fn ref_prefix(thread_id: &str) -> String {
    let safe = thread_dir(thread_id).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    format!("refs/mirai/checkpoints/{safe}")
}

/// Takes the restore point for the turn starting at chat item `turn`. Blocking: call off the UI thread.
/// Silent on failure: a missing checkpoint must never stop the turn.
pub fn take(folder: &str, thread_id: &str, turn: usize) {
    let _guard = WORK_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder_path = Path::new(folder);
    if !folder_path.is_dir() {
        return;
    }
    let outcome = match repo_root(folder_path) {
        Some(root) => take_in_git(&root, thread_id, turn).map(|_| root.to_string_lossy().into_owned()),
        None => take_by_copy(folder_path, thread_id, turn).map(|_| folder.to_string()),
    };
    let Ok(root) = outcome else { return };
    let mut turns = turns_from_meta(&read_meta(thread_id));
    turns.retain(|&known| known != turn);
    turns.push(turn);
    turns.sort_unstable();
    while turns.len() > KEEP_PER_THREAD {
        let oldest = turns.remove(0);
        drop_point(&root, thread_id, oldest);
    }
    write_meta(thread_id, &root, &turns);
    remember_turns(thread_id, &turns);
}

fn drop_point(root: &str, thread_id: &str, turn: usize) {
    let _ = run_git(Path::new(root), &index_path(thread_id), &["update-ref", "-d", &format!("{}/{turn}", ref_prefix(thread_id))]);
    let _ = std::fs::remove_dir_all(thread_dir(thread_id).join(turn.to_string()));
}

fn index_path(thread_id: &str) -> PathBuf {
    thread_dir(thread_id).join("index")
}

/// Starts the thread's index as a copy of the repo's own index: it carries file stat data, so the first
/// `add -A` only hashes changed files instead of the whole tree (minutes on a big repo).
fn seed_index(root: &Path, index_file: &Path) {
    let repo_index = run_git(root, index_file, &["rev-parse", "--absolute-git-dir"]).ok().map(|dir| PathBuf::from(dir.trim()).join("index"));
    let copied = repo_index.is_some_and(|source| source.is_file() && std::fs::copy(source, index_file).is_ok());
    if !copied {
        let _ = run_git(root, index_file, &["read-tree", "HEAD"]);
    }
}

fn tree_of_working_copy(root: &Path, thread_id: &str) -> Result<String> {
    let index_file = index_path(thread_id);
    std::fs::create_dir_all(thread_dir(thread_id))?;
    if !index_file.exists() {
        seed_index(root, &index_file);
    }
    run_git(root, &index_file, &["add", "-A"])?;
    Ok(run_git(root, &index_file, &["write-tree"])?.trim().to_string())
}

fn take_in_git(root: &Path, thread_id: &str, turn: usize) -> Result<()> {
    let tree = tree_of_working_copy(root, thread_id)?;
    let index_file = index_path(thread_id);
    let commit = run_git(root, &index_file, &["commit-tree", &tree, "-m", "Mirai checkpoint"])?;
    run_git(root, &index_file, &["update-ref", &format!("{}/{turn}", ref_prefix(thread_id)), commit.trim()])?;
    Ok(())
}

fn walk(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    let mut total = 0u64;
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder)?.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if !SKIPPED_FOLDERS.contains(&name.as_str()) {
                    pending.push(path);
                }
            } else if kind.is_file() {
                let size = entry.metadata()?.len();
                if size > MAX_COPY_FILE_BYTES {
                    continue;
                }
                total += size;
                if files.len() >= MAX_COPY_FILES || total > MAX_COPY_TOTAL_BYTES {
                    bail!("folder too big for a copy checkpoint");
                }
                let relative = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                files.push((relative, path));
            }
        }
    }
    Ok(files)
}

fn take_by_copy(folder: &Path, thread_id: &str, turn: usize) -> Result<()> {
    let files = walk(folder)?;
    let target = thread_dir(thread_id).join(turn.to_string());
    let _ = std::fs::remove_dir_all(&target);
    for (relative, source) in files {
        let destination = target.join(&relative);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&source, &destination)?;
    }
    std::fs::create_dir_all(&target)?;
    Ok(())
}

fn saved_folder(thread_id: &str, turn: usize) -> Result<String> {
    if !turns_from_meta(&read_meta(thread_id)).contains(&turn) {
        bail!("no restore point for this turn");
    }
    read_meta(thread_id)["folder"].as_str().map(String::from).context("restore point has no folder")
}

/// Files that a restore would rewrite or remove. Blocking.
pub fn plan_restore(thread_id: &str, turn: usize) -> Result<RestorePlan> {
    let _guard = WORK_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = saved_folder(thread_id, turn)?;
    if thread_dir(thread_id).join(turn.to_string()).is_dir() {
        plan_from_copy(Path::new(&folder), thread_id, turn)
    } else {
        plan_from_git(Path::new(&folder), thread_id, turn)
    }
}

fn plan_from_git(root: &Path, thread_id: &str, turn: usize) -> Result<RestorePlan> {
    let now_tree = tree_of_working_copy(root, thread_id)?;
    let snapshot = format!("{}/{turn}", ref_prefix(thread_id));
    let listing = run_git(root, &index_path(thread_id), &["diff-tree", "-r", "-z", "--name-status", "--no-renames", &snapshot, &now_tree])?;
    let mut parts = listing.split('\0').filter(|part| !part.is_empty());
    let mut plan = RestorePlan { changed: Vec::new(), removed: Vec::new() };
    while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
        match status {
            "A" => plan.removed.push(path.to_string()),
            _ => plan.changed.push(path.to_string()),
        }
    }
    Ok(plan)
}

fn plan_from_copy(folder: &Path, thread_id: &str, turn: usize) -> Result<RestorePlan> {
    let saved_root = thread_dir(thread_id).join(turn.to_string());
    let saved: HashMap<String, PathBuf> = walk(&saved_root)?.into_iter().collect();
    let now: HashMap<String, PathBuf> = walk(folder)?.into_iter().collect();
    let mut plan = RestorePlan { changed: Vec::new(), removed: Vec::new() };
    for (relative, saved_file) in &saved {
        let same = now.get(relative).is_some_and(|current| std::fs::read(current).ok() == std::fs::read(saved_file).ok());
        if !same {
            plan.changed.push(relative.clone());
        }
    }
    plan.removed = now.keys().filter(|relative| !saved.contains_key(*relative)).cloned().collect();
    plan.changed.sort();
    plan.removed.sort();
    Ok(plan)
}

/// Puts the files of the restore point back. Blocking. Returns how many files were rewritten or removed.
pub fn restore(thread_id: &str, turn: usize) -> Result<usize> {
    let plan = plan_restore(thread_id, turn)?;
    let _guard = WORK_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = PathBuf::from(saved_folder(thread_id, turn)?);
    if thread_dir(thread_id).join(turn.to_string()).is_dir() {
        let saved_root = thread_dir(thread_id).join(turn.to_string());
        for relative in &plan.changed {
            let destination = folder.join(relative);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(saved_root.join(relative), destination)?;
        }
    } else {
        write_from_git(&folder, thread_id, turn, &plan.changed)?;
    }
    for relative in &plan.removed {
        let _ = std::fs::remove_file(folder.join(relative));
    }
    Ok(plan.changed.len() + plan.removed.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_checkpoint_restores_files_and_leaves_your_index_alone() {
        let folder = std::env::temp_dir().join(format!("mirai-cp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        assert!(Command::new("git").arg("-C").arg(&folder).args(["init", "-q"]).output().unwrap().status.success());
        std::fs::write(folder.join("a.txt"), "one").unwrap();
        let thread = format!("test-thread-{}", std::process::id());
        take(folder.to_str().unwrap(), &thread, 3);
        assert!(has(&thread, 3));
        std::fs::write(folder.join("a.txt"), "two").unwrap();
        std::fs::write(folder.join("b.txt"), "new").unwrap();
        let plan = plan_restore(&thread, 3).unwrap();
        assert_eq!((plan.changed.len(), plan.removed.len()), (1, 1));
        restore(&thread, 3).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "one");
        assert!(!folder.join("b.txt").exists());
        let staged = Command::new("git").arg("-C").arg(&folder).args(["diff", "--cached", "--name-only"]).output().unwrap();
        assert!(staged.stdout.is_empty());
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::remove_dir_all(thread_dir(&thread));
    }
}

fn write_from_git(root: &Path, thread_id: &str, turn: usize, paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let restore_index = thread_dir(thread_id).join("index.restore");
    let _ = std::fs::remove_file(&restore_index);
    run_git(root, &restore_index, &["read-tree", &format!("{}/{turn}", ref_prefix(thread_id))])?;
    let mut checkout = git(root, &restore_index);
    checkout.args(["checkout-index", "-f", "-z", "--stdin"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = checkout.spawn()?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    for path in paths {
        stdin.write_all(path.as_bytes())?;
        stdin.write_all(&[0])?;
    }
    drop(stdin);
    let output = child.wait_with_output()?;
    let _ = std::fs::remove_file(&restore_index);
    if !output.status.success() {
        bail!("git checkout-index: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}
