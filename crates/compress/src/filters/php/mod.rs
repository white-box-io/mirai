mod phpunit;

use super::{NativeFilter, native};

pub fn pick(program: &str) -> Option<NativeFilter> {
    match program {
        "phpunit" | "paratest" => Some(native("phpunit", phpunit::filter)),
        _ => None,
    }
}
