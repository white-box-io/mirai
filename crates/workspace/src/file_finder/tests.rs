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
}
