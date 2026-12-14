//! Git checkpoints for projects that use them (local git, no GitHub needed):
//! - a "server" commit of the files every pull or verified upload brought in line with the server,
//! - a "before" and an "after" commit around every worker turn, named after the thread.
//! The last server commit of a file is then the safe baseline: what differs from it is what needs uploading,
//! and an upload compares the live server copy with it before replacing anything.
//!
//! Checkpoints are on per project (`~/.mirai/project_mcp.json`, `git_checkpoints`), by default only for
//! projects linked to a server. They never push anywhere.

use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

const KIND_TRAILER: &str = "Mirai-Kind";
const THREAD_TRAILER: &str = "Mirai-Thread";
/// Server checkpoints list their files here, so a checkpoint counts even when it changed nothing
/// (the "after" checkpoint already held those bytes).
const FILES_TRAILER: &str = "Mirai-Files";
/// How far back the baseline lookup reads server checkpoints.
const SERVER_CHECKPOINTS_READ: &str = "-n500";
const DEFAULT_GITIGNORE: &str = "# Mirai defaults for a server project: keep heavy and secret files out of git.\n\
vendor/\nnode_modules/\n\
# Uncomment these if you want to exclude them from git:\n\
# .env\n\
# *.log\n\
# *.sql\n\
*.zip\n*.rar\n*.sql.gz\nuploads/\nupload/\ncache/\ntmp/\n";

/// One git command at a time per process: checkpoints of two threads must not race on the index lock.
static GIT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CheckpointKind {
    Server,
    Before,
    After,
}

impl CheckpointKind {
    fn label(self) -> &'static str {
        match self {
            CheckpointKind::Server => "server",
            CheckpointKind::Before => "before",
            CheckpointKind::After => "after",
        }
    }
}

