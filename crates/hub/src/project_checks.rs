//! Checks after a turn: run the project's check commands on the files the turn changed; when one fails,
//! send the trimmed output back to the same thread, up to a round limit. A failure that gets fixed becomes a
//! project lesson. Commands run on this computer in the project folder only (never on a server).

use agent::thread::{ChatItem, Thread};
use office::checks::{CHECK_TIMEOUT, CheckOutcome};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::{Hub, HubMessage};

/// Output of one failed check sent back to the agent, in tokens.
const FAILURE_OUTPUT_TOKENS: usize = 600;
const SUMMARY_FILES: usize = 4;

/// What a thread had touched when a turn began, to find what that turn changed.
#[derive(Default, Clone)]
pub(crate) struct TurnSnapshot {
    touched: BTreeSet<String>,
    counts: HashMap<String, (usize, usize)>,
}

impl TurnSnapshot {
    pub(crate) fn of(thread: &Thread) -> TurnSnapshot {
        TurnSnapshot {
            touched: thread.files_touched.clone(),
            counts: thread.changes.iter().map(|change| (change.path.clone(), (change.added, change.removed))).collect(),
        }
    }
}

#[derive(Default)]
pub(crate) struct CheckState {
    fix_rounds_sent: u32,
    running: bool,
    /// The next submit is the follow-up this module sent, not a message from you.
    sending_fix: bool,
    snapshot: Option<TurnSnapshot>,
    last_failure: Option<String>,
    last_turn: Option<LastTurn>,
    /// Missing tools already mentioned in this thread's Checks line.
    skipped_told: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NextStep {
    AllPassed,
    SendFix,
    GiveUp,
}

pub(crate) fn next_step(any_failed: bool, fix_rounds_sent: u32, max_rounds: u32) -> NextStep {
    match (any_failed, fix_rounds_sent < max_rounds) {
        (false, _) => NextStep::AllPassed,
        (true, true) => NextStep::SendFix,
        (true, false) => NextStep::GiveUp,
    }
}

/// Files this turn changed: touched for the first time, or with different line counts than at the start.
pub(crate) fn files_changed_in_turn(before: Option<&TurnSnapshot>, touched: &BTreeSet<String>, changes: &[agent::changes::FileChange]) -> Vec<String> {
    let empty = TurnSnapshot::default();
    let before = before.unwrap_or(&empty);
    let mut files: BTreeSet<String> = touched.difference(&before.touched).cloned().collect();
    for change in changes {
        if before.counts.get(&change.path) != Some(&(change.added, change.removed)) {
            files.insert(change.path.clone());
        }
    }
    files.into_iter().collect()
}

/// `path` relative to `root` with forward slashes; None when it is outside the project.
pub(crate) fn relative_to(root: &str, path: &str) -> Option<String> {
    let slashed = |text: &str| text.replace('\\', "/");
    let (root, path) = (slashed(root), slashed(path));
    let prefix = format!("{}/", root.trim_end_matches('/'));
    let starts_inside = path.len() > prefix.len() && path.is_char_boundary(prefix.len()) && path[..prefix.len()].eq_ignore_ascii_case(&prefix);
    starts_inside.then(|| path[prefix.len()..].to_string())
}

/// The first line that names the problem, else the first line.
pub(crate) fn first_problem_line(output: &str) -> String {
    let lines = || output.lines().map(str::trim).filter(|line| !line.is_empty());
    let problem = lines().find(|line| {
        let lower = line.to_lowercase();
        ["error", "fail", "panic", "exception", "warning"].iter().any(|word| lower.contains(word))
    });
    let line = problem.or_else(|| lines().next()).unwrap_or_default();
    context::lessons::one_line(line)
}

/// One output cut to a budget; a cut output ends with the `full_output` hint and the full text is kept.
fn trimmed_with_full_copy(check_name: &str, output: &str) -> String {
    let mut store = context::saved_outputs::saved_outputs();
    let shortened = if agent::context_prefs::shorten_output_enabled() {
        context::saved_outputs::shorten_and_save(check_name, output, Some(1), &mut store)
    } else {
        None
    };
    context::saved_outputs::trim_and_save(shortened.as_deref().unwrap_or(output), FAILURE_OUTPUT_TOKENS, &mut store)
}

pub(crate) fn follow_up_message(failures: &[&CheckOutcome]) -> String {
    let blocks: Vec<String> = failures.iter().map(|failure| format!("{}:\n{}", failure.name, trimmed_with_full_copy(&failure.name, &failure.output))).collect();
    format!("Checks failed after your change:\n\n{}\n\nFix these, then stop.", blocks.join("\n\n"))
}

fn still_failing_text(failures: &[&CheckOutcome], rounds: u32) -> String {
    let blocks: Vec<String> = failures.iter().map(|failure| format!("{}:\n{}", failure.name, trimmed_with_full_copy(&failure.name, &failure.output))).collect();
    format!("Checks still failing after {rounds} fix rounds:\n\n{}", blocks.join("\n\n"))
}

fn failure_summary(failures: &[&CheckOutcome]) -> String {
    let parts: Vec<String> = failures.iter().map(|failure| format!("{} failed: {}", failure.name, first_problem_line(&failure.output))).collect();
    parts.join("; ")
}

/// One changed file with the lines the turn added and removed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileStat {
    name: String,
    added: usize,
    removed: usize,
}

