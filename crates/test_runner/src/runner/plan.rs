//! Builds the child command(s) for a run target.

use std::path::{Path, PathBuf};

use crate::discovery::{js, php, rust, temp_file_path};
use crate::discovery::js::JsRunner;
use crate::model::RunTarget;
use crate::parsers::ParserKind;

pub(crate) struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
    pub parser: ParserKind,
    pub junit: Option<PathBuf>,
    pub below_normal: bool,
    pub rust_targets: rust::TargetMap,
}

pub(crate) fn plan(root: &Path, target: &RunTarget) -> Result<Vec<CommandSpec>, String> {
    match target {
        RunTarget::All => plan_all(root),
        RunTarget::File(file) => plan_file(root, &normalize_target_path(file)),
        RunTarget::Test(id) => plan_test(root, id),
    }
}

fn normalize_target_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches("./").to_string()
}

fn plan_all(root: &Path) -> Result<Vec<CommandSpec>, String> {
    let mut specs = Vec::new();
    let mut errors = Vec::new();
    if rust::present(root) {
        specs.push(rust_spec(root, vec!["test".into(), "--workspace".into()]));
    }
    if php::present(root) {
        match plan_php(root, Vec::new()) {
            Ok(spec) => specs.push(spec),
            Err(error) => errors.push(error),
        }
    }
    if let Some(runner) = js::detect_runner(root) {
        specs.push(js_spec(root, runner, base_js_args(runner, JsTarget::All)));
    }
    if specs.is_empty() {
        if errors.is_empty() {
            Err("no test tool detected in project".to_string())
        } else {
            Err(errors.join("; "))
        }
    } else {
        Ok(specs)
    }
}

fn plan_file(root: &Path, rel: &str) -> Result<Vec<CommandSpec>, String> {
    let extension = Path::new(rel)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "rs" => Ok(vec![rust_spec(root, rust_file_args(rel))]),
        "php" => plan_php(root, vec![rel.to_string()]).map(|spec| vec![spec]),
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" => {
            let runner = js::detect_runner(root)
                .ok_or_else(|| "vitest or jest not found in package.json".to_string())?;
            let args = base_js_args(runner, JsTarget::File(rel));
            Ok(vec![js_spec(root, runner, args)])
        }
        _ => Err(format!("unsupported test file: {rel}")),
    }
}

fn plan_test(root: &Path, id: &str) -> Result<Vec<CommandSpec>, String> {
    if let Some(rest) = id.strip_prefix("rust-suite:") {
        let parts: Vec<&str> = rest.splitn(4, ':').collect();
        if parts.len() == 1 {
            let package = parts[0];
            if package.is_empty() {
                return Err("invalid Rust suite id".to_string());
            }
            return Ok(vec![rust_spec(
                root,
                vec!["test".to_string(), "-p".to_string(), package.to_string()],
            )]);
        }
        if parts.len() == 4 {
            let (package, kind, target_name, module_path) = (parts[0], parts[1], parts[2], parts[3]);
            if package.is_empty() || kind.is_empty() || target_name.is_empty() {
                return Err("invalid Rust suite id".to_string());
            }
            let mut args = vec!["test".to_string(), "-p".to_string(), package.to_string()];
            push_rust_target_flag(&mut args, kind, target_name)?;
            if !module_path.is_empty() {
                args.push("--".to_string());
                args.push(module_path.to_string());
            }
            return Ok(vec![rust_spec(root, args)]);
        }
        return Err("invalid Rust suite id".to_string());
    }
    if let Some(rest) = id.strip_prefix("rust:") {
        let parts: Vec<&str> = rest.splitn(4, ':').collect();
        if parts.len() != 4 || parts.iter().any(|part| part.is_empty()) {
            return Err("invalid Rust test id".to_string());
        }
        let (package, kind, target_name, test_path) = (parts[0], parts[1], parts[2], parts[3]);
        let mut args = vec!["test".to_string(), "-p".to_string(), package.to_string()];
        push_rust_target_flag(&mut args, kind, target_name)?;
        args.push("--".to_string());
        args.push("--exact".to_string());
        args.push(test_path.to_string());
        return Ok(vec![rust_spec(root, args)]);
    }
    if let Some(rest) = id.strip_prefix("php:") {
        let mut parts = rest.splitn(3, "::");
        let file = parts.next().unwrap_or("");
        let class = parts.next();
        let name = parts.next();
        let Some(name) = name.filter(|value| !value.is_empty()) else {
            return Err("invalid PHP test id".to_string());
        };
        let class = class.unwrap_or("");
        let short_class = class.rsplit('\\').next().unwrap_or(class);
        let filter = if short_class.is_empty() {
            name.to_string()
        } else {
            format!("{short_class}::{name}")
        };
        let mut extra = vec!["--filter".to_string(), filter];
        if !file.is_empty() {
            extra.push(file.to_string());
        }
        return plan_php(root, extra).map(|spec| vec![spec]);
    }
    if id.starts_with("js:") {
        let Some((file, ancestors, title)) = split_js_id(id) else {
            return Err("invalid JS test id".to_string());
        };
        let runner = js::detect_runner(root)
            .ok_or_else(|| "vitest or jest not found in package.json".to_string())?;
        let full_name = if ancestors.is_empty() {
            title.to_string()
        } else {
            format!("{} {}", ancestors.replace(" > ", " "), title)
        };
        let pattern = format!("^{}$", regex_escape(&full_name));
        let target = JsTarget::Test {
            file: &file,
            pattern: &pattern,
        };
        let args = base_js_args(runner, target);
        return Ok(vec![js_spec(root, runner, args)]);
    }
    Err(format!("unsupported test id: {id}"))
}

