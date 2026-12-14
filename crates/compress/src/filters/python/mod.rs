mod pytest;
mod ruff;

use super::{NativeFilter, native};

pub fn pick(program: &str) -> Option<NativeFilter> {
    match program {
        "pytest" => Some(native("pytest", pytest::filter)),
        "ruff" => Some(native("ruff", ruff::filter)),
        _ => None,
    }
}
