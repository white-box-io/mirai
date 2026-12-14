//! Decides which file-system events are worth a reload: not `.git` internals, build output or gitignored paths.
//! Every `.gitignore` between the root and the changed path counts; the deepest matching rule wins.

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const BUILD_FOLDERS: [&str; 5] = ["target", "node_modules", "vendor", "dist", "build"];
const GIT_FILES_THAT_MATTER: [&str; 2] = ["HEAD", "index"];

#[derive(Default)]
pub struct EventFilter {
    root: Option<PathBuf>,
    rules_by_folder: HashMap<PathBuf, Gitignore>,
}

impl EventFilter {
    pub fn for_root(root: &Path) -> Self {
        let mut filter = Self { root: Some(root.to_path_buf()), rules_by_folder: HashMap::new() };
        filter.read_rules(root);
        filter
    }

    /// True when at least one changed path is worth a reload. An event without paths always is.
    pub fn event_matters(&mut self, paths: &[PathBuf]) -> bool {
        if paths.iter().any(|path| path.file_name().is_some_and(|name| name == ".gitignore")) {
            self.forget_rules();
            return true;
        }
        paths.is_empty() || paths.iter().any(|path| !self.is_noise(path))
    }

    fn forget_rules(&mut self) {
        self.rules_by_folder.clear();
    }

    fn read_rules(&mut self, folder: &Path) {
        let mut builder = GitignoreBuilder::new(folder);
        let _ = builder.add(folder.join(".gitignore"));
        if self.root.as_deref() == Some(folder) {
            let _ = builder.add(folder.join(".git").join("info").join("exclude"));
        }
        let rules = builder.build().unwrap_or_else(|_| Gitignore::empty());
        self.rules_by_folder.insert(folder.to_path_buf(), rules);
    }

    fn is_noise(&mut self, path: &Path) -> bool {
        let Some(root) = self.root.clone() else { return false };
        let Ok(relative) = path.strip_prefix(&root) else { return false };
        let parts: Vec<String> = relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
        if parts.first().is_some_and(|first| first == ".git") {
            return !is_git_file_that_matters(&parts);
        }
        if is_inside_build_folder(&parts) {
            return true;
        }
        self.is_ignored_by_gitignores(&root, &parts, path.is_dir())
    }

    /// Walks down from the root; a path is ignored when it, or any parent folder of it, is.
    fn is_ignored_by_gitignores(&mut self, root: &Path, parts: &[String], last_is_dir: bool) -> bool {
        let mut folders_with_rules = vec![root.to_path_buf()];
        let mut current = root.to_path_buf();
        for (index, part) in parts.iter().enumerate() {
            current = current.join(part);
            let is_last = index + 1 == parts.len();
            let is_dir = !is_last || last_is_dir;
            if self.deepest_rule_ignores(&folders_with_rules, &current, is_dir) {
                return true;
            }
            if is_dir && !is_last {
                folders_with_rules.push(current.clone());
            }
        }
        false
    }

    fn deepest_rule_ignores(&mut self, folders_with_rules: &[PathBuf], candidate: &Path, is_dir: bool) -> bool {
        for folder in folders_with_rules.iter().rev() {
            if !self.rules_by_folder.contains_key(folder) {
                self.read_rules(folder);
            }
            let Some(rules) = self.rules_by_folder.get(folder) else { continue };
            let verdict = rules.matched(candidate, is_dir);
            if verdict.is_ignore() {
                return true;
            }
            if verdict.is_whitelist() {
                return false;
            }
        }
        false
    }
}

fn is_git_file_that_matters(parts: &[String]) -> bool {
    parts.len() == 2 && GIT_FILES_THAT_MATTER.contains(&parts[1].as_str())
}

