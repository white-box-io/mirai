//! Git change marks in the gutter (added, modified, deleted lines against HEAD) and the inline blame text
//! for the cursor line. Git runs off the UI thread; the marks follow edits and refresh 1 s after typing stops.
//! The hunks and the HEAD text are kept per file, so `quick_diff` can show and revert one change.

use std::collections::HashMap;
use std::io::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_component::input::{GutterDecoration, GutterDecorationCollection, RopeExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;

const MARKS_DEBOUNCE: Duration = Duration::from_millis(1000);
const BLAME_DEBOUNCE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Added,
    Modified,
    Deleted,
}

/// A changed block of the current text: `first_line` is 0-based; a deletion has `line_count == 0` and sits
/// between line `first_line - 1` and `first_line`. `old_start` (0-based) and `old_count` are the HEAD lines
/// it replaced; an addition has `old_count == 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub kind: MarkKind,
    pub first_line: usize,
    pub line_count: usize,
    pub old_start: usize,
    pub old_count: usize,
}

/// Per open file: the gutter marks and the blame text per cursor line.
#[derive(Default)]
pub struct GitState {
    marks: Option<GutterDecorationCollection>,
    /// The changes the marks show, for the text at `hunks_revision`.
    pub(crate) hunks: Vec<Hunk>,
    /// The file at HEAD; None when the file is not committed yet (no revert then).
    pub(crate) head: Option<std::sync::Arc<str>>,
    /// `OpenFile::revision` when the hunks were worked out; another revision means they are stale.
    pub(crate) hunks_revision: u64,
    marks_task: Option<Task<()>>,
    blame: HashMap<u32, String>,
    blame_requested: Option<u32>,
    blame_task: Option<Task<()>>,
}

impl GitState {
    pub fn forget_blame(&mut self) {
        self.blame.clear();
        self.blame_requested = None;
        self.blame_task = None;
    }
}

fn parse_range(part: &str) -> Option<(usize, usize)> {
    let digits = part.trim_start_matches(['-', '+']);
    match digits.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((digits.parse().ok()?, 1)),
    }
}

/// Hunks from `git diff -U0` output (old side = HEAD, new side = the buffer).
pub fn parse_hunks(diff: &str) -> Vec<Hunk> {
    diff.lines()
        .filter(|line| line.starts_with("@@ "))
        .filter_map(|line| {
            let mut parts = line.split_whitespace().skip(1);
            let (old_line, old_count) = parse_range(parts.next()?)?;
            let (new_start, new_count) = parse_range(parts.next()?)?;
            let old_start = if old_count == 0 { old_line } else { old_line.saturating_sub(1) };
            let (kind, first_line) = match (old_count, new_count) {
                (0, _) => (MarkKind::Added, new_start.saturating_sub(1)),
                (_, 0) => (MarkKind::Deleted, new_start),
                _ => (MarkKind::Modified, new_start.saturating_sub(1)),
            };
            Some(Hunk { kind, first_line, line_count: new_count, old_start, old_count })
        })
        .collect()
}

/// Byte offset where each line of `text` starts, plus the text length at the end.
fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
    starts
}

/// Byte ranges for the gutter: whole lines for added and modified, an empty range for a deletion.
pub fn mark_ranges(text: &str, hunks: &[Hunk]) -> Vec<(Range<usize>, MarkKind)> {
    let starts = line_starts(text);
    let offset_of = |line: usize| starts.get(line).copied().unwrap_or(text.len());
    hunks
        .iter()
        .map(|hunk| {
            let start = offset_of(hunk.first_line);
            let end = if hunk.kind == MarkKind::Deleted { start } else { offset_of(hunk.first_line + hunk.line_count) };
            (start..end, hunk.kind)
        })
        .collect()
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_window(_command: &mut Command) {}

fn git_in(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).stderr(Stdio::null());
    hide_window(&mut command);
    command
}

