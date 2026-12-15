// Mirai's own code: reading a project's tasks.json, turning a task into a command, running it and keeping the
// problems its output reports. The parsing and matching it calls are the ported modules beside it.
//! Running VS Code tasks in Mirai.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

use serde_json::{Value, json};

use crate::configuration::{Task, parse_tasks_json};
use crate::definitions::definitions;
use crate::problem_collector::{CollectorEvent, MarkerChange, Markers, ProblemCollector};
use crate::problem_matcher::{Messages, ProblemMatcher, Registry, SEVERITY_ERROR, SEVERITY_WARNING};

/// Matchers VS Code gets from extensions most people have (rust-analyzer's `$rustc`, TypeScript's `$tsc` and
/// `$tsc-watch`), so a tasks.json copied from VS Code finds them in Mirai too.
fn builtin_contributions() -> Value {
    // rust-analyzer writes `[\s->=]`, which JavaScript reads as a literal `-`; Rust's regex needs it escaped.
    json!({
        "problemPatterns": [
            { "name": "rustc", "patterns": [
                { "regexp": "^(warning|warn|error)(?:\\[(.*?)\\])?: (.*)$", "severity": 1, "code": 2, "message": 3 },
                { "regexp": "^[\\s\\->=]*(.*?):(\\d*):(\\d*)\\s*$", "file": 1, "line": 2, "column": 3 }
            ] },
            { "name": "tsc", "regexp": "^([^\\s].*)[\\(:](\\d+[,:]\\d+)(?:\\):\\s+|\\s+-\\s+)(error|warning|info)\\s+TS(\\d+)\\s*:\\s*(.*)$", "file": 1, "location": 2, "severity": 3, "code": 4, "message": 5 }
        ],
        "problemMatchers": [
            { "name": "rustc", "label": "Rust compiler problems", "owner": "rustc", "source": "rustc", "fileLocation": ["autoDetect", "${workspaceFolder}"], "pattern": "$rustc" },
            { "name": "tsc", "label": "TypeScript problems", "owner": "typescript", "source": "ts", "applyTo": "closedDocuments", "fileLocation": "relative", "pattern": "$tsc" },
            { "name": "tsc-watch", "label": "TypeScript problems (watch mode)", "owner": "typescript", "source": "ts", "applyTo": "closedDocuments", "fileLocation": "relative", "pattern": "$tsc",
              "background": { "activeOnStart": true, "beginsPattern": { "regexp": "^\\s*(?:message TS6032:|\\[?\\D*.{1,2}[:.].{1,2}[:.].{1,2}\\D*(├\\D*\\d{1,2}\\D+┤)?(?:\\]| -)) (Starting compilation in watch mode|File change detected\\. Starting incremental compilation)\\.\\.\\." }, "endsPattern": { "regexp": "^\\s*(?:message TS6042:|\\[?\\D*.{1,2}[:.].{1,2}[:.].{1,2}\\D*(├\\D*\\d{1,2}\\D+┤)?(?:\\]| -)) (?:Compilation complete\\.|Found \\d+ errors?\\.) Watching for file changes\\." } } }
        ]
    })
}

/// The built-in matchers plus Mirai's extra ones.
pub fn registry() -> Registry {
    let contributions = builtin_contributions();
    Registry::new(&[("mirai.builtin", &contributions)])
}

/// tasks.json is JSON with comments and trailing commas.
pub fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                while chars.peek().is_some_and(|next| *next != '\n') {
                    chars.next();
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = '\0';
                for next in chars.by_ref() {
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
            }
            _ => out.push(c),
        }
    }
    remove_trailing_commas(&out)
}

fn remove_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if in_string {
            out.push(c);
            if c == '\\' && index + 1 < chars.len() {
                out.push(chars[index + 1]);
                index += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == ',' {
            let next = chars[index + 1..].iter().find(|next| !next.is_whitespace());
            if !matches!(next, Some(']' | '}')) {
                out.push(c);
            }
        } else {
            out.push(c);
        }
        index += 1;
    }
    out
}

