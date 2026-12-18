use super::*;

#[::core::prelude::v1::test]
fn hit_splits_folder_and_name() {
    let hit = make_hit("src/main.rs", &[4, 5]);
    assert_eq!((hit.folder.as_str(), hit.name.as_str()), ("src", "main.rs"));
    assert_eq!(hit.name_positions, vec![0, 1]);
}

#[::core::prelude::v1::test]
fn runs_mark_matched_letters() {
    assert_eq!(highlight_runs("main.rs", &[0, 1, 6]), vec![("ma".to_string(), true), ("in.r".to_string(), false), ("s".to_string(), true)]);
}

#[::core::prelude::v1::test]
fn path_joins_each_part() {
    let path = path_under(Path::new("root"), "a/b/c.rs");
    assert_eq!(path, Path::new("root").join("a").join("b").join("c.rs"));
}

#[::core::prelude::v1::test]
fn first_character_picks_the_mode() {
    assert_eq!(mode_of("main"), Mode::Files("main"));
    assert_eq!(mode_of(">save"), Mode::Commands("save"));
    assert_eq!(mode_of(":42"), Mode::Line("42"));
    assert_eq!(mode_of("task build"), Mode::Tasks("build"));
    assert_eq!(mode_of("tasks.rs"), Mode::Files("tasks.rs"));
}

#[::core::prelude::v1::test]
fn file_lists_keep_only_the_three_most_recent_roots() {
    forget_cached_file_lists();
    let root = |name: &str| PathBuf::from(name);
    for name in ["a", "b", "c"] {
        store_files(&root(name), Arc::new(vec![name.to_string()]));
    }
    assert!(cached_files(&root("a")).is_some());
    store_files(&root("d"), Arc::new(vec!["d".to_string()]));
    assert!(cached_files(&root("b")).is_none());
    assert!(cached_files(&root("a")).is_some());
    assert!(cached_files(&root("c")).is_some());
    assert!(cached_files(&root("d")).is_some());
    forget_cached_file_lists();
}

#[::core::prelude::v1::test]
fn tasks_rank_by_label_and_the_default_build_leads() {
    let row = |label: &str, default_build: bool| TaskRow { label: label.to_string(), detail: String::new(), default_build };
    let tasks = vec![row("test", false), row("watch", false), row("build", true)];
    let order: Vec<usize> = rank_tasks(&tasks, "").into_iter().map(|(index, _)| index).collect();
    assert_eq!(order, [2, 0, 1]);
    let found = rank_tasks(&tasks, "wat");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0], (1, vec![0, 1, 2]));
}