fn git_output(folder: &Path, args: &[&str]) -> Option<String> {
    let output = git_in(folder).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `HEAD:./name` for `git show`. None for names git would read as something else (a `:` starts a stream or stage).
fn head_object_spec(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    let unsafe_name = name.is_empty() || name.contains([':', '\0', '\n']);
    (!unsafe_name).then(|| format!("HEAD:./{name}"))
}

const HEAD_CACHE_MAX_FILES: usize = 64;
const HEAD_CACHE_MAX_BYTES: usize = 1024 * 1024;

/// HEAD text per file, valid while the HEAD commit id stays the same.
#[derive(Default)]
struct HeadCache {
    files: HashMap<PathBuf, (String, String)>,
}

impl HeadCache {
    fn get(&self, path: &Path, commit: &str) -> Option<String> {
        self.files.get(path).filter(|(cached_commit, _)| cached_commit == commit).map(|(_, text)| text.clone())
    }

    fn insert(&mut self, path: &Path, commit: &str, text: &str) {
        if text.len() > HEAD_CACHE_MAX_BYTES {
            return;
        }
        if self.files.len() >= HEAD_CACHE_MAX_FILES && !self.files.contains_key(path) {
            self.files.clear();
        }
        self.files.insert(path.to_path_buf(), (commit.to_string(), text.to_string()));
    }
}

static HEAD_CACHE: Mutex<Option<HeadCache>> = Mutex::new(None);

fn with_head_cache<T>(work: impl FnOnce(&mut HeadCache) -> T) -> T {
    let mut guard = HEAD_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    work(guard.get_or_insert_with(HeadCache::default))
}

fn head_commit_id(folder: &Path) -> Option<String> {
    git_output(folder, &["rev-parse", "--verify", "-q", "HEAD"]).map(|id| id.trim().to_string()).filter(|id| !id.is_empty())
}

/// The file's text in the HEAD commit; a repeat for the same HEAD comes from the cache.
fn committed_text(folder: &Path, path: &Path, name: &str) -> Option<String> {
    let spec = head_object_spec(name)?;
    let commit = head_commit_id(folder)?;
    if let Some(cached) = with_head_cache(|cache| cache.get(path, &commit)) {
        return Some(cached);
    }
    let text = git_output(folder, &["show", &spec])?;
    with_head_cache(|cache| cache.insert(path, &commit, &text));
    Some(text)
}

/// The file's text at HEAD, and whether it is committed. An untracked file in a repository counts as
/// empty (every line is new). `None` = not in a repository, or ignored by git.
fn head_text(path: &Path) -> Option<(String, bool)> {
    let folder = path.parent()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    if let Some(text) = committed_text(folder, path, &name) {
        return Some((text, true));
    }
    git_output(folder, &["rev-parse", "--is-inside-work-tree"])?;
    let ignored = git_in(folder).args(["check-ignore", "-q", "--", &name]).status().is_ok_and(|status| status.success());
    (!ignored).then(|| (String::new(), false))
}

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_file_path(label: &str) -> PathBuf {
    let number = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("mirai-gitmarks-{}-{number}-{label}.txt", std::process::id()))
}

/// Changed blocks of `text` against HEAD, with the HEAD text when the file is committed.
/// No hunks when the file is not tracked by a repository.
pub fn diff_against_head(path: &Path, text: &str) -> (Vec<Hunk>, Option<String>) {
    let Some((head, committed)) = head_text(path) else { return (Vec::new(), None) };
    let (old_path, new_path) = (temp_file_path("head"), temp_file_path("buffer"));
    let written = std::fs::write(&old_path, &head).is_ok() && std::fs::write(&new_path, text).is_ok();
    let diff = if written { run_no_index_diff(&old_path, &new_path) } else { None };
    let _ = std::fs::remove_file(&old_path);
    let _ = std::fs::remove_file(&new_path);
    let hunks = diff.map(|output| parse_hunks(&output)).unwrap_or_default();
    (hunks, committed.then_some(head))
}