/// `<folder>/.vscode/tasks.json`.
pub fn tasks_file(folder: &Path) -> PathBuf {
    folder.join(".vscode").join("tasks.json")
}

/// The tasks of tasks.json text for `folder`, and lines about entries that could not be read.
pub fn parse_tasks(text: &str, folder: &Path) -> (Vec<Task>, Vec<String>) {
    let config: Value = match serde_json::from_str(&strip_jsonc(text)) {
        Ok(config) => config,
        Err(error) => return (Vec::new(), vec![format!("tasks.json could not be read: {error}")]),
    };
    let folder_uri = json!(folder.to_string_lossy());
    let mut uuid = |label: &str| format!("mirai-task:{label}");
    let mut config = config;
    apply_platform(&mut config);
    let (tasks, errors) = parse_tasks_json(&config, folder, &folder_uri, &definitions(&[]), &mut uuid);
    (tasks, errors)
}

/// The tasks of `<folder>/.vscode/tasks.json`; no file gives no tasks and no problems.
pub fn load_tasks(folder: &Path) -> (Vec<Task>, Vec<String>) {
    match std::fs::read_to_string(tasks_file(folder)) {
        Ok(text) => parse_tasks(&text, folder),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Vec::new(), Vec::new()),
        Err(error) => (Vec::new(), vec![format!("tasks.json could not be read: {error}")]),
    }
}

/// The `windows`, `linux` or `osx` block of the top level and of each task, laid over it for this platform.
fn apply_platform(config: &mut Value) {
    let key = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    };
    let lay_over = |value: &mut Value| {
        let Some(overrides) = value.get(key).and_then(Value::as_object).cloned() else { return };
        if let Some(object) = value.as_object_mut() {
            for (name, setting) in overrides {
                object.insert(name, setting);
            }
        }
    };
    lay_over(config);
    if let Some(tasks) = config.get_mut("tasks").and_then(Value::as_array_mut) {
        tasks.iter_mut().for_each(lay_over);
    }
}

/// What `${...}` variables stand for.
#[derive(Clone, Debug, Default)]
pub struct Variables {
    pub workspace_folder: PathBuf,
    /// The file open in the editor, if any.
    pub file: Option<PathBuf>,
}

/// `${workspaceFolder}`, `${file}` and the other variables VS Code fills in tasks; a variable Mirai doesn't know is
/// left as written.
pub fn substitute(text: &str, variables: &Variables) -> String {
    let folder = variables.workspace_folder.to_string_lossy().into_owned();
    let file = variables.file.as_ref().map(|file| file.to_string_lossy().into_owned());
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            rest = &rest[start..];
            break;
        };
        let name = &rest[start + 2..start + end];
        let value = match name {
            "workspaceFolder" | "workspaceRoot" | "cwd" => Some(folder.clone()),
            "workspaceFolderBasename" => variables.workspace_folder.file_name().map(|name| name.to_string_lossy().into_owned()),
            "file" => file.clone(),
            "relativeFile" => variables.file.as_ref().map(|file| file.strip_prefix(&variables.workspace_folder).unwrap_or(file).to_string_lossy().into_owned()),
            "fileBasename" => variables.file.as_ref().and_then(|file| file.file_name()).map(|name| name.to_string_lossy().into_owned()),
            "fileBasenameNoExtension" => variables.file.as_ref().and_then(|file| file.file_stem()).map(|name| name.to_string_lossy().into_owned()),
            "fileExtname" => variables.file.as_ref().map(|file| file.extension().map(|ext| format!(".{}", ext.to_string_lossy())).unwrap_or_default()),
            "fileDirname" => variables.file.as_ref().and_then(|file| file.parent()).map(|dir| dir.to_string_lossy().into_owned()),
            "pathSeparator" | "/" => Some(std::path::MAIN_SEPARATOR.to_string()),
            _ => name.strip_prefix("env:").map(|key| std::env::var(key).unwrap_or_default()),
        };
        match value {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[start..start + end + 1]),
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// A command ready to start.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// What the user sees as the command.
    pub display: String,
}

