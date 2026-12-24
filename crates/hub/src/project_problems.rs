use office::check_problems::ProjectProblem;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ProblemStore {
    by_project: HashMap<String, Vec<ProjectProblem>>,
    running: HashSet<String>,
}

impl ProblemStore {
    fn project_key<'a>(&'a self, project: &str) -> Option<&'a str> {
        self.by_project.keys().chain(self.running.iter()).find(|folder| agent::projects::same_folder(folder, project)).map(String::as_str)
    }

    pub fn replace_check(&mut self, project: &str, check_name: &str, files: Option<&[String]>, new_rows: Vec<ProjectProblem>) {
        let key = self.project_key(project).unwrap_or(project).to_string();
        let rows = self.by_project.entry(key).or_default();
        rows.retain(|row| row.check != check_name || files.is_some_and(|files| !files.iter().any(|file| file.replace('\\', "/").eq_ignore_ascii_case(&row.path.replace('\\', "/")))));
        rows.extend(new_rows);
    }

    pub fn rows(&self, project: &str) -> Vec<ProjectProblem> {
        let Some(key) = self.project_key(project) else { return Vec::new() };
        let mut rows = self.by_project.get(key).cloned().unwrap_or_default();
        rows.sort_by(|left, right| left.path.cmp(&right.path).then(left.line.cmp(&right.line)));
        rows
    }

    pub fn start_run(&mut self, project: &str) -> bool {
        if self.running.iter().any(|folder| agent::projects::same_folder(folder, project)) { return false; }
        self.running.insert(project.to_string())
    }

    pub fn finish_run(&mut self, project: &str) {
        if let Some(key) = self.running.iter().find(|folder| agent::projects::same_folder(folder, project)).cloned() { self.running.remove(&key); }
    }

    pub fn is_running(&self, project: &str) -> bool {
        self.running.iter().any(|folder| agent::projects::same_folder(folder, project))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use office::check_problems::ProblemLevel;

    fn row(path: &str, line: u32, check: &str) -> ProjectProblem {
        ProjectProblem { path: path.into(), line, column: 1, severity: ProblemLevel::Error, message: "bad".into(), check: check.into() }
    }

    #[test]
    fn replaces_all_or_selected_files_for_one_check() {
        let mut store = ProblemStore::default();
        store.replace_check("C:/p", "lint", None, vec![row("a.js", 1, "lint"), row("b.js", 2, "lint")]);
        store.replace_check("c:/p", "lint", Some(&["a.js".into()]), vec![row("a.js", 3, "lint")]);
        assert_eq!(store.rows("C:/p"), vec![row("a.js", 3, "lint"), row("b.js", 2, "lint")]);
        store.replace_check("C:/p", "lint", None, vec![row("z.js", 4, "lint")]);
        assert_eq!(store.rows("C:/p"), vec![row("z.js", 4, "lint")]);
    }

    #[test]
    fn rows_sort_by_path_then_line() {
        let mut store = ProblemStore::default();
        store.replace_check("C:/p", "lint", None, vec![row("b", 2, "lint"), row("a", 8, "lint"), row("a", 1, "lint")]);
        assert_eq!(store.rows("C:/p").iter().map(|row| (&row.path, row.line)).collect::<Vec<_>>(), vec![(&"a".into(), 1), (&"a".into(), 8), (&"b".into(), 2)]);
    }

    #[test]
    fn start_and_finish_use_folder_equality() {
        let mut store = ProblemStore::default();
        assert!(store.start_run("C:/p"));
        assert!(!store.start_run("c:\\p"));
        assert!(store.is_running("C:/p"));
        store.finish_run("c:\\p");
        assert!(!store.is_running("C:/p"));
    }
}
