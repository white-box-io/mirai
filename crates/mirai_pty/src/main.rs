//! mirai-pty: shows a console program that runs as another Windows user inside a Mirai terminal tab.
//! Used for Antigravity leaders: each Antigravity account is its own Windows user (own Google login).
//!
//! `mirai-pty outer <user> <cwd> <mcp-file|-> <program> [args…]` runs in Mirai's ConPTY as you. It starts
//! `mirai-pty inner` as <user> (hidden; password from `~/.agy-users/<user>.pass`), sends it keys and the
//! window size, and copies its screen back.
//! `mirai-pty inner <columns> <rows>` runs as <user>: it reads <cwd> <mcp-file|-> <program> [args…] as the first
//! message on stdin (the run-as-user start allows only 1024 characters of command line), merges the MCP file into
//! that user's Antigravity config, opens its own ConPTY and runs the program there.

mod frames;
mod mcp_config;
#[path = "../../agent/src/profile_folder.rs"]
#[allow(unused_unsafe)]
mod profile_folder;
mod quote;

#[cfg(windows)]
mod inner;
#[cfg(windows)]
mod outer;
#[cfg(windows)]
mod win;

const USAGE: &str = "usage: mirai-pty outer <user> <cwd> <mcp-file|-> <program> [args...]\n       mirai-pty inner <columns> <rows>   (then the launch message on stdin)";

#[cfg(windows)]
fn run(args: &[String]) -> Result<i32, String> {
    match args.first().map(String::as_str) {
        Some("outer") => outer::run(&args[1..]),
        Some("inner") => inner::run(&args[1..]),
        _ => Err(USAGE.to_string()),
    }
}

#[cfg(not(windows))]
fn run(_: &[String]) -> Result<i32, String> {
    Err("mirai-pty is Windows only".to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => std::process::exit(code),
        Err(message) => {
            eprintln!("mirai-pty: {message}");
            std::process::exit(2);
        }
    }
}