impl FileStat {
    fn label(&self) -> String {
        if self.added == 0 && self.removed == 0 { self.name.clone() } else { format!("{} +{} -{}", self.name, self.added, self.removed) }
    }
}

/// What the last checked turn changed: the starting counts, the changed files and the project folder.
#[derive(Clone)]
pub(crate) struct LastTurn {
    before: TurnSnapshot,
    changed: Vec<String>,
    root: String,
}

/// Lines added and removed per changed file, from the thread's diffs minus what was already there at the turn's start.
pub(crate) fn diff_stats(last: &LastTurn, changes: &[agent::changes::FileChange]) -> Vec<FileStat> {
    last.changed
        .iter()
        .filter_map(|path| {
            let name = relative_to(&last.root, path)?;
            let (added, removed) = changes.iter().find(|change| change.path == *path).map_or((0, 0), |change| (change.added, change.removed));
            let (before_added, before_removed) = last.before.counts.get(path).copied().unwrap_or((0, 0));
            Some(FileStat { name, added: added.saturating_sub(before_added), removed: removed.saturating_sub(before_removed) })
        })
        .collect()
}

fn files_summary(stats: &[FileStat]) -> String {
    let shown: Vec<String> = stats.iter().take(SUMMARY_FILES).map(FileStat::label).collect();
    let more = stats.len().saturating_sub(SUMMARY_FILES);
    match (shown.is_empty(), more) {
        (true, _) => "no file recorded".to_string(),
        (false, 0) => shown.join(", "),
        (false, more) => format!("{} and {more} more", shown.join(", ")),
    }
}

pub(crate) fn lesson_text(failure: &str, fixed_files: &[FileStat], confirmed: bool) -> String {
    let ending = if confirmed { "fixed by editing" } else { "last edited (a passing check was not seen)" };
    format!("{failure}; {ending} {}", files_summary(fixed_files))
}

