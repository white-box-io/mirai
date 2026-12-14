//! `git push`, `pull`, `fetch`, `clone` and `commit`: drop transfer progress and file-mode noise,
//! keep ref updates, server messages (PR links, rejections), hook output and the commit summary.

use crate::detect::CommandInfo;
use regex::RegexSet;
use std::sync::LazyLock;

static NOISE_LINES: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
        r"^(remote: )?(Enumerating|Counting|Compressing|Writing|Receiving|Resolving|Unpacking) (objects|deltas)",
        r"^remote: (Total|Resolving deltas|Counting objects|Compressing objects)",
        r"^Total \d+ \(delta \d+\)",
        r"^Delta compression using up to \d+ threads",
        r"^Cloning into ",
        r"^ (create|delete) mode \d+ ",
        r"^ mode change \d+ => \d+ ",
        r"^remote:\s*$",
    ])
    .expect("valid git noise patterns")
});

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let kept: Vec<&str> = output
        .lines()
        .filter(|line| !NOISE_LINES.is_match(line.trim_end()))
        .collect();
    if kept.len() == output.lines().count() {
        return None;
    }
    if kept.is_empty() {
        return Some("ok".to_string());
    }
    Some(kept.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn push_keeps_ref_update_and_remote_message() {
        let output = "Enumerating objects: 5, done.\nCounting objects: 100% (5/5), done.\nDelta compression using up to 8 threads\nCompressing objects: 100% (3/3), done.\nWriting objects: 100% (3/3), 300 bytes | 300.00 KiB/s, done.\nTotal 3 (delta 2), reused 0 (delta 0), pack-reused 0\nremote: Resolving deltas: 100% (2/2), completed with 2 local objects.\nremote: \nremote: Create a pull request for 'dev' on GitHub by visiting:\nremote:      https://github.com/o/r/pull/new/dev\nTo github.com:o/r.git\n   abc1234..def5678  dev -> dev\n";
        let text = filter(output, &CommandInfo::default()).unwrap();
        assert_eq!(
            text,
            "remote: Create a pull request for 'dev' on GitHub by visiting:\nremote:      https://github.com/o/r/pull/new/dev\nTo github.com:o/r.git\n   abc1234..def5678  dev -> dev"
        );
    }

    #[::core::prelude::v1::test]
    fn rejected_push_is_kept() {
        let output = "To github.com:o/r.git\n ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs to 'github.com:o/r.git'\n";
        assert!(filter(output, &CommandInfo::default()).is_none());
    }

    #[::core::prelude::v1::test]
    fn commit_drops_mode_lines() {
        let output = "[main abc1234] Add files\n 3 files changed, 10 insertions(+)\n create mode 100644 a.rs\n create mode 100644 b.rs\n";
        assert_eq!(
            filter(output, &CommandInfo::default()).unwrap(),
            "[main abc1234] Add files\n 3 files changed, 10 insertions(+)"
        );
    }
}