fn arg_text(arg: &Value) -> Option<String> {
    arg.as_str().map(str::to_owned).or_else(|| arg["value"].as_str().map(str::to_owned))
}

fn quote_for_shell(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_owned()
    }
}

/// The command a task runs, with its variables filled in. A shell task runs in `cmd /d /s /c` on Windows and
/// `sh -c` elsewhere unless its options name a shell. None for a task with no command of its own (only `dependsOn`).
pub fn command_for(task: &Task, variables: &Variables) -> Option<CommandSpec> {
    let execution = task.execution.as_ref()?;
    let variables = Variables { workspace_folder: task.workspace_folder.clone().unwrap_or_else(|| variables.workspace_folder.clone()), file: variables.file.clone() };
    let fill = |text: &str| substitute(text, &variables);
    let options = &execution["options"];
    let cwd = options["cwd"].as_str().map(|cwd| PathBuf::from(fill(cwd))).unwrap_or_else(|| variables.workspace_folder.clone());
    let env: Vec<(String, String)> = options["env"].as_object().map(|env| env.iter().filter_map(|(key, value)| Some((key.clone(), fill(value.as_str()?)))).collect()).unwrap_or_default();
    if let Some(process) = execution["process"].as_str() {
        let program = fill(process);
        let args: Vec<String> = execution["args"].as_array().into_iter().flatten().filter_map(arg_text).map(|arg| fill(&arg)).collect();
        let display = std::iter::once(program.clone()).chain(args.iter().map(|arg| quote_for_shell(arg))).collect::<Vec<_>>().join(" ");
        return Some(CommandSpec { program, args, cwd, env, display });
    }
    let line = match (&execution["commandLine"], &execution["command"]) {
        (Value::String(line), _) => fill(line),
        (_, command) => {
            let command = fill(&arg_text(command)?);
            let args = execution["args"].as_array().into_iter().flatten().filter_map(arg_text).map(|arg| quote_for_shell(&fill(&arg)));
            std::iter::once(command).chain(args).collect::<Vec<_>>().join(" ")
        }
    };
    let (program, mut args) = match options["executable"].as_str() {
        Some(shell) => (fill(shell), options["shellArgs"].as_array().into_iter().flatten().filter_map(Value::as_str).map(&fill).collect::<Vec<_>>()),
        None if cfg!(target_os = "windows") => ("cmd.exe".to_owned(), vec!["/d".to_owned(), "/s".to_owned(), "/c".to_owned()]),
        None => ("sh".to_owned(), vec!["-c".to_owned()]),
    };
    if options["executable"].is_string() && args.is_empty() {
        args = if program.to_lowercase().contains("cmd") { vec!["/d".into(), "/s".into(), "/c".into()] } else { vec!["-c".into()] };
    }
    args.push(line.clone());
    Some(CommandSpec { program, args, cwd, env, display: line })
}

/// The tasks to run for `task`, its `dependsOn` first (depth first, each once), then the task itself. Parallel
/// dependencies run one after another here.
pub fn plan<'a>(task: &'a Task, tasks: &'a [Task]) -> Result<Vec<&'a Task>, String> {
    fn visit<'a>(task: &'a Task, tasks: &'a [Task], path: &mut Vec<String>, out: &mut Vec<&'a Task>) -> Result<(), String> {
        if path.contains(&task.label) {
            return Err(format!("The task \"{}\" depends on itself through {}", task.label, path.join(" → ")));
        }
        if out.iter().any(|done| done.label == task.label) {
            return Ok(());
        }
        path.push(task.label.clone());
        for dependency in &task.depends_on {
            let label = dependency.as_str().map(str::to_owned).or_else(|| dependency["task"].as_str().map(str::to_owned));
            let Some(label) = label else { continue };
            let found = tasks.iter().find(|other| other.label == label).ok_or_else(|| format!("The task \"{}\" depends on \"{label}\", which tasks.json doesn't have", task.label))?;
            visit(found, tasks, path, out)?;
        }
        path.pop();
        out.push(task);
        Ok(())
    }
    let mut out = Vec::new();
    visit(task, tasks, &mut Vec::new(), &mut out)?;
    Ok(out)
}

