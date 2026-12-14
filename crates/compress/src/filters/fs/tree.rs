//! `tree`: folders that only add noise (node_modules, target, .git ...) are cut down to one line,
//! and the final "N directories, M files" count line is dropped. Ported from RTK `system/tree.rs`.

use super::noise::is_noise_dir;
use crate::detect::CommandInfo;

const BRANCH_MARKER: &str = "── ";
const INDENT_WIDTH: usize = 4;

pub fn filter(output: &str, command: &CommandInfo) -> Option<String> {
    if !output.contains(BRANCH_MARKER) {
        return None;
    }
    let show_all = command.has_flag('a', "all");
    let mut result: Vec<String> = Vec::new();
    let mut skipping_below: Option<usize> = None;
    let mut hidden_count = 0usize;

    for line in output.lines() {
        if is_count_line(line) {
            continue;
        }
        let depth = branch_depth(line);
        if let (Some(limit), Some(depth)) = (skipping_below, depth) {
            if depth > limit {
                hidden_count += 1;
                continue;
            }
            skipping_below = None;
            close_hidden_group(&mut result, &mut hidden_count);
        }
        if let Some(depth) = depth.filter(|_| !show_all)
            && is_noise_dir(entry_name(line))
        {
            skipping_below = Some(depth);
        }
        result.push(line.to_string());
    }
    close_hidden_group(&mut result, &mut hidden_count);

    while result.last().is_some_and(|line| line.trim().is_empty()) {
        result.pop();
    }
    Some(result.join("\n"))
}

fn close_hidden_group(result: &mut [String], hidden_count: &mut usize) {
    if *hidden_count > 0 {
        if let Some(last_folder) = result.iter_mut().rev().find(|line| line.contains(BRANCH_MARKER)) {
            last_folder.push_str(&format!(" [{} entries hidden]", *hidden_count));
        }
        *hidden_count = 0;
    }
}

fn is_count_line(line: &str) -> bool {
    line.contains("director") && line.contains("file") && !line.contains(BRANCH_MARKER)
}

/// The nesting level of a tree line, or `None` for the root line.
fn branch_depth(line: &str) -> Option<usize> {
    let marker_at = line.find(BRANCH_MARKER)?;
    let prefix_chars = line[..marker_at].chars().count();
    Some(prefix_chars.saturating_sub(1) / INDENT_WIDTH)
}

fn entry_name(line: &str) -> &str {
    let after_marker = line.split_once(BRANCH_MARKER).map(|(_, name)| name).unwrap_or(line);
    after_marker.split(" -> ").next().unwrap_or(after_marker).trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::parse_command;

    const TREE: &str = ".\n├── Cargo.toml\n├── node_modules\n│   ├── left-pad\n│   │   └── index.js\n│   └── react\n└── src\n    └── main.rs\n\n3 directories, 4 files\n";

    #[::core::prelude::v1::test]
    fn noise_folders_are_collapsed() {
        let text = filter(TREE, &parse_command("tree")).unwrap();
        assert_eq!(
            text,
            ".\n├── Cargo.toml\n├── node_modules [3 entries hidden]\n└── src\n    └── main.rs"
        );
    }

    #[::core::prelude::v1::test]
    fn show_all_keeps_everything_but_the_count() {
        let text = filter(TREE, &parse_command("tree -a")).unwrap();
        assert!(text.contains("left-pad"));
        assert!(!text.contains("3 directories"));
    }

    #[::core::prelude::v1::test]
    fn not_tree_output() {
        assert!(filter("hello", &parse_command("tree")).is_none());
    }
}