/// Exit code 1 only means "files differ", so the status is not checked.
fn run_no_index_diff(old_path: &Path, new_path: &Path) -> Option<String> {
    let folder = old_path.parent()?;
    let output = git_in(folder).args(["diff", "--no-index", "-U0", "--no-color", "--ignore-cr-at-eol", "--"]).arg(old_path).arg(new_path).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// "Author, 3 days ago · summary" for one line of the buffer, from `git blame --porcelain`.
pub fn blame_line(path: &Path, text: &str, line: u32) -> Option<String> {
    let folder = path.parent()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let range = format!("{0},{0}", line + 1);
    let mut command = git_in(folder);
    command.args(["blame", "--porcelain", "--contents", "-", "-L", &range, "--", &name]).stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn().ok()?;
    child.stdin.take()?.write_all(text.as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64);
    describe_blame(&String::from_utf8_lossy(&output.stdout), now)
}

pub fn describe_blame(porcelain: &str, now_seconds: i64) -> Option<String> {
    let first = porcelain.lines().next()?;
    if first.starts_with("0000000000000000000000000000000000000000") {
        return Some("You, not committed yet".to_string());
    }
    let field = |key: &str| porcelain.lines().find_map(|line| line.strip_prefix(key)).map(str::trim);
    let author = field("author ")?;
    let summary = field("summary ").unwrap_or_default();
    let age = field("author-time ").and_then(|seconds| seconds.parse::<i64>().ok()).map(|time| relative_age(now_seconds - time));
    let mut text = author.to_string();
    if let Some(age) = age {
        text = format!("{text}, {age}");
    }
    if !summary.is_empty() {
        text = format!("{text} \u{b7} {summary}");
    }
    Some(text)
}

pub fn relative_age(seconds: i64) -> String {
    let plural = |count: i64, unit: &str| format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" });
    match seconds {
        seconds if seconds < 60 => "just now".to_string(),
        seconds if seconds < 3600 => plural(seconds / 60, "minute"),
        seconds if seconds < 86_400 => plural(seconds / 3600, "hour"),
        seconds if seconds < 86_400 * 30 => plural(seconds / 86_400, "day"),
        seconds if seconds < 86_400 * 365 => plural(seconds / (86_400 * 30), "month"),
        seconds => plural(seconds / (86_400 * 365), "year"),
    }
}

impl EditorPane {
    pub fn set_git_options_initial(&mut self, inline_blame: bool, sticky_scroll: bool) {
        self.inline_blame = inline_blame;
        self.sticky_scroll = sticky_scroll;
    }

    pub fn set_git_options(&mut self, inline_blame: bool, sticky_scroll: bool, cx: &mut Context<Self>) {
        self.inline_blame = inline_blame;
        self.sticky_scroll = sticky_scroll;
        for file in &mut self.files {
            file.git.forget_blame();
        }
        cx.notify();
    }

    /// An edit: marks refresh after a pause, blame and sticky lines are recomputed on demand.
    pub(crate) fn on_text_changed(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        if let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) {
            file.git.forget_blame();
        }
        self.refresh_git_marks(editor_id, MARKS_DEBOUNCE, cx);
    }

    /// Recomputes the gutter marks for the file after `delay`; a newer call replaces a waiting one.
    pub(crate) fn refresh_git_marks(&mut self, editor_id: EntityId, delay: Duration, cx: &mut Context<Self>) {
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        if file.read_only {
            return;
        }
        let (path, editor) = (file.path.clone(), file.editor.clone());
        file.git.marks_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let text = cx.update(|cx| editor.read(cx).value().to_string());
            let (diff_path, diff_text) = (path.clone(), text.clone());
            let (hunks, head) = cx.background_executor().spawn(async move { diff_against_head(&diff_path, &diff_text) }).await;
            let _ = this.update(cx, |pane, cx| pane.apply_git_marks(editor_id, &text, hunks, head, cx));
        }));
    }

    /// Makes the empty git mark strip at once, so the code does not shift right when git answers.
    pub(crate) fn reserve_git_mark_strip(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(file) = self.files.get_mut(index) else { return };
        if file.git.marks.is_none() {
            let collection = file.editor.update(cx, |state, cx| state.create_gutter_decorations_collection(Vec::new(), cx));
            file.git.marks = Some(collection);
        }
    }

    fn apply_git_marks(&mut self, editor_id: EntityId, text: &str, hunks: Vec<Hunk>, head: Option<String>, cx: &mut Context<Self>) {
        let theme = cx.theme().clone();
        let color_of = |kind| match kind {
            MarkKind::Added => theme.success,
            MarkKind::Modified => theme.warning,
            MarkKind::Deleted => theme.danger,
        };
        let marks: Vec<GutterDecoration> = mark_ranges(text, &hunks).into_iter().map(|(range, kind)| GutterDecoration::new(range).with_color(color_of(kind))).collect();
        let Some(file) = self.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
        // The text moved on while git ran: the next refresh will fix the marks.
        if file.editor.read(cx).value() != text {
            return;
        }
        match &file.git.marks {
            Some(collection) => collection.set(marks, cx),
            None => {
                let collection = file.editor.update(cx, |state, cx| state.create_gutter_decorations_collection(marks, cx));
                file.git.marks = Some(collection);
            }
        }
        let hunk_count = hunks.len();
        file.git.hunks = hunks;
        file.git.head = head.map(std::sync::Arc::from);
        file.git.hunks_revision = file.revision;
        self.keep_change_peek_in_range(editor_id, hunk_count, cx);
    }

    /// Called while rendering: asks for the blame of the cursor line once it rests for 500 ms.
    pub(crate) fn request_blame(&mut self, cx: &mut Context<Self>) {
        if !self.inline_blame {
            return;
        }
        let Some(file) = self.files.get_mut(self.active) else { return };
        if file.read_only || file.is_media() || file.markdown_view {
            return;
        }
        let line = file.editor.read(cx).cursor_position().line;
        if file.git.blame.contains_key(&line) || file.git.blame_requested == Some(line) {
            return;
        }
        file.git.blame_requested = Some(line);
        let (path, editor) = (file.path.clone(), file.editor.clone());
        let editor_id = editor.entity_id();
        file.git.blame_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BLAME_DEBOUNCE).await;
            let text = cx.update(|cx| editor.read(cx).value().to_string());
            let found = cx.background_executor().spawn(async move { blame_line(&path, &text, line) }).await;
            let _ = this.update(cx, |pane, cx| {
                let Some(file) = pane.files.iter_mut().find(|file| file.editor.entity_id() == editor_id) else { return };
                file.git.blame.insert(line, found.unwrap_or_default());
                cx.notify();
            });
        }));
    }

    /// The faint blame text after the end of the cursor line.
    pub(crate) fn text_area_probe(&self) -> impl IntoElement {
        let text_area = self.text_area.clone();
        canvas(move |bounds, _, _| text_area.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
    }

    /// Clipped to the text area (the minimap sits beside it), so it never draws over the minimap.
    pub(crate) fn render_inline_blame(&self, cx: &App) -> Option<AnyElement> {
        if !self.inline_blame || self.has_diagnostic_at_cursor(cx) {
            return None;
        }
        let area = self.text_area.get();
        let file = self.files.get(self.active)?;
        let state = file.editor.read(cx);
        let line = state.cursor_position().line;
        let text = file.git.blame.get(&line).filter(|text| !text.is_empty())?;
        let line_end = state.text().line_end_offset(line as usize);
        let bounds = state.range_to_bounds(&(line_end..line_end))?;
        let label_x = f32::from(bounds.right() - area.origin.x) + BLAME_GAP;
        let top_in_area = bounds.top() >= area.top() && bounds.top() < area.bottom();
        let left_in_area = bounds.right() >= area.left();
        let max_width = blame_max_width(f32::from(area.size.width), label_x)?;
        if !top_in_area || !left_in_area {
            return None;
        }
        let theme = cx.theme();
        let label = div()
            .absolute()
            .left(px(label_x))
            .top(bounds.top() - area.origin.y)
            .w(px(max_width))
            .truncate()
            .text_size(px(12.))
            .font_family(theme.font_family.clone())
            .text_color(::theme::palette(cx).text_muted)
            .child(text.clone());
        Some(div().absolute().top_0().left_0().size_full().overflow_hidden().child(label).into_any_element())
    }
}