/// The default build task: `group: { kind: "build", isDefault: true }`, else the only build task.
pub fn default_build_task(tasks: &[Task]) -> Option<&Task> {
    let builds: Vec<&Task> = tasks.iter().filter(|task| task.group.as_ref().is_some_and(|group| group["_id"] == "build")).collect();
    builds.iter().find(|task| task.group.as_ref().is_some_and(|group| group["isDefault"] == true)).copied().or(if builds.len() == 1 { Some(builds[0]) } else { None })
}

/// The matchers a task names, with `${workspaceFolder}` filled in, and lines about the ones that could not be used.
pub fn matchers_for(task: &Task, registry: &Registry, variables: &Variables) -> (Vec<ProblemMatcher>, Vec<String>) {
    let mut matchers = Vec::new();
    let mut problems = Vec::new();
    for description in &task.problem_matchers {
        let matcher = match description {
            Value::String(name) => match name.strip_prefix('$').and_then(|name| registry.get(name)) {
                Some(matcher) => Some(matcher.clone()),
                None => {
                    problems.push(format!("Problem matcher {name} is not known to Mirai, so its problems are not collected"));
                    None
                }
            },
            description => {
                let mut messages = Messages::new();
                let parsed = registry.parse(description, &mut messages);
                problems.extend(messages.into_iter().map(|(_, message)| message.trim().to_owned()));
                parsed
            }
        };
        if let Some(mut matcher) = matcher {
            let folder = task.workspace_folder.clone().unwrap_or_else(|| variables.workspace_folder.clone());
            let variables = Variables { workspace_folder: folder, file: variables.file.clone() };
            matcher.file_prefix = matcher.file_prefix.map(|prefix| substitute(&prefix, &variables));
            matcher.search_include = matcher.search_include.iter().map(|dir| substitute(dir, &variables)).collect();
            matcher.search_exclude = matcher.search_exclude.iter().map(|dir| substitute(dir, &variables)).collect();
            matchers.push(matcher);
        }
    }
    (matchers, problems)
}

/// A problem a task's output reported, in the editor's 0-based lines and columns.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskProblem {
    pub line: u32,
    pub column: u32,
    pub severity: u8,
    pub message: String,
    pub code: Option<String>,
    pub source: Option<String>,
}

impl TaskProblem {
    pub fn is_error(&self) -> bool {
        self.severity >= SEVERITY_ERROR
    }

    pub fn is_warning(&self) -> bool {
        self.severity == SEVERITY_WARNING
    }

    fn from_marker(marker: &Value) -> TaskProblem {
        let number = |key: &str| marker[key].as_u64().unwrap_or(1).saturating_sub(1).min(u32::MAX as u64) as u32;
        TaskProblem {
            line: number("startLineNumber"),
            column: number("startColumn"),
            severity: marker["severity"].as_u64().unwrap_or(SEVERITY_ERROR as u64) as u8,
            message: marker["message"].as_str().unwrap_or_default().to_owned(),
            code: marker["code"].as_str().map(str::to_owned),
            source: marker["source"].as_str().map(str::to_owned),
        }
    }
}

/// Problems from task output, by owner and file; they stay until a later run of the same owner clears them.
#[derive(Clone, Debug, Default)]
pub struct TaskProblems {
    by_owner: BTreeMap<String, BTreeMap<PathBuf, Vec<Value>>>,
}

impl Markers for TaskProblems {
    fn resources_of(&self, owner: &str) -> Vec<PathBuf> {
        self.by_owner.get(owner).map(|files| files.keys().cloned().collect()).unwrap_or_default()
    }

