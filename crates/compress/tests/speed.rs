//! A 1 MB command output must compress in under 50 ms (release build). Debug builds only check the result.

use std::time::{Duration, Instant};

const ONE_MEGABYTE: usize = 1024 * 1024;
const LIMIT: Duration = Duration::from_millis(50);
const COLD_LIMIT: Duration = Duration::from_millis(250);

fn repeat_until_one_megabyte(chunk: &str) -> String {
    chunk.repeat(ONE_MEGABYTE / chunk.len() + 1)
}

fn cargo_build_output() -> String {
    let chunk = "   Compiling some-crate v0.12.3 (/home/me/.cargo/registry/src/index.crates.io-6f17d22bba15001f/some-crate-0.12.3)\nwarning: unused variable: `value`\n --> src/lib.rs:10:9\n  |\n10 |     let value = 1;\n  |         ^^^^^ help: if this is intentional, prefix it with an underscore: `_value`\n  |\n  = note: `#[warn(unused_variables)]` on by default\n\n";
    repeat_until_one_megabyte(chunk) + "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 41.20s\n"
}

fn cargo_test_output() -> String {
    let chunk = "test module::submodule::tests::a_reasonably_long_test_name_number_one ... ok\ntest module::submodule::tests::a_reasonably_long_test_name_number_two ... ok\n";
    let tests = repeat_until_one_megabyte(chunk);
    format!("running 20000 tests\n{tests}\ntest result: ok. 20000 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.21s\n")
}

fn git_diff_output() -> String {
    let chunk = "diff --git a/src/file.rs b/src/file.rs\nindex 1111111..2222222 100644\n--- a/src/file.rs\n+++ b/src/file.rs\n@@ -1,6 +1,6 @@ fn example() {\n     let kept = 1;\n-    let old = 2;\n+    let new = 3;\n     let also_kept = 4;\n     let more = 5;\n     let end = 6;\n";
    repeat_until_one_megabyte(chunk)
}

fn git_log_output() -> String {
    let chunk = "commit 0123456789abcdef0123456789abcdef01234567\nAuthor: Ann Lee <ann@example.com>\nDate:   Mon Dec 1 10:00:00 2026 +0100\n\n    Fix the parser for empty input\n\n    It used to crash when the file had no lines.\n\n";
    repeat_until_one_megabyte(chunk)
}

fn unknown_tool_output() -> String {
    let chunk = "\x1b[32mprocessing item\x1b[0m 100% |########| done\nprocessing item\nprocessing item\n";
    repeat_until_one_megabyte(chunk)
}

fn make_output() -> String {
    let chunk = "make[2]: Entering directory '/build/sub'\ngcc -O2 -c file.c -o file.o\nmake[2]: Leaving directory '/build/sub'\n";
    repeat_until_one_megabyte(chunk)
}

fn assert_fast_and_shorter(command: &str, output: &str, expected_filter: &str, max_percent: usize) {
    let started = Instant::now();
    let result = compress::compress(command, output, Some(0));
    let elapsed = started.elapsed();
    eprintln!("{command}: {} -> {} bytes in {elapsed:?}", output.len(), result.text.len());

    assert_eq!(result.filter, expected_filter, "filter for `{command}`");
    assert!(result.text.len() < output.len() * max_percent / 100, "`{command}` only shrank to {} bytes", result.text.len());
    if !cfg!(debug_assertions) {
        assert!(elapsed < LIMIT, "`{command}` took {elapsed:?} for {} bytes", output.len());
    }
}

#[::core::prelude::v1::test]
fn one_megabyte_outputs_compress_quickly() {
    let make_text = make_output();
    let cold_start = Instant::now();
    let first = compress::compress("make all", &make_text, Some(0));
    let cold_elapsed = cold_start.elapsed();
    eprintln!("first call (loads rules): {cold_elapsed:?}");
    assert_eq!(first.filter, "make");
    if !cfg!(debug_assertions) {
        assert!(cold_elapsed < COLD_LIMIT, "first call (loads the TOML rules) took {cold_elapsed:?}");
    }

    assert_fast_and_shorter("cargo build", &cargo_build_output(), "cargo-build", 50);
    assert_fast_and_shorter("cargo test", &cargo_test_output(), "cargo-test", 50);
    assert_fast_and_shorter("git diff", &git_diff_output(), "git-diff", 50);
    assert_fast_and_shorter("git log", &git_log_output(), "git-log", 70);
    assert_fast_and_shorter("./run-tool.sh", &unknown_tool_output(), "generic", 50);
    assert_fast_and_shorter("make all", &make_text, "make", 50);
}