fn git(root: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(["-c", "user.name=Mirai", "-c", "user.email=mirai@localhost", "-c", "core.autocrlf=false"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run(root: &Path, args: &[&str]) -> Result<String> {
    let output = git(root).args(args).output()?;
    if !output.status.success() {
        bail!("git {}: {}", args.first().copied().unwrap_or_default(), String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The repository root that holds `folder`, if any.
pub fn repo_root(folder: &Path) -> Option<PathBuf> {
    let start = if folder.is_dir() { folder } else { folder.parent()? };
    run(start, &["rev-parse", "--show-toplevel"]).ok().map(|text| PathBuf::from(text.trim()))
}

fn settings_path() -> PathBuf {
    paths::mirai_dir().join("project_mcp.json")
}

fn same_folder(first: &str, second: &str) -> bool {
    let normalize = |path: &str| path.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    normalize(first) == normalize(second)
}

fn is_inside(path: &str, folder: &str) -> bool {
    let normalize = |path: &str| path.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (path, folder) = (normalize(path), normalize(folder));
    path == folder || path.starts_with(&format!("{folder}\\"))
}

/// The saved choice for the project holding `path`, or None when the user never chose (then: on for
/// server projects).
fn saved_choice(path: &str) -> Option<bool> {
    let settings: Value = std::fs::read_to_string(settings_path()).ok().and_then(|text| serde_json::from_str(&text).ok())?;
    settings.get("git_checkpoints")?.as_object()?.iter().filter(|(folder, _)| is_inside(path, folder)).max_by_key(|(folder, _)| folder.len()).and_then(|(_, on)| on.as_bool())
}

pub fn is_on(project: &str) -> bool {
    saved_choice(project).unwrap_or_else(|| crate::connection_for(project).is_some())
}

pub fn set_on(project: &str, on: bool) -> Result<()> {
    let path = settings_path();
    let mut settings: Value = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| json!({}));
    if !settings.get("git_checkpoints").is_some_and(Value::is_object) {
        settings["git_checkpoints"] = json!({});
    }
    let entries = settings["git_checkpoints"].as_object_mut().expect("just made an object");
    let old_key = entries.keys().find(|folder| same_folder(folder, project)).cloned();
    if let Some(old_key) = old_key {
        entries.remove(&old_key);
    }
    entries.insert(project.to_string(), json!(on));
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(&settings)?)?;
    std::fs::rename(temporary, &path)?;
    Ok(())
}

/// `git init` with Mirai's default `.gitignore` (kept if one exists) and a first snapshot commit. It is not a
/// server baseline: files get one when they are first pulled or uploaded.
pub fn init_repo(project: &Path) -> Result<()> {
    run(project, &["init"])?;
    let gitignore = project.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(&gitignore, DEFAULT_GITIGNORE)?;
    }
    commit_all(project, CheckpointKind::Before, "first snapshot of the project", None)?;
    Ok(())
}

fn message(kind: CheckpointKind, summary: &str, thread_id: Option<&str>) -> String {
    let mut text = format!("Mirai {}: {summary}\n\n{KIND_TRAILER}: {}", kind.label(), kind.label());
    if let Some(thread_id) = thread_id {
        text.push_str(&format!("\n{THREAD_TRAILER}: {thread_id}"));
    }
    text
}

/// Commits everything that changed. Ok(false) when there was nothing to commit.
pub fn commit_all(root: &Path, kind: CheckpointKind, summary: &str, thread_id: Option<&str>) -> Result<bool> {
    let _guard = GIT_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    run(root, &["add", "-A"])?;
    if run(root, &["diff", "--cached", "--quiet"]).is_ok() {
        return Ok(false);
    }
    run(root, &["commit", "--no-verify", "-q", "-m", &message(kind, summary, thread_id)])?;
    Ok(true)
}

fn relative_paths(root: &Path, files: &[PathBuf]) -> Vec<String> {
    files.iter().filter_map(|file| file.strip_prefix(root).ok()).map(|path| path.to_string_lossy().replace('\\', "/")).collect()
}

/// A server checkpoint of these files (absolute paths). It is always made: when the files already match
/// HEAD it is an empty commit (made without touching the index, so nothing you staged slips in).
pub fn commit_server_files(root: &Path, files: &[PathBuf], summary: &str) -> Result<()> {
    let relative = relative_paths(root, files);
    if relative.is_empty() {
        return Ok(());
    }
    let commit_message = format!("{}\n{FILES_TRAILER}: {}", message(CheckpointKind::Server, summary, None), relative.join(", "));
    let _guard = GIT_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut add = vec!["add", "--"];
    add.extend(relative.iter().map(String::as_str));
    run(root, &add)?;
    let mut changed = vec!["diff", "--cached", "--quiet", "HEAD", "--"];
    changed.extend(relative.iter().map(String::as_str));
    if run(root, &changed).is_err() {
        let mut commit = vec!["commit", "--no-verify", "-q", "-m", commit_message.as_str(), "--"];
        commit.extend(relative.iter().map(String::as_str));
        run(root, &commit)?;
        return Ok(());
    }
    let tree = run(root, &["rev-parse", "HEAD^{tree}"])?;
    let commit = run(root, &["commit-tree", tree.trim(), "-p", "HEAD", "-m", &commit_message])?;
    run(root, &["update-ref", "-m", "mirai server checkpoint", "HEAD", commit.trim()])?;
    Ok(())
}

/// The newest server checkpoint that covers `relative`: by its file list, or (older checkpoints) by touching it.
fn server_commit_for(root: &Path, relative: &str) -> Option<String> {
    let grep = format!("--grep=^{KIND_TRAILER}: server$");
    let records = run(root, &["log", SERVER_CHECKPOINTS_READ, &grep, "--format=%H%x1f%B%x1e"]).ok()?;
    let listed = records.split('\u{1e}').find_map(|record| {
        let (hash, body) = record.trim().split_once('\u{1f}')?;
        let files = body.lines().find_map(|line| line.strip_prefix(&format!("{FILES_TRAILER}: ")))?;
        files.split(", ").any(|file| file == relative).then(|| hash.to_string())
    });
    listed.or_else(|| {
        let touching = run(root, &["log", "-1", "--format=%H", &grep, "--", relative]).ok()?;
        Some(touching.trim().to_string()).filter(|hash| !hash.is_empty())
    })
}

/// The file as of its last server checkpoint (what the server had), or None if it never had one.
pub fn server_baseline(local: &Path) -> Option<Vec<u8>> {
    let root = repo_root(local)?;
    let relative = local.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
    let commit = server_commit_for(&root, &relative)?;
    let output = git(&root).args(["show", &format!("{commit}:{relative}")]).output().ok()?;
    output.status.success().then_some(output.stdout)
}

/// The file as it was right before `thread_id` first worked (its first "before" checkpoint). Empty when the
/// thread created the file. None without a repository or a checkpoint for that thread.
/// The file as the last commit has it; Some("") when the commit does not have it (a new file).
pub fn text_at_head(local: &Path) -> Option<String> {
    let root = repo_root(local)?;
    let relative = local.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
    let output = git(&root).args(["show", &format!("HEAD:{relative}")]).output().ok()?;
    Some(if output.status.success() { String::from_utf8_lossy(&output.stdout).into_owned() } else { String::new() })
}

/// The file as it was right before the thread's latest turn. A turn that changed nothing since the last
/// checkpoint makes no "before" commit, so: the newest checkpoint when it is a "before" (a turn is running),
/// else the one under the newest "after".
pub fn base_before_last_turn(local: &Path, thread_id: &str) -> Option<BaseText> {
    let root = repo_root(local)?;
    let relative = local.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
    let thread_grep = format!("--grep=^{THREAD_TRAILER}: {thread_id}$");
    let after_grep = format!("--grep=^{KIND_TRAILER}: after$");
    let all = run(&root, &["log", "--format=%H", &thread_grep]).ok()?;
    let afters = run(&root, &["log", "--all-match", "--format=%H", &thread_grep, &after_grep]).ok()?;
    let newest_first: Vec<&str> = all.lines().map(str::trim).filter(|hash| !hash.is_empty()).collect();
    let newest_is_after = newest_first.first().is_some_and(|newest| afters.lines().any(|after| after.trim() == *newest));
    let chosen = if newest_is_after { newest_first.get(1)? } else { newest_first.first()? };
    base_in_commit(&root, chosen, &relative)
}

/// The file as it was right before the thread first worked. Empty when the thread created the file.
pub fn text_before_thread(local: &Path, thread_id: &str) -> Option<String> {
    base_before_thread(local, thread_id).map(|base| base.text)
}

/// A file's text in a checkpoint, and whether the checkpoint had the file at all (an empty file that existed is not a new file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseText {
    pub text: String,
    pub existed: bool,
}

pub fn base_before_thread(local: &Path, thread_id: &str) -> Option<BaseText> {
    let root = repo_root(local)?;
    let relative = local.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
    let thread_grep = format!("--grep=^{THREAD_TRAILER}: {thread_id}$");
    let kind_grep = format!("--grep=^{KIND_TRAILER}: before$");
    let commits = run(&root, &["log", "--all-match", "--reverse", "--format=%H", &thread_grep, &kind_grep]).ok()?;
    let first = commits.lines().next()?.trim().to_string();
    base_in_commit(&root, &first, &relative)
}

fn base_in_commit(root: &Path, commit: &str, relative: &str) -> Option<BaseText> {
    let object = format!("{commit}:{relative}");
    let existed = git(root).args(["cat-file", "-e", &object]).output().ok()?.status.success();
    if !existed {
        return Some(BaseText { text: String::new(), existed: false });
    }
    let output = git(root).args(["show", &object]).output().ok()?;
    Some(BaseText { text: String::from_utf8_lossy(&output.stdout).into_owned(), existed: true })
}

/// Files the thread's turns really changed (from its "after" checkpoints), absolute. None without them.
pub fn files_changed_by_thread(project: &Path, thread_id: &str) -> Option<Vec<PathBuf>> {
    let root = repo_root(project)?;
    let thread_grep = format!("--grep=^{THREAD_TRAILER}: {thread_id}$");
    let kind_grep = format!("--grep=^{KIND_TRAILER}: after$");
    let names = run(&root, &["log", "--all-match", "--name-only", "--format=", &thread_grep, &kind_grep]).ok()?;
    let mut files: Vec<PathBuf> = names.lines().map(str::trim).filter(|name| !name.is_empty()).map(|name| root.join(name)).collect();
    files.sort();
    files.dedup();
    (!files.is_empty()).then_some(files)
}

/// True when the file differs from what the server had at its last checkpoint (or never had one).
pub fn differs_from_server_baseline(local: &Path) -> Option<bool> {
    let current = std::fs::read(local).ok()?;
    match server_baseline(local) {
        Some(baseline) => Some(baseline != current),
        None => repo_root(local).map(|_| true),
    }
}

/// Before a worker turn in `cwd`: one commit of everything as it stands. Silent when off or no repo.
pub fn before_turn(cwd: &str, thread_title: &str, thread_id: &str) {
    checkpoint_turn(cwd, CheckpointKind::Before, thread_title, thread_id);
}

pub fn after_turn(cwd: &str, thread_title: &str, thread_id: &str) {
    checkpoint_turn(cwd, CheckpointKind::After, thread_title, thread_id);
}

fn checkpoint_turn(cwd: &str, kind: CheckpointKind, thread_title: &str, thread_id: &str) {
    if !is_on(cwd) {
        return;
    }
    let Some(root) = repo_root(Path::new(cwd)) else { return };
    let summary: String = thread_title.chars().take(72).collect();
    let _ = commit_all(&root, kind, &summary, Some(thread_id));
}

/// After a pull or a verified upload: these files now match the server. Silent when off or no repo.
pub fn record_server_copies(connection_root: &str, files: &[PathBuf], what: &str) {
    if files.is_empty() || !is_on(connection_root) {
        return;
    }
    let Some(root) = repo_root(Path::new(connection_root)) else { return };
    let _ = commit_server_files(&root, files, what);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_repo(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-checkpoints-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        run(&folder, &["init", "-q"]).unwrap();
        folder
    }

    #[test]
    fn server_baseline_is_the_last_server_commit() {
        let root = scratch_repo("baseline");
        let page = root.join("page.php");
        std::fs::write(&page, "server v1").unwrap();
        commit_server_files(&root, std::slice::from_ref(&page), "pulled page.php").unwrap();
        std::fs::write(&page, "edited by a worker").unwrap();
        assert!(commit_all(&root, CheckpointKind::After, "fix page", Some("t1")).unwrap());
        assert_eq!(server_baseline(&page).unwrap(), b"server v1");
        assert_eq!(differs_from_server_baseline(&page), Some(true));
        std::fs::write(&page, "server v1").unwrap();
        assert_eq!(differs_from_server_baseline(&page), Some(false));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn text_before_thread_is_its_first_before_checkpoint() {
        let root = scratch_repo("thread");
        let page = root.join("page.php");
        std::fs::write(&page, "original").unwrap();
        commit_all(&root, CheckpointKind::Before, "fix", Some("t7")).unwrap();
        std::fs::write(&page, "first edit").unwrap();
        commit_all(&root, CheckpointKind::After, "fix", Some("t7")).unwrap();
        commit_all(&root, CheckpointKind::Before, "fix", Some("t7")).unwrap();
        std::fs::write(root.join("new.php"), "created").unwrap();
        assert_eq!(text_before_thread(&page, "t7").as_deref(), Some("original"));
        assert_eq!(text_before_thread(&root.join("new.php"), "t7").as_deref(), Some(""));
        assert_eq!(text_before_thread(&page, "other"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn text_before_last_turn_skips_the_empty_before_checkpoint() {
        let root = scratch_repo("last-turn");
        let page = root.join("page.php");
        std::fs::write(&page, "original").unwrap();
        commit_all(&root, CheckpointKind::Before, "fix", Some("t8")).unwrap();
        std::fs::write(&page, "first edit").unwrap();
        commit_all(&root, CheckpointKind::After, "fix", Some("t8")).unwrap();
        // The second turn's "before" has nothing new to commit, so none exists.
        commit_all(&root, CheckpointKind::Before, "fix", Some("t8")).unwrap();
        std::fs::write(&page, "second edit").unwrap();
        commit_all(&root, CheckpointKind::After, "fix", Some("t8")).unwrap();
        assert_eq!(base_before_last_turn(&page, "t8").map(|base| base.text).as_deref(), Some("first edit"));
        std::fs::write(&page, "edit during a third turn").unwrap();
        commit_all(&root, CheckpointKind::Before, "fix", Some("t8")).unwrap();
        assert_eq!(base_before_last_turn(&page, "t8").map(|base| base.text).as_deref(), Some("edit during a third turn"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn base_tells_a_new_file_from_an_empty_existing_one() {
        let root = scratch_repo("existed");
        let empty = root.join("empty.txt");
        std::fs::write(&empty, "").unwrap();
        std::fs::write(root.join("other.txt"), "x").unwrap();
        commit_all(&root, CheckpointKind::Before, "fix", Some("t9")).unwrap();
        std::fs::write(&empty, "filled").unwrap();
        std::fs::write(root.join("new.txt"), "created").unwrap();
        assert_eq!(base_before_thread(&empty, "t9"), Some(BaseText { text: String::new(), existed: true }));
        assert_eq!(base_before_thread(&root.join("new.txt"), "t9"), Some(BaseText { text: String::new(), existed: false }));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn upload_of_already_committed_bytes_still_sets_the_baseline() {
        let root = scratch_repo("upload");
        let page = root.join("page.php");
        std::fs::write(&page, "server v1").unwrap();
        commit_server_files(&root, std::slice::from_ref(&page), "pulled").unwrap();
        std::fs::write(&page, "worker edit").unwrap();
        commit_all(&root, CheckpointKind::After, "edit", Some("t1")).unwrap();
        assert_eq!(differs_from_server_baseline(&page), Some(true));
        std::fs::write(root.join("staged.txt"), "mine").unwrap();
        run(&root, &["add", "staged.txt"]).unwrap();
        commit_server_files(&root, std::slice::from_ref(&page), "uploaded").unwrap();
        assert_eq!(differs_from_server_baseline(&page), Some(false));
        assert!(run(&root, &["diff", "--cached", "--name-only"]).unwrap().contains("staged.txt"), "your staged work stays staged");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_to_commit_is_not_an_error() {
        let root = scratch_repo("empty");
        std::fs::write(root.join("a.txt"), "a").unwrap();
        assert!(commit_all(&root, CheckpointKind::Before, "start", None).unwrap());
        assert!(!commit_all(&root, CheckpointKind::After, "no change", None).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn messages_carry_kind_and_thread() {
        let text = message(CheckpointKind::After, "fix header", Some("t9"));
        assert!(text.contains("Mirai-Kind: after") && text.contains("Mirai-Thread: t9"));
    }
}
