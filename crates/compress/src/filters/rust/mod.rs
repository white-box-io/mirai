mod cargo_build;
mod cargo_test;

use super::{NativeFilter, native};

pub fn pick(subcommand: Option<&str>) -> Option<NativeFilter> {
    match subcommand? {
        "test" | "t" => Some(native("cargo-test", cargo_test::filter)),
        "build" | "b" | "check" | "c" | "clippy" => Some(native("cargo-build", cargo_build::filter)),
        _ => None,
    }
}
