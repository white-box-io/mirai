mod grep;
mod ls;
mod noise;
mod tree;

use super::{NativeFilter, native};

pub fn pick(program: &str) -> Option<NativeFilter> {
    match program {
        "ls" => Some(native("ls", ls::filter)),
        "tree" => Some(native("tree", tree::filter)),
        "grep" | "egrep" | "fgrep" | "rg" => Some(native("grep", grep::filter)),
        _ => None,
    }
}