impl Hub {
    pub(crate) fn start_project_check_run(&mut self, project: &str) -> bool {
        if !self.problems.start_run(project) { return false; }
        let saved = office::connection::link_for_project(project).map(|link| link.checks).unwrap_or_default();
        let checks = office::checks::effective_checks(&saved);
        let files = project_files(Path::new(project));
        let selected: Vec<_> = checks.iter().filter(|check| check.enabled && !check.command.trim().is_empty()).filter_map(|check| {
            let matched = match &check.on {
                office::checks::CheckTrigger::Always => Vec::new(),
                office::checks::CheckTrigger::OnChanged { glob } => files.iter().filter(|file| office::checks::matches_glob(glob, file)).cloned().collect(),
            };
            (matches!(check.on, office::checks::CheckTrigger::Always) || !matched.is_empty()).then(|| office::checks::SelectedCheck { check: check.clone(), files: matched })
        }).collect();
        let root = PathBuf::from(project);
        let messages = self.messages.clone();
        let project_name = project.to_string();
        tokio::task::spawn_blocking(move || {
            let outcomes = selected.into_iter().map(|check| {
                let outcome = office::checks::run_check(&check, &root, CHECK_TIMEOUT);
                (check, outcome)
            }).collect();
            let _ = messages.send(HubMessage::ProjectRunDone { project: project_name, outcomes });
        });
        true
    }

    pub(crate) fn on_project_run_done(&mut self, project: &str, outcomes: Vec<(office::checks::SelectedCheck, CheckOutcome)>) {
        for (selected, outcome) in outcomes {
            let rows = office::check_problems::parse_check_output(&selected.check.name, &selected.check.command, &outcome.output, Path::new(project));
            self.problems.replace_check(project, &selected.check.name, None, rows);
        }
        self.problems.finish_run(project);
    }

    pub fn project_problems(&self, project: &str) -> (Vec<office::check_problems::ProjectProblem>, bool) {
        (self.problems.rows(project), self.problems.is_running(project))
    }

    /// The project folder lessons are kept under: the saved project holding `cwd`, else `cwd` itself.
    pub fn lessons_root(&self, cwd: &str) -> String {
        let known = agent::projects::known_projects(&self.projects, &self.local_project_settings());
        agent::projects::project_of(cwd, &known).map(|(folder, _)| folder).unwrap_or_else(|| cwd.to_string())
    }

    /// "Project lessons:" block for a thread's first message; marks the lessons as used.
    pub(crate) fn lessons_block_for(&self, cwd: &str) -> String {
        if !agent::context_prefs::project_lessons_enabled() {
            return String::new();
        }
        let root = PathBuf::from(self.lessons_root(cwd));
        let picked = context::lessons::pick_within_budget(&context::lessons::load(&root), context::lessons::MAX_LESSON_LINES, context::lessons::MAX_LESSON_TOKENS);
        if picked.is_empty() {
            return String::new();
        }
        let ids: Vec<String> = picked.iter().map(|lesson| lesson.id.clone()).collect();
        context::lessons::mark_used(&root, &ids);
        context::lessons::block_for(&picked)
    }

    /// Called when a turn starts. Your own message starts the fix rounds over; the follow-up from a check does not.
    pub(crate) fn begin_check_turn(&mut self, thread_index: usize) {
        let thread = &self.threads[thread_index];
        let state = self.check_states.entry(thread.id.clone()).or_default();
        if !std::mem::take(&mut state.sending_fix) {
            state.fix_rounds_sent = 0;
            state.last_failure = None;
        }
        if state.snapshot.is_none() {
            state.snapshot = Some(TurnSnapshot::of(thread));
        }
    }