fn rust_spec(root: &Path, args: Vec<String>) -> CommandSpec {
    CommandSpec {
        program: "cargo".to_string(),
        args,
        envs: vec![
            ("CARGO_TERM_COLOR".to_string(), "never".to_string()),
            ("NO_COLOR".to_string(), "1".to_string()),
            ("RUST_BACKTRACE".to_string(), "0".to_string()),
            ("CARGO_BUILD_JOBS".to_string(), "2".to_string()),
        ],
        parser: ParserKind::Libtest,
        junit: None,
        below_normal: true,
        rust_targets: rust::load_target_map(root),
    }
}

fn push_rust_target_flag(args: &mut Vec<String>, kind: &str, target_name: &str) -> Result<(), String> {
    match kind {
        "lib" => args.push("--lib".to_string()),
        "bin" => {
            args.push("--bin".to_string());
            args.push(target_name.to_string());
        }
        "test" => {
            args.push("--test".to_string());
            args.push(target_name.to_string());
        }
        "bench" => {
            args.push("--bench".to_string());
            args.push(target_name.to_string());
        }
        "example" => {
            args.push("--example".to_string());
            args.push(target_name.to_string());
        }
        "doc" => args.push("--doc".to_string()),
        _ => return Err(format!("unsupported Rust target kind: {kind}")),
    }
    Ok(())
}

fn rust_file_args(rel: &str) -> Vec<String> {
    let rel = rel.trim_start_matches("./");
    if let Some((before, tail)) = rel.split_once("/tests/") {
        let mut args = vec!["test".to_string()];
        if let Some(package) = before.rsplit('/').next().filter(|name| !name.is_empty()) {
            args.push("-p".to_string());
            args.push(package.to_string());
        }
        args.push("--test".to_string());
        args.push(file_stem(tail));
        return args;
    }
    if let Some(tail) = rel.strip_prefix("tests/") {
        return vec!["test".to_string(), "--test".to_string(), file_stem(tail)];
    }
    let (package, src_tail) = if let Some((before, tail)) = rel.split_once("/src/") {
        (before.rsplit('/').next().filter(|name| !name.is_empty()), tail)
    } else if let Some(tail) = rel.strip_prefix("src/") {
        (None, tail)
    } else {
        (None, rel)
    };
    let mut args = vec!["test".to_string()];
    match package {
        Some(package) => {
            args.push("-p".to_string());
            args.push(package.to_string());
        }
        None => args.push("--workspace".to_string()),
    }
    if let Some(filter) = module_filter(src_tail) {
        args.push("--".to_string());
        args.push(filter);
    }
    args
}

fn file_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn module_filter(src_tail: &str) -> Option<String> {
    let tail = src_tail.trim_end_matches(".rs");
    if tail == "lib" || tail == "main" || tail == "mod" {
        return None;
    }
    let tail = tail
        .strip_suffix("/mod")
        .or_else(|| tail.strip_suffix("/lib"))
        .or_else(|| tail.strip_suffix("/main"))
        .unwrap_or(tail);
    if tail.is_empty() {
        None
    } else {
        Some(tail.replace('/', "::"))
    }
}

fn plan_php(root: &Path, extra_args: Vec<String>) -> Result<CommandSpec, String> {
    let (program, mut args) =
        php::phpunit_command(root).ok_or_else(|| "PHPUnit not found at vendor/bin/phpunit".to_string())?;
    let junit = temp_file_path("phpunit-junit");
    args.push("--log-junit".to_string());
    args.push(junit.to_string_lossy().into_owned());
    args.extend(extra_args);
    Ok(CommandSpec {
        program,
        args,
        envs: vec![("NO_COLOR".to_string(), "1".to_string())],
        parser: ParserKind::PhpUnitJunit,
        junit: Some(junit),
        below_normal: false,
        rust_targets: rust::TargetMap::default(),
    })
}

