//! Finding the JavaScript runtime the host runs on: an explicit path (a setting), Mirai's own downloaded copy, the
//! one next to mirai.exe, then PATH. Mirai uses the PC's Node and downloads its own only when that is missing or too
//! old (WhiteBox, 2026-12-17); the download itself is not here yet.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Runtime;

/// The oldest Node the host runs on: 22.10 resolves require() of ESM-only packages through "module-sync".
pub const MIN_NODE_VERSION: (u32, u32, u32) = (22, 10, 0);
/// The oldest Bun the host runs on: `--conditions=module-sync` needs it.
pub const MIN_BUN_VERSION: (u32, u32, u32) = (1, 4, 5);

impl Runtime {
    pub fn min_version(self) -> (u32, u32, u32) {
        match self {
            Runtime::Node => MIN_NODE_VERSION,
            Runtime::Bun => MIN_BUN_VERSION,
        }
    }
}

/// A runtime that passed the version check.
#[derive(Debug, Clone)]
pub struct FoundRuntime {
    pub runtime: Runtime,
    pub executable: PathBuf,
    pub version: (u32, u32, u32),
}

/// Where to look, first match wins.
#[derive(Debug, Default, Clone)]
pub struct Search {
    /// A path the user set.
    pub explicit: Option<PathBuf>,
    /// Mirai's data folder; a downloaded runtime lives in `<data>/runtime/<name>/`.
    pub data_dir: Option<PathBuf>,
}

/// The first runtime that runs and is new enough, or why none is.
pub fn find(runtime: Runtime, search: &Search) -> Result<FoundRuntime, String> {
    let mut tried = Vec::new();
    for candidate in candidates(runtime, search) {
        match check(runtime, &candidate) {
            Ok(version) => return Ok(FoundRuntime { runtime, executable: candidate, version }),
            Err(error) => tried.push(error),
        }
    }
    let (major, minor, patch) = runtime.min_version();
    Err(format!("the extension host needs {} {major}.{minor}.{patch} or newer: {}", runtime.name(), tried.join("; ")))
}

fn candidates(runtime: Runtime, search: &Search) -> Vec<PathBuf> {
    let file = format!("{}{}", runtime.name(), std::env::consts::EXE_SUFFIX);
    let mut candidates = Vec::new();
    candidates.extend(search.explicit.clone());
    if let Some(data) = &search.data_dir {
        candidates.push(data.join("runtime").join(runtime.name()).join(&file));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join(&file));
    }
    candidates.retain(|path| path.is_file());
    // Last: whatever PATH resolves, by name.
    candidates.push(PathBuf::from(runtime.name()));
    candidates
}

/// The version `exe --version` reports when it is at least the minimum.
pub fn check(runtime: Runtime, exe: &Path) -> Result<(u32, u32, u32), String> {
    let mut command = Command::new(exe);
    command.arg("--version").stdin(std::process::Stdio::null());
    crate::hide_console(&mut command);
    let output = command.output().map_err(|error| format!("{} does not run ({error})", exe.display()))?;
    if !output.status.success() {
        return Err(format!("`{} --version` failed", exe.display()));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = parse_version(&text).ok_or_else(|| format!("{} printed no version", exe.display()))?;
    if version < runtime.min_version() {
        let (major, minor, patch) = version;
        return Err(format!("{} is {major}.{minor}.{patch}", exe.display()));
    }
    Ok(version)
}

/// The version in `node --version` ("v22.10.0") or `bun --version` ("1.4.5") output; a suffix after it is ignored.
pub fn parse_version(output: &str) -> Option<(u32, u32, u32)> {
    let start = output.find(|c: char| c.is_ascii_digit())?;
    let number: String = output[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut numbers = number.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    Some((numbers.next()?, numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_node_and_bun_versions() {
        assert_eq!(parse_version("v22.10.0\n"), Some((22, 10, 0)));
        assert_eq!(parse_version("v26.1.2"), Some((26, 1, 2)));
        assert_eq!(parse_version("1.4.5-canary.20240101"), Some((1, 4, 5)));
        assert_eq!(parse_version("no version"), None);
    }

    #[test]
    fn old_node_is_below_the_minimum() {
        assert!(parse_version("v22.9.0").unwrap() < MIN_NODE_VERSION);
        assert!(parse_version("v20.18.1").unwrap() < MIN_NODE_VERSION);
        assert!(parse_version("v22.10.0").unwrap() >= MIN_NODE_VERSION);
    }

    #[test]
    fn a_missing_runtime_says_what_it_needs() {
        let search = Search { explicit: Some(PathBuf::from("node-that-does-not-exist-42.exe")), data_dir: None };
        // The explicit path is not a file, so only PATH is tried; on a PC with Node the search succeeds.
        match find(Runtime::Node, &search) {
            Ok(found) => assert!(found.version >= MIN_NODE_VERSION),
            Err(error) => assert!(error.contains("22.10.0"), "{error}"),
        }
    }
}