const BLAME_GAP: f32 = 24.;
const BLAME_MAX_WIDTH: f32 = 520.;
const BLAME_RIGHT_MARGIN: f32 = 12.;
const BLAME_MIN_WIDTH: f32 = 80.;

/// Width for the blame label that starts at `label_x` in a text area `area_width` wide.
/// None when too little room is left or the line already reaches past the area.
fn blame_max_width(area_width: f32, label_x: f32) -> Option<f32> {
    let room = area_width - BLAME_RIGHT_MARGIN - label_x;
    (room >= BLAME_MIN_WIDTH).then(|| room.min(BLAME_MAX_WIDTH))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn blame_width_fits_room_and_hides_when_tight() {
        assert_eq!(blame_max_width(1000., 100.), Some(520.));
        assert_eq!(blame_max_width(400., 100.), Some(288.));
        assert_eq!(blame_max_width(400., 300.), Some(88.));
        assert_eq!(blame_max_width(400., 320.), None);
        assert_eq!(blame_max_width(400., 500.), None);
    }

    #[::core::prelude::v1::test]
    fn hunk_headers_become_added_modified_deleted() {
        let diff = "@@ -0,0 +1,2 @@\n+a\n+b\n@@ -5 +6 @@\n-x\n+y\n@@ -9,2 +9,0 @@\n-p\n-q\n";
        let hunks = parse_hunks(diff);
        assert_eq!(hunks[0], Hunk { kind: MarkKind::Added, first_line: 0, line_count: 2, old_start: 0, old_count: 0 });
        assert_eq!(hunks[1], Hunk { kind: MarkKind::Modified, first_line: 5, line_count: 1, old_start: 4, old_count: 1 });
        assert_eq!(hunks[2], Hunk { kind: MarkKind::Deleted, first_line: 9, line_count: 0, old_start: 8, old_count: 2 });
    }

    #[::core::prelude::v1::test]
    fn ranges_cover_whole_lines_and_deletion_is_empty() {
        let text = "one\ntwo\nthree\n";
        let hunks = [Hunk { kind: MarkKind::Modified, first_line: 1, line_count: 1, old_start: 1, old_count: 1 }, Hunk { kind: MarkKind::Deleted, first_line: 3, line_count: 0, old_start: 3, old_count: 1 }];
        let ranges = mark_ranges(text, &hunks);
        assert_eq!(ranges[0].0, 4..8);
        assert_eq!(ranges[1].0, 14..14);
    }

    #[::core::prelude::v1::test]
    fn head_spec_is_a_plain_relative_path() {
        assert_eq!(head_object_spec("index.php").as_deref(), Some("HEAD:./index.php"));
        assert_eq!(head_object_spec("a b.txt").as_deref(), Some("HEAD:./a b.txt"));
        assert_eq!(head_object_spec("a:stream"), None);
        assert_eq!(head_object_spec(""), None);
    }

    #[::core::prelude::v1::test]
    fn head_cache_follows_the_commit_id() {
        let mut cache = HeadCache::default();
        let path = Path::new("a.txt");
        cache.insert(path, "abc", "text");
        assert_eq!(cache.get(path, "abc").as_deref(), Some("text"));
        assert_eq!(cache.get(path, "def"), None);
        cache.insert(path, "def", "newer");
        assert_eq!(cache.get(path, "def").as_deref(), Some("newer"));
    }

    #[::core::prelude::v1::test]
    fn head_cache_stays_small() {
        let mut cache = HeadCache::default();
        for number in 0..=HEAD_CACHE_MAX_FILES {
            cache.insert(Path::new(&format!("{number}.txt")), "abc", "x");
        }
        assert_eq!(cache.files.len(), 1);
        cache.insert(Path::new("big.txt"), "abc", &"y".repeat(HEAD_CACHE_MAX_BYTES + 1));
        assert!(cache.get(Path::new("big.txt"), "abc").is_none());
    }

    #[::core::prelude::v1::test]
    fn blame_text_has_author_age_and_summary() {
        let porcelain = "abc123 1 1 1\nauthor Ada\nauthor-time 1000\nsummary Fix cart\nfilename a.php\n\tcode\n";
        assert_eq!(describe_blame(porcelain, 1000 + 3 * 86_400).as_deref(), Some("Ada, 3 days ago \u{b7} Fix cart"));
        let uncommitted = "0000000000000000000000000000000000000000 1 1 1\nauthor Not Committed Yet\n";
        assert_eq!(describe_blame(uncommitted, 0).as_deref(), Some("You, not committed yet"));
    }
}