enum JsTarget<'a> {
    All,
    File(&'a str),
    Test { file: &'a str, pattern: &'a str },
}

fn base_js_args(runner: JsRunner, target: JsTarget<'_>) -> Vec<String> {
    let mut args = match runner {
        JsRunner::Vitest => vec!["run".to_string(), "--reporter=json".to_string()],
        JsRunner::Jest => vec!["--json".to_string()],
    };
    match (runner, target) {
        (_, JsTarget::All) => {}
        (JsRunner::Vitest, JsTarget::File(file)) => args.push(file.to_string()),
        (JsRunner::Jest, JsTarget::File(file)) => {
            args.push("--runTestsByPath".to_string());
            args.push(file.to_string());
        }
        (JsRunner::Vitest, JsTarget::Test { file, pattern }) => {
            args.push(file.to_string());
            args.push("-t".to_string());
            args.push(pattern.to_string());
        }
        (JsRunner::Jest, JsTarget::Test { file, pattern }) => {
            args.push("--runTestsByPath".to_string());
            args.push(file.to_string());
            args.push("-t".to_string());
            args.push(pattern.to_string());
        }
    }
    args
}

fn js_spec(root: &Path, runner: JsRunner, runner_args: Vec<String>) -> CommandSpec {
    let name = runner.binary_name();
    let bin_dir = root.join("node_modules").join(".bin");
    let local = find_js_binary(&bin_dir, name);
    let (program, mut args) = match local {
        Some(path) => (path.to_string_lossy().into_owned(), Vec::new()),
        None => (
            npx_program(),
            vec!["--no-install".to_string(), name.to_string()],
        ),
    };
    args.extend(runner_args);
    CommandSpec {
        program,
        args,
        envs: vec![
            ("CI".to_string(), "1".to_string()),
            ("NO_COLOR".to_string(), "1".to_string()),
            ("FORCE_COLOR".to_string(), "0".to_string()),
        ],
        parser: match runner {
            JsRunner::Vitest => ParserKind::VitestJson,
            JsRunner::Jest => ParserKind::JestJson,
        },
        junit: None,
        below_normal: false,
        rust_targets: rust::TargetMap::default(),
    }
}

fn find_js_binary(bin_dir: &Path, name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        for candidate in [format!("{name}.cmd"), format!("{name}.exe"), name.to_string()] {
            let path = bin_dir.join(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let path = bin_dir.join(name);
        if path.is_file() { Some(path) } else { None }
    }
}

fn npx_program() -> String {
    if cfg!(windows) {
        "npx.cmd".to_string()
    } else {
        "npx".to_string()
    }
}

fn split_js_id(id: &str) -> Option<(String, String, String)> {
    let rest = id.strip_prefix("js:")?;
    let mut parts = rest.splitn(3, "::");
    let file = parts.next()?;
    let ancestors = parts.next()?;
    let title = parts.next()?;
    if file.is_empty() || title.is_empty() {
        return None;
    }
    Some((file.to_string(), ancestors.to_string(), title.to_string()))
}

fn regex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' | '\\'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_file_args_pick_package_and_filter() {
        assert_eq!(
            rust_file_args("crates/test_runner/src/parser/lib.rs"),
            vec!["test", "-p", "test_runner", "--", "parser"]
        );
        assert_eq!(
            rust_file_args("crates/test_runner/src/discovery/rust.rs"),
            vec!["test", "-p", "test_runner", "--", "discovery::rust"]
        );
        assert_eq!(
            rust_file_args("crates/terminal/src/lib.rs"),
            vec!["test", "-p", "terminal"]
        );
        assert_eq!(
            rust_file_args("crates/terminal/tests/pty.rs"),
            vec!["test", "-p", "terminal", "--test", "pty"]
        );
    }

    #[test]
    fn rust_target_flags() {
        let mut args = vec!["test".to_string(), "-p".to_string(), "a".to_string()];
        push_rust_target_flag(&mut args, "lib", "a").unwrap();
        push_rust_target_flag(&mut args, "bin", "tool").unwrap();
        push_rust_target_flag(&mut args, "test", "pty").unwrap();
        assert_eq!(
            args,
            vec!["test", "-p", "a", "--lib", "--bin", "tool", "--test", "pty"]
        );
        assert!(push_rust_target_flag(&mut args, "weird", "x").is_err());
    }

    #[test]
    fn splits_js_id() {
        let (file, ancestors, title) = split_js_id("js:src/a.test.js::math > deep::adds").unwrap();
        assert_eq!(file, "src/a.test.js");
        assert_eq!(ancestors, "math > deep");
        assert_eq!(title, "adds");
        assert_eq!(regex_escape("a.b (c)"), "a\\.b \\(c\\)");
    }
}
