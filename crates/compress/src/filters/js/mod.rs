mod eslint;
mod npm_test;
mod tsc;

use super::{NativeFilter, native};
use crate::detect::CommandInfo;

const PACKAGE_MANAGERS: [&str; 4] = ["npm", "pnpm", "yarn", "bun"];

pub fn pick_tool(program: &str) -> Option<NativeFilter> {
    match program {
        "jest" | "vitest" => Some(native("js-test", npm_test::filter)),
        "tsc" => Some(native("tsc", tsc::filter)),
        "eslint" => Some(native("eslint", eslint::filter)),
        _ => None,
    }
}

pub fn is_package_manager(program: &str) -> bool {
    PACKAGE_MANAGERS.contains(&program)
}

/// `npm test`, `pnpm run lint`, `yarn tsc`: the script name decides the filter.
pub fn pick_package_script(info: &CommandInfo) -> Option<NativeFilter> {
    let first = info.subcommand()?;
    let script = match first {
        "run" | "run-script" => info.positional(1)?,
        other => other,
    };
    match script {
        "test" | "t" | "jest" | "vitest" => Some(native("js-test", npm_test::filter)),
        "tsc" | "typecheck" | "type-check" => Some(native("tsc", tsc::filter)),
        "eslint" | "lint" => Some(native("eslint", eslint::filter)),
        _ => None,
    }
}
