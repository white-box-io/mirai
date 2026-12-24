use super::*;
use std::process::Command;

/// A project snapshotted at turn 3 and then changed: two files edited, one deleted, one added.
struct Project {
    folder: PathBuf,
    thread: String,
}

impl Project {
    fn new(label: &str, with_git: bool) -> Self {
        let kind = if with_git { "git" } else { "plain" };
        let name = format!("{label}-{kind}-{}", std::process::id());
        let folder = std::env::temp_dir().join(format!("mirai-cp-{name}"));
        let thread = format!("test-{name}");
        forget_thread(&thread);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        if with_git {
            assert!(Command::new("git").arg("-C").arg(&folder).args(["init", "-q"]).output().unwrap().status.success());
        }
        let project = Self { folder, thread };
        project.write("a.txt", "one");
        project.write("b.txt", "one");
        project.write("sub/gone.txt", "kept");
        take(project.folder.to_str().unwrap(), &project.thread, 3);
        assert!(has(&project.thread, 3));
        project.write("a.txt", "two");
        project.write("b.txt", "two");
        std::fs::remove_file(project.folder.join("sub/gone.txt")).unwrap();
        project.write("new.txt", "new");
        project
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.folder.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The text of a.txt, b.txt, sub/gone.txt and new.txt; None for a missing file.
    fn files(&self) -> [Option<String>; 4] {
        ["a.txt", "b.txt", "sub/gone.txt", "new.txt"].map(|relative| std::fs::read_to_string(self.folder.join(relative)).ok())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
        forget_thread(&self.thread);
    }
}

fn texts(expected: [Option<&str>; 4]) -> [Option<String>; 4] {
    expected.map(|text| text.map(String::from))
}

#[test]
fn git_checkpoint_restores_files_and_leaves_your_index_alone() {
    let project = Project::new("all", true);
    let plan = plan_restore(&project.thread, 3).unwrap();
    assert_eq!((plan.changed.len(), plan.removed.len()), (3, 1));
    assert_eq!(restore(&project.thread, 3).unwrap(), 4);
    assert_eq!(project.files(), texts([Some("one"), Some("one"), Some("kept"), None]));
    let staged = Command::new("git").arg("-C").arg(&project.folder).args(["diff", "--cached", "--name-only"]).output().unwrap();
    assert!(staged.stdout.is_empty());
}

#[test]
fn only_the_picked_files_are_restored() {
    for with_git in [true, false] {
        let project = Project::new("picked", with_git);
        let done = restore_files(&project.thread, 3, &["a.txt".to_string(), "new.txt".to_string()]).unwrap();
        assert_eq!((done.rewritten, done.removed), (vec!["a.txt".to_string()], vec!["new.txt".to_string()]));
        assert_eq!(project.files(), texts([Some("one"), Some("two"), None, None]));
    }
}

#[test]
fn a_path_outside_the_plan_is_refused() {
    for with_git in [true, false] {
        let project = Project::new("refused", with_git);
        assert!(restore_files(&project.thread, 3, &["a.txt".to_string(), "other.txt".to_string()]).is_err());
        assert_eq!(project.files(), texts([Some("two"), Some("two"), None, Some("new")]));
        assert!(!can_undo_restore(&project.thread));
    }
}

#[test]
fn undo_brings_the_newer_files_back() {
    for with_git in [true, false] {
        let project = Project::new("undo", with_git);
        assert!(!can_undo_restore(&project.thread));
        restore(&project.thread, 3).unwrap();
        assert!(can_undo_restore(&project.thread));
        assert_eq!(undo_restore(&project.thread).unwrap(), 4);
        assert_eq!(project.files(), texts([Some("two"), Some("two"), None, Some("new")]));
        assert!(!can_undo_restore(&project.thread));
        assert!(undo_restore(&project.thread).is_err());
    }
}

#[test]
fn nothing_changes_when_the_undo_point_cannot_be_saved() {
    for with_git in [true, false] {
        let project = Project::new("blocked", with_git);
        std::fs::write(thread_dir(&project.thread).join("undo.new"), "in the way").unwrap();
        assert!(restore(&project.thread, 3).is_err());
        assert_eq!(project.files(), texts([Some("two"), Some("two"), None, Some("new")]));
        assert!(!can_undo_restore(&project.thread));
    }
}
