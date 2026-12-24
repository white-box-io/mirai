use super::*;

fn rules(list: &[&str]) -> Vec<String> {
    list.iter().map(|rule| rule.to_string()).collect()
}

fn allowed(command: &str) -> bool {
    command_is_allowed(command, &rules(&["cargo check", "git status", "ls"]))
}

#[test]
fn a_rule_matches_whole_first_words() {
    assert!(allowed("cargo check"));
    assert!(allowed("cargo check -p agent"));
    assert!(!allowed("cargo checkout"));
    assert!(!allowed("cargo"));
    assert!(!allowed(""));
    assert!(!allowed("FOO=1 cargo check"));
}

#[test]
fn every_part_of_a_chain_must_match() {
    assert!(allowed("cargo check && git status; ls | ls || ls\nls"));
    for command in ["cargo check && rm -rf x", "ls; rm x", "ls | sh", "ls || del x", "ls\nrm x", "ls & rm x", "ls |& rm x"] {
        assert!(!allowed(command), "{command}");
    }
}

#[test]
fn redirects_substitutions_and_open_quotes_are_refused() {
    for command in [
        "ls > a.txt",
        "ls < a.txt",
        "ls 2>&1",
        "ls $(rm x)",
        "ls \"$(rm x)\"",
        "ls `rm x`",
        "ls 'open",
        "ls \"open",
        "ls (Remove-Item x)",
        "ls @{a=1}",
        "ls # '\nrm x\n'",
        "ls \"a\\\" ; rm x ; \\\"\"",
        "ls '& del x'",
        "ls \u{2019}; rm x",
    ] {
        assert!(!allowed(command), "{command}");
    }
    assert!(allowed("ls \"a && b\""));
}

#[test]
fn shell_wrappers_are_unwrapped() {
    assert!(allowed("\"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -Command 'cargo check'"));
    assert!(allowed("powershell.exe -NoProfile -c cargo check"));
    assert!(allowed("cmd /c cargo check"));
    assert!(allowed("bash -lc 'cargo check && ls'"));
    assert!(!allowed("bash -lc 'cargo check && rm x'"));
    assert!(!allowed("pwsh -c ls \"; rm x\""));
    assert!(!allowed("cmd /c \"ls 'x | del y'\""));
    assert!(!allowed("bash -c ls rm"));
    assert!(!allowed("pwsh -File ls"));
}

#[test]
fn suggested_rules_stay_narrow() {
    assert_eq!(suggested_rule("cargo check -p agent").as_deref(), Some("cargo check"));
    assert_eq!(suggested_rule("npm run build -- --watch").as_deref(), Some("npm run build"));
    assert_eq!(suggested_rule("bash -lc 'git status --short'").as_deref(), Some("git status"));
    assert_eq!(suggested_rule("tsc --noEmit").as_deref(), Some("tsc"));
    for command in ["rm x", "git push", "git reset --hard", "git -C x status", "cargo", "npm run", "python a.py", "C:\\tools\\curl.exe x", "ls && ls", "ls > a"] {
        assert_eq!(suggested_rule(command), None, "{command}");
    }
}

fn access(level: AccessLevel) -> SessionAccess {
    SessionAccess { level, allowed_commands: rules(&["cargo check"]), project_root: "F:/mirai".into(), hold_changes: false }
}

fn edit(paths: &[&str]) -> AccessRequest {
    AccessRequest { kind: RequestKind::Edit, command: None, paths: rules(paths) }
}

fn run(command: &str) -> AccessRequest {
    AccessRequest { kind: RequestKind::Command, command: Some(command.into()), paths: Vec::new() }
}

fn read() -> AccessRequest {
    AccessRequest { kind: RequestKind::Read, command: None, paths: Vec::new() }
}

#[test]
fn a_session_nobody_set_up_is_fully_allowed() {
    assert_eq!(judge(&SessionAccess::default(), &run("rm -rf x")), Verdict::Allow);
    assert_eq!(judge(&SessionAccess::default(), &edit(&[])), Verdict::Allow);
}

#[test]
fn read_only_changes_nothing() {
    let read_only = access(AccessLevel::ReadOnly);
    assert_eq!(judge(&read_only, &read()), Verdict::Allow);
    assert_eq!(judge(&read_only, &edit(&["F:/mirai/a.rs"])), Verdict::Deny);
    assert_eq!(judge(&read_only, &run("git diff && rg x")), Verdict::Allow);
    assert_eq!(judge(&read_only, &run("cargo check")), Verdict::Allow);
    assert_eq!(judge(&read_only, &run("git diff --output=a.txt")), Verdict::Deny);
    assert_eq!(judge(&read_only, &run("cargo build")), Verdict::Deny);
}

#[test]
fn ask_allows_only_reads_and_allowed_commands() {
    let ask = access(AccessLevel::Ask);
    assert_eq!(judge(&ask, &read()), Verdict::Allow);
    assert_eq!(judge(&ask, &run("cargo check")), Verdict::Allow);
    assert_eq!(judge(&ask, &run("git status")), Verdict::AskUser);
    assert_eq!(judge(&ask, &edit(&["F:/mirai/a.rs"])), Verdict::AskUser);
}

#[test]
fn edit_stays_inside_the_project() {
    let editing = access(AccessLevel::Edit);
    assert_eq!(judge(&editing, &edit(&["F:/mirai/src/a.rs", "F:/mirai/src/../b.rs"])), Verdict::Allow);
    for path in ["F:/mirai-other/a.rs", "F:/mirai/../x", "F:/mirai", "src/a.rs", "G:/mirai/a.rs"] {
        assert_eq!(judge(&editing, &edit(&[path])), Verdict::AskUser, "{path}");
    }
    assert_eq!(judge(&editing, &edit(&["F:/mirai/a.rs", "F:/x"])), Verdict::AskUser);
    assert_eq!(judge(&editing, &edit(&[])), Verdict::AskUser);
}

#[cfg(windows)]
#[test]
fn windows_paths_ignore_case_and_slash_direction() {
    let editing = access(AccessLevel::Edit);
    assert_eq!(judge(&editing, &edit(&["f:\\MIRAI\\a.rs"])), Verdict::Allow);
    assert_eq!(judge(&editing, &edit(&["F:\\mirai\\.. \\x"])), Verdict::AskUser);
}

#[test]
fn held_changes_reach_the_hub() {
    let held = SessionAccess { hold_changes: true, ..access(AccessLevel::Full) };
    assert_eq!(judge(&held, &edit(&[])), Verdict::AskUser);
    assert_eq!(judge(&held, &read()), Verdict::Allow);
    assert_eq!(held.codex_approval_policy(), "untrusted");
}

#[test]
fn only_a_mode_that_stopped_asking_is_switched() {
    let offered = ["default", "acceptEdits", "plan"];
    assert_eq!(asking_mode(AccessLevel::Ask, Some("acceptEdits"), offered.into_iter()), Some("default"));
    assert_eq!(asking_mode(AccessLevel::Ask, Some("plan"), offered.into_iter()), None);
    assert_eq!(asking_mode(AccessLevel::Full, Some("acceptEdits"), offered.into_iter()), None);
    assert_eq!(asking_mode(AccessLevel::Ask, Some("yolo"), ["yolo"].into_iter()), None);
}
