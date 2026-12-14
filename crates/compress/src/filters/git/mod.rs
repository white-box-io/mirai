mod diff;
mod hunk;
mod log;
mod push_commit;
mod status;

use super::{NativeFilter, native};

pub fn pick(subcommand: Option<&str>) -> Option<NativeFilter> {
    match subcommand? {
        "status" => Some(native("git-status", status::filter)),
        "diff" | "show" => Some(native("git-diff", diff::filter)),
        "log" => Some(native("git-log", log::filter)),
        "push" | "pull" | "fetch" | "clone" | "commit" => Some(native("git-transfer", push_commit::filter)),
        _ => None,
    }
}