    /// Runs the project's checks in the background when the turn changed files they care about.
    pub(crate) fn start_project_checks(&mut self, thread_index: usize) {
        let thread = &self.threads[thread_index];
        if thread.is_busy() || !agent::context_prefs::project_checks_enabled() {
            return;
        }
        let thread_id = thread.id.clone();
        let project_root = self.lessons_root(&thread.cwd);
        let state = self.check_states.entry(thread_id.clone()).or_default();
        if state.running {
            return;
        }
        let snapshot = state.snapshot.take();
        let link = office::connection::link_holding(&thread.cwd);
        if link.as_ref().is_some_and(|link| link.checks_off) {
            return;
        }
        let (project_root, saved_checks) = match link {
            Some(link) => (link.local_root, link.checks),
            None => (project_root, Vec::new()),
        };
        if !Path::new(&project_root).is_dir() {
            return;
        }
        let changed: Vec<String> = files_changed_in_turn(snapshot.as_ref(), &thread.files_touched, &thread.changes)
            .iter()
            .filter_map(|path| relative_to(&project_root, path))
            .collect();
        let selected = office::checks::select_checks(&office::checks::effective_checks(&saved_checks), &changed);
        if selected.is_empty() {
            return;
        }
        state.running = true;
        let changed_paths = files_changed_in_turn(snapshot.as_ref(), &thread.files_touched, &thread.changes);
        state.last_turn = Some(LastTurn { before: snapshot.unwrap_or_default(), changed: changed_paths, root: project_root.clone() });
        self.threads[thread_index].checks_pending = true;
        let root = PathBuf::from(&project_root);
        let selected_for_parse = selected.clone();
        let messages = self.messages.clone();
        tokio::task::spawn_blocking(move || {
            let outcomes: Vec<CheckOutcome> = selected.iter().map(|check| office::checks::run_check(check, &root, CHECK_TIMEOUT)).collect();
            let parsed: Vec<_> = selected_for_parse.iter().zip(&outcomes).map(|(check, outcome)| {
                let rows = office::check_problems::parse_check_output(&check.check.name, &check.check.command, &outcome.output, &root);
                (check.check.name.clone(), check.files.clone(), rows)
            }).collect();
            let _ = messages.send(HubMessage::ProjectChecksDone { thread_id, outcomes, problems: parsed });
        });
    }

    pub(crate) fn on_project_checks_done(&mut self, thread_id: &str, outcomes: Vec<CheckOutcome>) {
        let Some(thread_index) = self.thread_index_of(thread_id) else { return };
        let (skipped, outcomes): (Vec<CheckOutcome>, Vec<CheckOutcome>) = outcomes.into_iter().partition(|outcome| outcome.skipped_tool.is_some());
        let state = self.check_states.entry(thread_id.to_string()).or_default();
        state.running = false;
        let news: Vec<String> = skipped.iter().filter_map(|outcome| outcome.skipped_tool.clone()).filter(|tool| state.skipped_told.insert(tool.clone())).collect();
        self.threads[thread_index].checks_pending = false;
        if outcomes.is_empty() && news.is_empty() {
            return;
        }
        let results: Vec<(String, bool)> = outcomes.iter().map(|outcome| (outcome.name.clone(), outcome.ok)).collect();
        let skipped_notes: Vec<String> = news.iter().map(|tool| format!("{tool} not installed")).collect();
        self.threads[thread_index].items.push(ChatItem::Checks { results, skipped: skipped_notes });
        self.threads[thread_index].checks = outcomes.clone();
        let failures: Vec<&CheckOutcome> = outcomes.iter().filter(|outcome| !outcome.ok).collect();
        let state = self.check_states.entry(thread_id.to_string()).or_default();
        let max_rounds = agent::context_prefs::check_fix_rounds();
        match next_step(!failures.is_empty(), state.fix_rounds_sent, max_rounds) {
            NextStep::AllPassed => {
                let failure = state.last_failure.take();
                let last_turn = state.last_turn.clone();
                if let Some(failure) = failure {
                    let stats = self.fix_stats(thread_index, last_turn.as_ref());
                    self.record_lesson(thread_index, &lesson_text(&failure, &stats, true));
                }
            }
            NextStep::SendFix => {
                state.last_failure = Some(failure_summary(&failures));
                if self.threads[thread_index].is_busy() {
                    let note = "checks failed, but the thread was busy: the fix request was not sent";
                    self.threads[thread_index].items.push(ChatItem::Note(note.into()));
                } else {
                    let state = self.check_states.entry(thread_id.to_string()).or_default();
                    state.fix_rounds_sent += 1;
                    state.sending_fix = true;
                    let message = follow_up_message(&failures);
                    self.submit(thread_index, message);
                }
            }
            NextStep::GiveUp => {
                state.last_failure = Some(failure_summary(&failures));
                let text = still_failing_text(&failures, state.fix_rounds_sent);
                self.threads[thread_index].items.push(ChatItem::Error(text));
            }
        }
        self.save();
    }

