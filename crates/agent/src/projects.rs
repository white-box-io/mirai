//! The sidebar tree: project folders (saved projects + folders added here) with their threads under them.

use crate::brain::{self, Project};
use crate::thread::Thread;

/// One project heading and the threads in its folder, newest first.
pub struct ProjectGroup {
    pub folder: String,
    pub title: String,
    pub threads: Vec<usize>,
}

/// One line of the sidebar list.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarRow {
    Project(String),
    Thread(usize),
}

/// True when `folder` is `project_folder` or inside it.
fn is_inside(folder: &str, project_folder: &str) -> bool {
    let folder = brain::normalize(folder);
    let project_folder = brain::normalize(project_folder);
    folder == project_folder || folder.starts_with(&format!("{project_folder}\\"))
}

/// Per-project choices from preferences.
pub struct LocalProjectSettings<'a> {
    pub own_folders: &'a [String],
    pub archived: &'a [String],
    pub names: &'a std::collections::BTreeMap<String, String>,
    pub workspaces: &'a std::collections::BTreeMap<String, String>,
    /// Empty = show every workspace.
    pub current_workspace: &'a str,
}

impl LocalProjectSettings<'_> {
    pub fn workspace_of(&self, folder: &str) -> Option<String> {
        self.workspaces.iter().find(|(project_folder, _)| same_folder(project_folder, folder)).map(|(_, workspace)| workspace.clone())
    }

    fn is_shown(&self, folder: &str) -> bool {
        self.current_workspace.is_empty() || self.workspace_of(folder).as_deref() == Some(self.current_workspace)
    }

    pub fn is_archived(&self, folder: &str) -> bool {
        self.archived.iter().any(|archived| same_folder(archived, folder))
    }

    fn name_for(&self, folder: &str) -> Option<String> {
        self.names.iter().find(|(named_folder, _)| same_folder(named_folder, folder)).map(|(_, name)| name.clone())
    }
}

/// Known projects (folder, title, is_saved): saved ones, then own folders. Local names win.
pub fn known_projects(saved_projects: &[Project], local: &LocalProjectSettings) -> Vec<(String, String, bool)> {
    let mut known: Vec<(String, String, bool)> = saved_projects
        .iter()
        .filter(|project| !project.folder.is_empty())
        .map(|project| (project.folder.clone(), project.title.clone(), true))
        .collect();
    for folder in local.own_folders {
        if !known.iter().any(|(known_folder, _, _)| same_folder(known_folder, folder)) {
            known.push((folder.clone(), short_folder_name(folder), false));
        }
    }
    for (folder, title, _) in known.iter_mut() {
        if let Some(name) = local.name_for(folder) {
            *title = name;
        }
    }
    known
}

/// The project a folder belongs to: the longest known project folder containing it.
pub fn project_of(folder: &str, known: &[(String, String, bool)]) -> Option<(String, String)> {
    known
        .iter()
        .filter(|(project_folder, _, _)| is_inside(folder, project_folder))
        .max_by_key(|(project_folder, _, _)| project_folder.len())
        .map(|(project_folder, title, _)| (project_folder.clone(), title.clone()))
}

/// Groups the shown threads by project. Projects with threads come first (newest activity first);
/// empty projects follow unless `only_with_threads` (used while searching). Archived projects are left out.
pub fn group_threads(
    saved_projects: &[Project],
    local: &LocalProjectSettings,
    threads: &[Thread],
    shown_threads: &[usize],
    only_with_threads: bool,
) -> Vec<ProjectGroup> {
    let known: Vec<_> = known_projects(saved_projects, local).into_iter().filter(|(folder, _, _)| !local.is_archived(folder)).collect();
    let mut groups: Vec<ProjectGroup> = Vec::new();
    for &thread_index in shown_threads {
        let cwd = &threads[thread_index].cwd;
        if local.archived.iter().any(|archived| is_inside(cwd, archived)) {
            continue;
        }
        let (folder, title) = project_of(cwd, &known).unwrap_or_else(|| (cwd.clone(), short_folder_name(cwd)));
        match groups.iter_mut().find(|group| brain::normalize(&group.folder) == brain::normalize(&folder)) {
            Some(group) => group.threads.push(thread_index),
            None => groups.push(ProjectGroup { folder, title, threads: vec![thread_index] }),
        }
    }
    if !only_with_threads {
        for (folder, title, _) in known {
            if !groups.iter().any(|group| brain::normalize(&group.folder) == brain::normalize(&folder)) {
                groups.push(ProjectGroup { folder, title, threads: Vec::new() });
            }
        }
    }
    groups.retain(|group| local.is_shown(&group.folder));
    groups
}

/// Sidebar lines: each heading, then its threads unless the project is folded.
pub fn rows(groups: &[ProjectGroup], is_folded: impl Fn(&str) -> bool) -> Vec<SidebarRow> {
    let mut rows = Vec::new();
    for group in groups {
        rows.push(SidebarRow::Project(group.folder.clone()));
        if !is_folded(&group.folder) {
            rows.extend(group.threads.iter().map(|thread_index| SidebarRow::Thread(*thread_index)));
        }
    }
    rows
}

/// Last part of a folder path: `F:\work\crm` → `crm`.
pub fn short_folder_name(folder: &str) -> String {
    std::path::Path::new(folder).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| folder.to_string())
}

pub fn same_folder(first: &str, second: &str) -> bool {
    brain::normalize(first) == brain::normalize(second)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_needs_a_whole_folder_name() {
        assert!(is_inside("F:/work/app/src", "F:\\work\\app"));
        assert!(is_inside("f:\\work\\app", "F:\\work\\app\\"));
        assert!(!is_inside("F:\\work\\app-two", "F:\\work\\app"));
    }

    #[test]
    fn workspace_shows_only_its_projects() {
        let own = vec!["F:\\office\\crm".to_string(), "F:\\home\\blog".to_string()];
        let names = Default::default();
        let mut workspaces = std::collections::BTreeMap::new();
        workspaces.insert("F:/office/crm".to_string(), "Office".to_string());
        let shown = |current: &str| -> Vec<String> {
            let local = LocalProjectSettings { own_folders: &own, archived: &[], names: &names, workspaces: &workspaces, current_workspace: current };
            group_threads(&[], &local, &[], &[], false).into_iter().map(|group| group.folder).collect()
        };
        assert_eq!(shown(""), own);
        assert_eq!(shown("Office"), vec!["F:\\office\\crm".to_string()]);
        assert!(shown("Personal").is_empty());
    }
}
