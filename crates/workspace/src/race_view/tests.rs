use super::{FileStat, Summary, checks_line, first_line, format_duration, format_tokens, metrics_line, stats_line, task_prompt, thread_is_settled, total_tokens};
use std::path::Path;

#[test]
fn a_thread_is_settled_only_when_nothing_is_left_to_happen() {
    assert!(thread_is_settled(1, false, false, false));
    assert!(!thread_is_settled(0, false, false, false));
    assert!(!thread_is_settled(1, true, false, false));
    assert!(!thread_is_settled(1, false, true, false));
    assert!(!thread_is_settled(1, false, false, true));
}

#[test]
fn result_lines_are_short_and_plain() {
    assert_eq!(format_duration(42), "42s");
    assert_eq!(format_duration(125), "2m 05s");
    assert_eq!(format_tokens(900), "900 tokens");
    assert_eq!(format_tokens(12_340), "12.3k tokens");
    assert_eq!(total_tokens(None, None), None);
    assert_eq!(total_tokens(Some(10), None), Some(10));
    let summary = Summary { model: "sonnet".into(), seconds: 65, tokens: Some(2500), cost: Some("$0.04".into()), ..Default::default() };
    assert_eq!(metrics_line(&summary), "1m 05s \u{b7} 2.5k tokens \u{b7} $0.04 \u{b7} sonnet");
    assert_eq!(metrics_line(&Summary::default()), "0s");
    let files = vec![FileStat { path: "a".into(), added: 3, removed: 1 }, FileStat { path: "b".into(), added: 2, removed: 0 }];
    assert_eq!(stats_line(&files), "2 files +5 -1");
    assert_eq!(stats_line(&files[..1]), "1 file +3 -1");
    assert_eq!(stats_line(&[]), "No changes");
    assert_eq!(checks_line(&[]), "No checks ran");
    assert_eq!(checks_line(&[("php lint".into(), true), ("cargo check".into(), false)]), "Checks: php lint passed / cargo check failed");
}

#[test]
fn the_task_prompt_names_the_worktree_and_forbids_commits() {
    let text = task_prompt("Fix the bug\n", Path::new("C:/p/.mirai-worktrees/race-aa-1"));
    assert!(text.starts_with("Fix the bug\n\nThis is a race"));
    assert!(text.contains("race-aa-1") && text.contains("Do not commit, push"));
    assert_eq!(first_line("\n  Fix it  \nmore"), "Fix it");
}