    fn record_lesson(&mut self, thread_index: usize, text: &str) {
        let thread = &self.threads[thread_index];
        let root = PathBuf::from(self.lessons_root(&thread.cwd));
        context::lessons::add(&root, text, &thread.id);
    }

    /// You marked the thread done: a check failure that never got a passing run is kept as a lesson candidate.
    pub(crate) fn lesson_from_finished_thread(&mut self, thread_index: usize) {
        let thread_id = self.threads[thread_index].id.clone();
        let Some(state) = self.check_states.get_mut(&thread_id) else { return };
        let Some(failure) = state.last_failure.take() else { return };
        let last_turn = state.last_turn.clone();
        let stats = self.fix_stats(thread_index, last_turn.as_ref());
        self.record_lesson(thread_index, &lesson_text(&failure, &stats, false));
    }

    fn fix_stats(&self, thread_index: usize, last_turn: Option<&LastTurn>) -> Vec<FileStat> {
        last_turn.map(|last| diff_stats(last, &self.threads[thread_index].changes)).unwrap_or_default()
    }
}

fn project_files(root: &Path) -> Vec<String> {
    fn visit(root: &Path, folder: &Path, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if entry.file_name().to_str().is_some_and(|name| [".git", "node_modules", "target", "vendor"].contains(&name)) { continue; }
                visit(root, &path, files);
            } else if path.is_file() {
                if let Ok(relative) = path.strip_prefix(root) { files.push(relative.to_string_lossy().replace('\\', "/")); }
            }
        }
    }
    let mut files = Vec::new();
    visit(root, root, &mut files);
    files
}

/// The project's checks as JSON, for the project list and the `project_check_command` tool.
pub fn checks_json(folder: &str) -> serde_json::Value {
    let saved = office::connection::link_for_project(folder).map(|link| link.checks).unwrap_or_default();
    let list: Vec<serde_json::Value> = office::checks::effective_checks(&saved)
        .iter()
        .map(|check| serde_json::json!({ "name": check.name, "command": check.command, "on": check.on, "enabled": check.enabled }))
        .collect();
    serde_json::Value::Array(list)
}