    fn is_open(&self, _resource: &PathBuf) -> bool {
        // Mirai keeps task problems apart from the language servers', so every file counts as closed and
        // `closedDocuments` matchers report everywhere.
        false
    }
}

impl TaskProblems {
    pub fn apply(&mut self, changes: Vec<MarkerChange>) {
        for change in changes {
            match change {
                MarkerChange::Set { owner, resource, markers } => {
                    self.by_owner.entry(owner).or_default().insert(resource, markers);
                }
                MarkerChange::Remove { owner, resources } => {
                    if let Some(files) = self.by_owner.get_mut(&owner) {
                        for resource in resources {
                            files.remove(&resource);
                        }
                    }
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.by_owner.clear();
    }

    /// Every file with problems, errors first inside each file.
    pub fn files(&self) -> Vec<(PathBuf, Vec<TaskProblem>)> {
        let mut by_file: BTreeMap<PathBuf, Vec<TaskProblem>> = BTreeMap::new();
        for files in self.by_owner.values() {
            for (resource, markers) in files {
                by_file.entry(resource.clone()).or_default().extend(markers.iter().map(TaskProblem::from_marker));
            }
        }
        by_file
            .into_iter()
            .filter(|(_, problems)| !problems.is_empty())
            .map(|(path, mut problems)| {
                problems.sort_by_key(|problem| (std::cmp::Reverse(problem.severity), problem.line, problem.column));
                (path, problems)
            })
            .collect()
    }

    /// (errors, warnings).
    pub fn counts(&self) -> (usize, usize) {
        let all = self.files();
        let problems = all.iter().flat_map(|(_, problems)| problems);
        let errors = problems.clone().filter(|problem| problem.is_error()).count();
        let warnings = problems.filter(|problem| problem.is_warning()).count();
        (errors, warnings)
    }
}

/// One task's output feeding its problem matchers.
pub struct OutputWatcher {
    collector: ProblemCollector,
}

impl OutputWatcher {
    pub fn new(matchers: Vec<ProblemMatcher>, problems: &TaskProblems) -> Self {
        let mut collector = ProblemCollector::new(matchers, problems);
        collector.about_to_start(problems);
        OutputWatcher { collector }
    }

    /// Feeds raw output (any line endings, colour codes allowed); returns true when a background task finished a
    /// cycle, so a watcher's problems are current.
    pub fn feed(&mut self, output: &str, problems: &mut TaskProblems) -> bool {
        let mut changes = Vec::new();
        let events = self.collector.process_output(output, &*problems, &mut changes);
        problems.apply(changes);
        events.contains(&CollectorEvent::BackgroundProcessingEnds)
    }

    /// The task ended: report what is left and clear files the run no longer reports.
    pub fn finish(&mut self, problems: &mut TaskProblems) {
        let mut changes = Vec::new();
        self.collector.done(&*problems, &mut changes);
        problems.apply(changes);
    }
}

/// What a running task sends back.
#[derive(Debug, PartialEq)]
pub enum RunEvent {
    /// Output text, stdout and stderr as they come, a line at a time.
    Output(String),
    /// Both output streams closed; the process has ended or is about to. `RunningTask::wait` gives the exit code.
    OutputClosed,
}

/// A started task process; its output comes on the receiver `start` gives with it.
pub struct RunningTask {
    child: Child,
}

fn command_of(spec: &CommandSpec) -> Command {
    let mut command = Command::new(&spec.program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
        // cmd.exe reads its command line itself, so the line goes after `/c` as written, not quoted the way Rust
        // quotes an argument.
        if spec.args.len() == 4 && spec.args[..3] == ["/d", "/s", "/c"] {
            command.raw_arg("/d /s /c").raw_arg(format!("\"{}\"", spec.args[3]));
        } else {
            command.args(&spec.args);
        }
    }
    #[cfg(not(windows))]
    command.args(&spec.args);
    command.current_dir(&spec.cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (key, value) in &spec.env {
        command.env(key, value);
    }
    command
}

impl RunningTask {
    pub fn start(spec: &CommandSpec) -> std::io::Result<(RunningTask, Receiver<RunEvent>)> {
        let mut child = command_of(spec).spawn()?;
        let (sender, events) = channel();
        let readers: Vec<Box<dyn Read + Send>> = [child.stdout.take().map(|out| Box::new(out) as Box<dyn Read + Send>), child.stderr.take().map(|err| Box::new(err) as Box<dyn Read + Send>)].into_iter().flatten().collect();
        let mut handles = Vec::new();
        for reader in readers {
            let sender: Sender<RunEvent> = sender.clone();
            handles.push(std::thread::spawn(move || {
                let mut reader = BufReader::new(reader);
                let mut line = Vec::new();
                while reader.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
                    if sender.send(RunEvent::Output(String::from_utf8_lossy(&line).into_owned())).is_err() {
                        break;
                    }
                    line.clear();
                }
            }));
        }
        std::thread::spawn(move || {
            for handle in handles {
                let _ = handle.join();
            }
            let _ = sender.send(RunEvent::OutputClosed);
        });
        Ok((RunningTask { child }, events))
    }

    /// The exit code once the process has ended, without waiting.
    pub fn try_exit_code(&mut self) -> Option<Option<i32>> {
        self.child.try_wait().ok().flatten().map(|status| status.code())
    }

    /// Waits for the process to end and gives its exit code.
    pub fn wait(&mut self) -> Option<i32> {
        self.child.wait().ok().and_then(|status| status.code())
    }

    /// The process id.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Stops the process (and on Windows the commands it started).
    pub fn stop(&mut self) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &self.child.id().to_string()]).creation_flags(0x0800_0000).status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Keeps the last `limit` lines of output, for showing.
#[derive(Clone, Debug, Default)]
pub struct OutputLog {
    lines: Vec<String>,
    partial: String,
    limit: usize,
}

impl OutputLog {
    pub fn new(limit: usize) -> Self {
        OutputLog { lines: Vec::new(), partial: String::new(), limit }
    }

    pub fn push(&mut self, text: &str) {
        let text = crate::problem_collector::strip_ansi(text);
        self.partial.push_str(&text);
        while let Some(at) = self.partial.find('\n') {
            let line = self.partial[..at].trim_end_matches('\r').to_owned();
            self.partial.drain(..=at);
            self.lines.push(line);
        }
        if self.lines.len() > self.limit {
            let extra = self.lines.len() - self.limit;
            self.lines.drain(..extra);
        }
    }

    pub fn push_line(&mut self, line: &str) {
        self.push(&format!("{line}\n"));
    }

    /// The kept lines, with any unfinished last line.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = self.lines.clone();
        if !self.partial.is_empty() {
            lines.push(self.partial.clone());
        }
        lines
    }
}

/// Lines of `tasks` per label, for a picker: (label, detail, is the default build task).
pub fn picker_rows(tasks: &[Task]) -> Vec<(String, String, bool)> {
    let default = default_build_task(tasks).map(|task| task.label.clone());
    tasks
        .iter()
        .filter(|task| !task.hide)
        .map(|task| {
            let detail = task.detail.clone().unwrap_or_else(|| {
                let command = task.execution.as_ref().map(|execution| arg_text(&execution["commandLine"]).or_else(|| arg_text(&execution["command"])).or_else(|| arg_text(&execution["process"])).unwrap_or_default()).unwrap_or_default();
                if command.is_empty() { format!("Runs {}", task.depends_on.iter().filter_map(|item| item.as_str()).collect::<Vec<_>>().join(", ")) } else { command }
            });
            (task.label.clone(), detail, default.as_deref() == Some(task.label.as_str()))
        })
        .collect()
}

/// Which file a label belongs to: `HashMap` from label to task index, for quick lookup.
pub fn index_by_label(tasks: &[Task]) -> HashMap<String, usize> {
    tasks.iter().enumerate().map(|(index, task)| (task.label.clone(), index)).collect()
}

#[cfg(test)]
mod tests;
