//! Fallback for commands without a filter: drop progress lines, collapse repeats and blank runs.

use regex::RegexSet;
use std::sync::LazyLock;

static PROGRESS_LINES: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
        r"^\s*\[[=#>\-\s.]*\]\s*\d{1,3}\s*%",
        r"\b\d{1,3}%\s*\|[^|]*\|",
        r"^\s*[#=>\-]{8,}\s*\d{0,3}\s*%?\s*$",
        r"^\s*[\\|/\-]\s*$",
        r"(?i)^\s*(receiving objects|resolving deltas|unpacking objects|counting objects|compressing objects|writing objects|enumerating objects)\b.*\d+%",
        r"(?i)\bETA\s+\d",
    ])
    .expect("valid progress patterns")
});

pub fn compress_generic(output: &str) -> String {
    let mut result: Vec<String> = Vec::new();
    let mut repeat_count = 0usize;
    let mut blank_run = 0usize;

    for raw_line in output.lines() {
        let line = raw_line.trim_end();
        if PROGRESS_LINES.is_match(line) {
            continue;
        }
        if line.is_empty() {
            close_repeat_group(&mut result, &mut repeat_count);
            blank_run += 1;
            if blank_run == 1 && !result.is_empty() {
                result.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        if repeats_previous(&result, line) {
            repeat_count += 1;
            continue;
        }
        close_repeat_group(&mut result, &mut repeat_count);
        result.push(line.to_string());
    }
    close_repeat_group(&mut result, &mut repeat_count);

    while result.last().is_some_and(|line| line.is_empty()) {
        result.pop();
    }
    result.join("\n")
}

fn repeats_previous(result: &[String], line: &str) -> bool {
    result.last().is_some_and(|previous| previous == line)
}

fn close_repeat_group(result: &mut [String], repeat_count: &mut usize) {
    if *repeat_count > 0 {
        if let Some(last) = result.last_mut() {
            last.push_str(&format!("  (x{})", *repeat_count + 1));
        }
        *repeat_count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn collapses_repeated_lines() {
        let output = "retrying\nretrying\nretrying\ndone\n";
        assert_eq!(compress_generic(output), "retrying  (x3)\ndone");
    }

    #[::core::prelude::v1::test]
    fn drops_progress_and_collapses_blank_runs() {
        let output = "start\n[=====>    ] 45%\n\n\n\nResolving deltas: 100% (3/3)\nend\n";
        assert_eq!(compress_generic(output), "start\n\nend");
    }

    #[::core::prelude::v1::test]
    fn drops_tqdm_bars() {
        let output = "epoch 1\n 50%|█████     | 5/10 [00:01<00:01]\nepoch 2";
        assert_eq!(compress_generic(output), "epoch 1\nepoch 2");
    }

    #[::core::prelude::v1::test]
    fn keeps_errors() {
        let output = "error: boom\nerror: boom\nat file.rs:3";
        assert_eq!(compress_generic(output), "error: boom  (x2)\nat file.rs:3");
    }
}