/// Sets the one catch-all check ("project check") of a project; an empty command removes it.
pub fn set_single_check(folder: &str, command: &str) -> Result<(), String> {
    let mut link = office::connection::link_for_project(folder).unwrap_or_else(|| office::ProjectLink {
        local_root: folder.to_string(),
        name: agent::projects::short_folder_name(folder),
        auto_backup: true,
        ..Default::default()
    });
    link.checks = office::checks::effective_checks(&link.checks);
    link.checks.retain(|check| check.name != office::checks::OLD_COMMAND_CHECK_NAME);
    office::checks::add_single_command(&mut link.checks, command);
    office::connection::save_link(&link).map_err(|error| format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent::changes::FileChange;

    #[test]
    fn diff_stat_counts_only_the_lines_this_turn_added() {
        let path = "C:\\p\\a.php".to_string();
        let before = TurnSnapshot { touched: BTreeSet::new(), counts: [(path.clone(), (10, 2))].into_iter().collect() };
        let last = LastTurn { before, changed: vec![path.clone(), "C:\\p\\new.txt".into(), "D:\\other\\x.php".into()], root: "C:\\p".into() };
        let changes = vec![FileChange { path, added: 13, removed: 3, ..Default::default() }];
        let stats = diff_stats(&last, &changes);
        assert_eq!(stats, vec![FileStat { name: "a.php".into(), added: 3, removed: 1 }, FileStat { name: "new.txt".into(), added: 0, removed: 0 }]);
        assert_eq!(files_summary(&stats), "a.php +3 -1, new.txt");
    }

    fn outcome(name: &str, ok: bool, output: &str) -> CheckOutcome {
        CheckOutcome { name: name.into(), ok, output: output.into(), skipped_tool: None }
    }

    #[test]
    fn rounds_stop_at_the_limit() {
        assert_eq!(next_step(false, 0, 2), NextStep::AllPassed);
        assert_eq!(next_step(false, 5, 2), NextStep::AllPassed);
        assert_eq!(next_step(true, 0, 2), NextStep::SendFix);
        assert_eq!(next_step(true, 1, 2), NextStep::SendFix);
        assert_eq!(next_step(true, 2, 2), NextStep::GiveUp);
    }

    #[test]
    fn follow_up_names_each_failed_check_and_asks_for_one_fix() {
        let php = outcome("php lint", false, "Parse error: syntax error in a.php on line 3");
        let cargo = outcome("cargo check", false, "error[E0425]: cannot find value `x`");
        let message = follow_up_message(&[&php, &cargo]);
        assert!(message.starts_with("Checks failed after your change:"));
        assert!(message.contains("php lint:\nParse error") && message.contains("cargo check:\nerror[E0425]"));
        assert!(message.ends_with("Fix these, then stop."));
    }

    #[test]
    fn long_output_is_trimmed_and_the_full_text_stays_available() {
        let long: String = (0..4000).map(|number| format!("error line {number} with some more text\n")).collect();
        let failing = outcome("npm build", false, &long);
        let message = follow_up_message(&[&failing]);
        assert!(message.contains("call full_output with id out"));
        assert!(message.len() < long.len() / 4);
    }

    #[test]
    fn only_files_this_turn_changed_count() {
        let before = TurnSnapshot {
            touched: ["C:\\p\\old.php".to_string(), "C:\\p\\same.php".to_string()].into_iter().collect(),
            counts: [("C:\\p\\old.php".to_string(), (1, 0)), ("C:\\p\\same.php".to_string(), (2, 2))].into_iter().collect(),
        };
        let touched: BTreeSet<String> = ["C:\\p\\old.php", "C:\\p\\new.php", "C:\\p\\same.php"].iter().map(|path| path.to_string()).collect();
        let change = |path: &str, added: usize, removed: usize| FileChange { path: path.into(), added, removed, ..Default::default() };
        let changes = vec![change("C:\\p\\old.php", 1, 0), change("C:\\p\\same.php", 2, 2), change("C:\\p\\edited.php", 5, 1)];
        assert_eq!(files_changed_in_turn(Some(&before), &touched, &changes), ["C:\\p\\edited.php", "C:\\p\\new.php"]);
        assert_eq!(files_changed_in_turn(None, &BTreeSet::new(), &[]).len(), 0);
    }

    #[test]
    fn paths_become_project_relative_or_none() {
        assert_eq!(relative_to("F:\\Apache\\site", "f:\\apache\\site\\app\\a.php").as_deref(), Some("app/a.php"));
        assert_eq!(relative_to("F:/Apache/site/", "F:\\Apache\\site\\b.php").as_deref(), Some("b.php"));
        assert_eq!(relative_to("F:\\Apache\\site", "F:\\Apache\\other\\a.php"), None);
        assert_eq!(relative_to("F:\\Apache\\site", "F:\\Apache\\site"), None);
    }

    #[test]
    fn lesson_text_names_the_failure_and_the_fixed_files() {
        let failure = failure_summary(&[&outcome("php lint", false, "\nPHP Parse error: unexpected '}' in a.php on line 9\nErrors parsing a.php")]);
        assert_eq!(failure, "php lint failed: PHP Parse error: unexpected '}' in a.php on line 9");
        let files: Vec<FileStat> = ["a.php", "b.php", "c.php", "d.php", "e.php"].iter().map(|name| FileStat { name: name.to_string(), added: 0, removed: 0 }).collect();
        assert_eq!(lesson_text(&failure, &files, true), "php lint failed: PHP Parse error: unexpected '}' in a.php on line 9; fixed by editing a.php, b.php, c.php, d.php and 1 more");
        assert!(lesson_text("x failed: y", &[], false).contains("a passing check was not seen"));
    }
}
