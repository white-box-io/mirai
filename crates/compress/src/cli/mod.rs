//! The `mirai-compress` program: run a command with shorter output, or rewrite a Claude Code Bash call to do so.

mod decide;
pub mod gain;
pub mod gain_log;
mod hook;
mod inbox_hook;
mod quote;
mod run;

const USAGE: &str = "usage: mirai-compress run -- <command...>\n       mirai-compress hook claude\n       mirai-compress inbox-hook\n       mirai-compress gain";

/// Returns the process exit code.
pub fn main(arguments: &[String]) -> i32 {
    match arguments.first().map(String::as_str) {
        Some("run") => run::run(strip_separator(&arguments[1..])),
        Some("gain") => gain::gain(),
        Some("hook") if arguments.get(1).map(String::as_str) == Some("claude") => hook::claude_hook(),
        Some("inbox-hook") => inbox_hook::inbox_hook(),
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}

fn strip_separator(arguments: &[String]) -> &[String] {
    match arguments.first().map(String::as_str) {
        Some("--") => &arguments[1..],
        _ => arguments,
    }
}
