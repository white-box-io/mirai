//! Workspaces (Office, Personal, …) and the projects inside them.

use agent::projects::{self, ProjectGroup};
use agent::thread::ThreadState;
use serde_json::{Value, json};

use crate::Hub;

impl Hub {
    pub fn local_project_settings(&self) -> projects::LocalProjectSettings<'_> {
        projects::LocalProjectSettings {
            own_folders: &self.own_projects,
            archived: &self.archived_projects,
            names: &self.project_names,
            workspaces: &self.project_workspaces,
            current_workspace: &self.workspace,
        }
    }
    /// Threads shown in the sidebar (newest first). A search also finds archived ones.
    pub fn visible_threads(&self, search: &str) -> Vec<usize> {
        let query = search.to_lowercase();
        (0..self.threads.len())
            .rev()
            .filter(|thread_index| {
                let thread = &self.threads[*thread_index];
                if query.is_empty() {
                    return !thread.archived;
                }
                let agent_id = &self.pool.agent(thread.agent_index).spec.id;
                [thread.title.as_str(), agent_id.as_str(), thread.cwd.as_str()].iter().any(|field| field.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// Sidebar tree: projects of the shown workspace, each with its threads.
    pub fn project_groups(&self, search: &str) -> Vec<ProjectGroup> {
        let searching = !search.is_empty();
        projects::group_threads(&self.projects, &self.local_project_settings(), &self.threads, &self.visible_threads(search), searching)
    }

    /// Every project of every workspace, so a file or thread can be matched to its project
    /// whichever workspace the sidebar shows.
    pub fn all_project_groups(&self) -> Vec<ProjectGroup> {
        let local = projects::LocalProjectSettings { current_workspace: "", ..self.local_project_settings() };
        projects::group_threads(&self.projects, &local, &self.threads, &self.visible_threads(""), false)
    }

    pub fn is_folded(&self, folder: &str) -> bool {
        self.folded_projects.iter().any(|folded| projects::same_folder(folded, folder))
    }

    pub fn toggle_folded(&mut self, folder: &str) {
        match self.folded_projects.iter().position(|folded| projects::same_folder(folded, folder)) {
            Some(position) => {
                self.folded_projects.remove(position);
            }
            None => self.folded_projects.push(folder.to_string()),
        }
        self.save_preferences();
    }

    /// True when the sidebar shows all workspaces, or the folder's project is in the shown one.
    pub fn in_shown_workspace(&self, folder: &str) -> bool {
        self.workspace.is_empty() || self.workspace_of(folder).as_deref() == Some(self.workspace.as_str())
    }

    pub fn workspace_of(&self, folder: &str) -> Option<String> {
        self.local_project_settings().workspace_of(folder)
    }

    /// Put a project in a workspace (None = no workspace).
    pub fn set_project_workspace(&mut self, folder: &str, workspace: Option<&str>) {
        self.project_workspaces.retain(|project_folder, _| !projects::same_folder(project_folder, folder));
        if let Some(workspace) = workspace.filter(|name| !name.is_empty()) {
            self.project_workspaces.insert(folder.to_string(), workspace.to_string());
        }
        self.save_preferences();
    }

    pub fn create_workspace(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("name is empty".into());
        }
        if self.workspaces.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            return Err(format!("workspace {name} exists"));
        }
        self.workspaces.push(name.to_string());
        self.save_preferences();
        Ok(())
    }

    pub fn rename_workspace(&mut self, old_name: &str, new_name: &str) -> Result<(), String> {
        let new_name = new_name.trim();
        if new_name.is_empty() || self.workspaces.iter().any(|known| known.eq_ignore_ascii_case(new_name) && known != old_name) {
            return Err("name is empty or taken".into());
        }
        let Some(position) = self.workspaces.iter().position(|known| known == old_name) else { return Err(format!("no workspace {old_name}")) };
        self.workspaces[position] = new_name.to_string();
        for workspace in self.project_workspaces.values_mut().filter(|workspace| *workspace == old_name) {
            *workspace = new_name.to_string();
        }
        if self.workspace == old_name {
            self.workspace = new_name.to_string();
        }
        self.save_preferences();
        Ok(())
    }

    /// Projects in it go back to no workspace. Nothing else changes.
    pub fn remove_workspace(&mut self, name: &str) -> Result<(), String> {
        let Some(position) = self.workspaces.iter().position(|known| known == name) else { return Err(format!("no workspace {name}")) };
        self.workspaces.remove(position);
        self.project_workspaces.retain(|_, workspace| workspace != name);
        if self.workspace == name {
            self.workspace.clear();
        }
        self.save_preferences();
        Ok(())
    }

    /// "" shows every workspace.
    pub fn show_workspace(&mut self, name: &str) -> Result<(), String> {
        if !name.is_empty() && !self.workspaces.iter().any(|known| known == name) {
            return Err(format!("no workspace {name}"));
        }
        self.workspace = name.to_string();
        self.save_preferences();
        Ok(())
    }

    /// Make the folder the one new threads open in; adds it as a project if new.
    pub fn use_folder(&mut self, folder: &str) -> Result<(), String> {
        if !std::path::Path::new(folder).is_dir() {
            return Err(format!("not a folder: {folder}"));
        }
        self.working_folder = folder.to_string();
        self.archived_projects.retain(|archived| !projects::same_folder(archived, folder));
        self.recent_folders.retain(|recent| recent != folder);
        self.recent_folders.insert(0, folder.to_string());
        self.recent_folders.truncate(12);
        self.add_own_project(folder);
        // A project added while a workspace is shown joins that workspace.
        if !self.workspace.is_empty() && self.workspace_of(folder).is_none() {
            self.project_workspaces.insert(folder.to_string(), self.workspace.clone());
        }
        self.spare = None;
        self.save_preferences();
        Ok(())
    }

    pub fn add_own_project(&mut self, folder: &str) {
        let known = self.projects.iter().any(|project| projects::same_folder(&project.folder, folder))
            || self.own_projects.iter().any(|own| projects::same_folder(own, folder));
        if !known {
            self.own_projects.push(folder.to_string());
        }
        self.archived_projects.retain(|archived| !projects::same_folder(archived, folder));
    }

    pub fn rename_project(&mut self, folder: &str, name: &str) {
        let name = name.trim();
        self.project_names.retain(|named_folder, _| !projects::same_folder(named_folder, folder));
        if !name.is_empty() {
            self.project_names.insert(folder.to_string(), name.to_string());
        }
        self.save_preferences();
    }

    pub fn set_project_archived(&mut self, folder: &str, archived: bool) {
        self.archived_projects.retain(|existing| !projects::same_folder(existing, folder));
        if archived {
            self.archived_projects.push(folder.to_string());
        }
        self.save_preferences();
    }

    /// Takes a project off the list. Never deletes anything on disk; its threads stay.
    pub fn remove_project(&mut self, folder: &str) -> Result<(), String> {
        let saved_before = self.projects.len();
        self.projects.retain(|project| !projects::same_folder(&project.folder, folder));
        let own_before = self.own_projects.len();
        self.own_projects.retain(|own| !projects::same_folder(own, folder));
        if self.projects.len() == saved_before && self.own_projects.len() == own_before {
            return Err("not in the project list".into());
        }
        if self.projects.len() != saved_before {
            let _ = agent::brain::save_projects(&self.projects);
        }
        self.archived_projects.retain(|archived| !projects::same_folder(archived, folder));
        self.folded_projects.retain(|folded| !projects::same_folder(folded, folder));
        self.project_names.retain(|named_folder, _| !projects::same_folder(named_folder, folder));
        self.project_workspaces.retain(|project_folder, _| !projects::same_folder(project_folder, folder));
        if projects::same_folder(&self.working_folder, folder) {
            self.recent_folders.retain(|recent| !projects::same_folder(recent, folder));
            if let Some(next) = self.recent_folders.iter().find(|recent| std::path::Path::new(recent.as_str()).is_dir()).cloned() {
                self.working_folder = next;
            }
        }
        self.save_preferences();
        Ok(())
    }

    /// Worker rules of a project (empty = none). Saved in `~/.mirai/projects.json`.
    pub fn set_project_rules(&mut self, folder: &str, rules: &str) {
        match self.projects.iter_mut().find(|project| projects::same_folder(&project.folder, folder)) {
            Some(project) => project.worker_rules = rules.to_string(),
            None => self.projects.push(agent::brain::Project {
                title: self.project_names.get(folder).cloned().unwrap_or_else(|| projects::short_folder_name(folder)),
                folder: folder.to_string(),
                worker_rules: rules.to_string(),
                pinned_files: Vec::new(),
                check_command: String::new(),
            }),
        }
        let _ = agent::brain::save_projects(&self.projects);
    }

    /// Files attached to the first turn of every new session in this project.
    pub fn set_pinned_files(&mut self, folder: &str, files: Vec<String>) {
        match self.projects.iter_mut().find(|project| projects::same_folder(&project.folder, folder)) {
            Some(project) => project.pinned_files = files,
            None => self.projects.push(agent::brain::Project {
                title: self.project_names.get(folder).cloned().unwrap_or_else(|| projects::short_folder_name(folder)),
                folder: folder.to_string(),
                worker_rules: String::new(),
                pinned_files: files,
                check_command: String::new(),
            }),
        }
        let _ = agent::brain::save_projects(&self.projects);
    }

    pub fn pinned_files(&self, folder: &str) -> Vec<String> {
        self.projects.iter().find(|project| projects::same_folder(&project.folder, folder)).map(|project| project.pinned_files.clone()).unwrap_or_default()
    }

    pub fn project_rules(&self, folder: &str) -> String {
        agent::brain::rules_for_folder(&self.projects, folder)
    }

    pub fn project_list(&self) -> Value {
        let local = self.local_project_settings();
        let known = projects::known_projects(&self.projects, &local);
        let thread_projects: Vec<Option<(String, String)>> = self.threads.iter().map(|thread| projects::project_of(&thread.cwd, &known)).collect();
        let list: Vec<Value> = known
            .iter()
            .map(|(folder, title, _)| {
                let thread_count = thread_projects.iter().flatten().filter(|(project_folder, _)| project_folder == folder).count();
                json!({
                    "folder": folder,
                    "name": title,
                    "archived": local.is_archived(folder),
                    "selected": projects::same_folder(folder, &self.working_folder),
                    "threads": thread_count,
                    "workspace": self.workspace_of(folder),
                    "hasWorkerRules": !self.project_rules(folder).is_empty(),
                    "checks": crate::project_checks::checks_json(folder),
                })
            })
            .collect();
        json!({
            "workingFolder": self.working_folder,
            "workspaces": self.workspaces,
            "shownWorkspace": if self.workspace.is_empty() { "all" } else { &self.workspace },
            "projects": list
        })
    }

    /// Projects to pick from (folder, display name): most recently used first, archived left out.
    pub fn project_choices(&self) -> Vec<(String, String)> {
        let local = self.local_project_settings();
        let known: Vec<(String, String, bool)> = projects::known_projects(&self.projects, &local).into_iter().filter(|(folder, _, _)| !local.is_archived(folder)).collect();
        let mut choices: Vec<(String, String)> = Vec::new();
        let used_folders = self.threads.iter().rev().filter_map(|thread| projects::project_of(&thread.cwd, &known));
        let unused_folders = known.iter().map(|(folder, title, _)| (folder.clone(), title.clone()));
        for (folder, title) in used_folders.chain(unused_folders) {
            if !self.in_shown_workspace(&folder) {
                continue;
            }
            if !choices.iter().any(|(chosen, _)| projects::same_folder(chosen, &folder)) {
                choices.push((folder, title));
            }
        }
        choices
    }

    /// The project a folder belongs to, as (folder, display name).
    pub fn project_for_folder(&self, folder: &str) -> Option<(String, String)> {
        let local = self.local_project_settings();
        projects::project_of(folder, &projects::known_projects(&self.projects, &local))
    }

    pub fn running_thread_count(&self) -> usize {
        self.threads.iter().filter(|thread| thread.state == ThreadState::Running).count()
    }

    /// Something on screen counts time (a running turn, a session opening, a queued message).
    pub fn has_live_work(&self) -> bool {
        self.threads.iter().any(|thread| thread.state == ThreadState::Running || thread.session_opening || thread.queued_prompt.is_some())
    }
}