fn is_inside_build_folder(parts: &[String]) -> bool {
    let parent_folders = &parts[..parts.len().saturating_sub(1)];
    parent_folders.iter().any(|part| BUILD_FOLDERS.contains(&part.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter() -> EventFilter {
        EventFilter { root: Some(PathBuf::from("/p")), rules_by_folder: HashMap::new() }
    }

    fn matters(path: &str) -> bool {
        filter().event_matters(&[PathBuf::from(path)])
    }

    fn temp_project(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mirai-watch-filter-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[::core::prelude::v1::test]
    fn git_internals_are_noise_except_head_and_index() {
        assert!(!matters("/p/.git/objects/ab"));
        assert!(!matters("/p/.git/index.lock"));
        assert!(matters("/p/.git/HEAD"));
        assert!(matters("/p/.git/index"));
    }

    #[::core::prelude::v1::test]
    fn build_output_is_noise_but_the_folder_itself_is_not() {
        assert!(!matters("/p/target/debug/app.exe"));
        assert!(!matters("/p/web/node_modules/x/y.js"));
        assert!(!matters("/p/vendor/lib/a.php"));
        assert!(!matters("/p/dist/bundle.js"));
        assert!(!matters("/p/build/out.o"));
        assert!(matters("/p/target"));
        assert!(matters("/p/src/main.rs"));
    }

    #[::core::prelude::v1::test]
    fn one_real_path_makes_the_event_matter() {
        let paths = [PathBuf::from("/p/target/a"), PathBuf::from("/p/readme.md")];
        assert!(filter().event_matters(&paths));
        assert!(filter().event_matters(&[]));
    }

    #[::core::prelude::v1::test]
    fn root_gitignore_rules_are_honoured() {
        let root = temp_project("root");
        std::fs::write(root.join(".gitignore"), "cache/\n*.log\n").unwrap();
        let mut filter = EventFilter::for_root(&root);
        let ignored_folder = filter.event_matters(&[root.join("cache").join("bundle.js")]);
        let ignored_file = filter.event_matters(&[root.join("run.log")]);
        let normal = filter.event_matters(&[root.join("src").join("lib.rs")]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!ignored_folder);
        assert!(!ignored_file);
        assert!(normal);
    }

    #[::core::prelude::v1::test]
    fn nested_gitignore_applies_only_below_its_folder() {
        let root = temp_project("nested");
        std::fs::create_dir_all(root.join("app").join("src")).unwrap();
        std::fs::write(root.join("app").join(".gitignore"), "*.tmp\ngenerated/\n").unwrap();
        let mut filter = EventFilter::for_root(&root);
        let inside_ignored_file = filter.event_matters(&[root.join("app").join("src").join("a.tmp")]);
        let inside_ignored_folder = filter.event_matters(&[root.join("app").join("generated").join("x.rs")]);
        let outside_same_pattern = filter.event_matters(&[root.join("a.tmp")]);
        let inside_normal = filter.event_matters(&[root.join("app").join("src").join("a.rs")]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!inside_ignored_file);
        assert!(!inside_ignored_folder);
        assert!(outside_same_pattern);
        assert!(inside_normal);
    }

    #[::core::prelude::v1::test]
    fn nested_gitignore_can_whitelist_what_the_root_ignores() {
        let root = temp_project("whitelist");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        std::fs::write(root.join("docs").join(".gitignore"), "!keep.log\n").unwrap();
        let mut filter = EventFilter::for_root(&root);
        let kept = filter.event_matters(&[root.join("docs").join("keep.log")]);
        let still_ignored = filter.event_matters(&[root.join("docs").join("other.log")]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(kept);
        assert!(!still_ignored);
    }

    #[::core::prelude::v1::test]
    fn changing_a_gitignore_always_matters_and_reloads_the_rules() {
        let root = temp_project("reload");
        let mut filter = EventFilter::for_root(&root);
        assert!(filter.event_matters(&[root.join("a.log")]));
        std::fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        assert!(filter.event_matters(&[root.join(".gitignore")]));
        let after = filter.event_matters(&[root.join("a.log")]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!after);
    }
}
