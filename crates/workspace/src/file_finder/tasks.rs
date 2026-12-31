//! The "task " mode of the quick open box: the project's tasks.json tasks.

use super::*;

/// A tasks.json task as the picker lists it.
#[derive(Clone, Debug)]
pub(super) struct TaskRow {
    pub(super) label: String,
    pub(super) detail: String,
    pub(super) default_build: bool,
}

/// The tasks matching the query, best first; with no query the default build task leads, the rest in file order.
pub(super) fn rank_tasks(tasks: &[TaskRow], query: &str) -> Vec<(usize, Vec<usize>)> {
    let query = query.trim();
    if query.is_empty() {
        let mut all: Vec<(usize, Vec<usize>)> = (0..tasks.len()).map(|index| (index, Vec::new())).collect();
        all.sort_by_key(|(index, _)| !tasks[*index].default_build);
        return all;
    }
    let lower = query.to_lowercase();
    let mut found: Vec<(i32, usize, Vec<usize>)> = tasks
        .iter()
        .enumerate()
        .filter_map(|(index, task)| {
            let (score, positions) = vscode_fuzzy::scorer::score_fuzzy(&task.label, query, &lower, true);
            (score > 0).then_some((score, index, positions))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, index, positions)| (index, positions)).collect()
}

impl FileFinder {
    pub(super) fn load_tasks_if_wanted(&mut self) {
        if self.tasks.is_some() || !matches!(mode_of(&self.query), Mode::Tasks(_)) {
            return;
        }
        let Some(root) = &self.root else {
            self.tasks = Some(Vec::new());
            return;
        };
        let (tasks, problems) = vscode_tasks::run::load_tasks(root);
        self.task_problem = problems.into_iter().next();
        let mut rows: Vec<TaskRow> = vscode_tasks::run::picker_rows(&tasks).into_iter().map(|(label, detail, default_build)| TaskRow { label, detail, default_build }).collect();
        // Tasks extensions provide (npm, Maven, ...), after the project's own; a tasks.json entry that configures one
        // already stands for it.
        let provided = crate::extension_tasks::provided();
        let provided: Vec<_> = provided.into_iter().filter(|task| !tasks.iter().any(|known| known.label == task.label || known.configures_task(task))).collect();
        for (label, detail, _) in vscode_tasks::run::picker_rows(&provided) {
            rows.push(TaskRow { label, detail, default_build: false });
        }
        self.tasks = Some(rows);
    }

    pub(super) fn task_rows(&self, query: &str) -> Vec<Row> {
        let tasks = self.tasks.as_deref().unwrap_or_default();
        if tasks.is_empty() {
            let message = match (&self.root, &self.task_problem) {
                (None, _) => "Open a project folder first".to_string(),
                (_, Some(problem)) => problem.clone(),
                _ => "No tasks yet. Add them in .vscode/tasks.json, as in VS Code".to_string(),
            };
            return vec![Row::Message(message)];
        }
        rank_tasks(tasks, query).into_iter().map(|(index, positions)| Row::Task { index, positions }).collect()
    }
}
