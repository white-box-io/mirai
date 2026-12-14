//! Command-specific filters. Each filter is `fn(output, command) -> Option<String>`;
//! `None` means "not my kind of output", and the caller falls back to rules or the generic filter.

mod fs;
mod git;
mod js;
mod php;
mod python;
mod rust;

use crate::detect::CommandInfo;

pub type FilterFn = fn(&str, &CommandInfo) -> Option<String>;

#[derive(Clone, Copy)]
pub struct NativeFilter {
    pub name: &'static str,
    pub run: FilterFn,
}

pub(crate) fn native(name: &'static str, run: FilterFn) -> NativeFilter {
    NativeFilter { name, run }
}

pub fn pick(command: &CommandInfo) -> Option<NativeFilter> {
    let program = command.program.as_str();
    match program {
        "git" => git::pick(command.subcommand()),
        "cargo" => rust::pick(command.subcommand()),
        _ if js::is_package_manager(program) => js::pick_package_script(command),
        _ => js::pick_tool(program)
            .or_else(|| python::pick(program))
            .or_else(|| fs::pick(program))
            .or_else(|| php::pick(program)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::parse_command;

    fn picked(command: &str) -> Option<&'static str> {
        pick(&parse_command(command)).map(|filter| filter.name)
    }

    #[::core::prelude::v1::test]
    fn picks_by_program_and_subcommand() {
        assert_eq!(picked("git status"), Some("git-status"));
        assert_eq!(picked("cd x && git -C y diff HEAD~1"), Some("git-diff"));
        assert_eq!(picked("cargo +nightly test -p core"), Some("cargo-test"));
        assert_eq!(picked("cargo clippy --all-targets"), Some("cargo-build"));
        assert_eq!(picked("npm test"), Some("js-test"));
        assert_eq!(picked("pnpm run lint"), Some("eslint"));
        assert_eq!(picked("npx tsc --noEmit"), Some("tsc"));
        assert_eq!(picked("python -m pytest -x"), Some("pytest"));
        assert_eq!(picked("rg -n foo src"), Some("grep"));
        assert_eq!(picked("php vendor/bin/phpunit"), Some("phpunit"));
    }

    #[::core::prelude::v1::test]
    fn unknown_commands_have_no_native_filter() {
        assert_eq!(picked("make all"), None);
        assert_eq!(picked("cargo fmt"), None);
        assert_eq!(picked("cargo test | tail"), None);
        assert_eq!(picked("npm install"), None);
    }
}
