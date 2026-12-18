//! Cargo metadata and `Running ...` line resolution for Rust targets.

use std::path::Path;

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RustTarget {
    pub package: String,
    pub kind: String,
    pub name: String,
}

pub(crate) fn test_id(target: &RustTarget, test_path: &str) -> String {
    format!("rust:{}:{}:{}:{}", target.package, target.kind, target.name, test_path)
}

#[derive(Clone, Debug)]
struct TargetEntry {
    target: RustTarget,
    artifact_name: String,
    src_rel: String,
}

/// Resolves cargo `Running ...` / `Doc-tests ...` lines to package and target.
#[derive(Clone, Debug, Default)]
pub(crate) struct TargetMap {
    entries: Vec<TargetEntry>,
    packages: Vec<String>,
}

impl TargetMap {
    pub(crate) fn from_metadata(metadata: &Value) -> Self {
        let mut entries = Vec::new();
        let mut packages = Vec::new();
        let Some(pkg_list) = metadata.get("packages").and_then(Value::as_array) else {
            return Self::default();
        };
        for pkg in pkg_list {
            let Some(package) = pkg.get("name").and_then(Value::as_str) else { continue };
            packages.push(package.to_string());
            let manifest_dir = pkg
                .get("manifest_path")
                .and_then(Value::as_str)
                .and_then(|path| Path::new(path).parent())
                .map(|dir| normalize_text(&dir.to_string_lossy()))
                .unwrap_or_default();
            let Some(targets) = pkg.get("targets").and_then(Value::as_array) else { continue };
            for target in targets {
                let Some(name) = target.get("name").and_then(Value::as_str) else { continue };
                let Some(raw_kinds) = target.get("kind").and_then(Value::as_array) else { continue };
                let kinds: Vec<&str> = raw_kinds.iter().filter_map(Value::as_str).collect();
                let Some(kind) = normalize_target_kind(&kinds) else { continue };
                let src_abs = target.get("src_path").and_then(Value::as_str).unwrap_or("");
                let src_norm = normalize_text(src_abs);
                let prefix = if manifest_dir.is_empty() {
                    String::new()
                } else {
                    format!("{manifest_dir}/")
                };
                let src_rel = src_norm.strip_prefix(&prefix).unwrap_or(&src_norm).to_string();
                entries.push(TargetEntry {
                    target: RustTarget {
                        package: package.to_string(),
                        kind: kind.to_string(),
                        name: name.to_string(),
                    },
                    artifact_name: name.replace('-', "_").to_ascii_lowercase(),
                    src_rel,
                });
            }
        }
        Self { entries, packages }
    }

    pub(crate) fn resolve_line(&self, line: &str) -> Option<RustTarget> {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("Doc-tests ") {
            let package = rest.trim();
            if package.is_empty() {
                return None;
            }
            let matched = self
                .packages
                .iter()
                .find(|name| name.as_str() == package)
                .or_else(|| self.packages.iter().find(|name| name.eq_ignore_ascii_case(package)))
                .cloned()
                .unwrap_or_else(|| package.to_string());
            return Some(RustTarget {
                package: matched,
                kind: "doc".to_string(),
                name: "doc".to_string(),
            });
        }
        let rest = trimmed.strip_prefix("Running ")?;
        let open = rest.rfind(" (")?;
        if !rest.ends_with(')') {
            return None;
        }
        let head = rest[..open].trim();
        let (label, src_path_raw) = if let Some(path) = head.strip_prefix("unittests ") {
            ("unittests", path.trim())
        } else if head.starts_with("tests\\") || head.starts_with("tests/") {
            ("tests", head)
        } else if head.starts_with("benches\\") || head.starts_with("benches/") {
            ("benches", head)
        } else if head.starts_with("examples\\") || head.starts_with("examples/") {
            ("examples", head)
        } else {
            let (label, path) = head.split_once(' ')?;
            (label.trim(), path.trim())
        };
        let fallback_kind = label_kind(label)?;
        let src_path = normalize_text(src_path_raw);
        let binary_path = rest[open + 2..rest.len() - 1].trim();
        let artifact = artifact_name_from_path(binary_path)?;
        let matched = self
            .entries
            .iter()
            .find(|entry| {
                entry.artifact_name == artifact
                    && label_matches_target(label, &entry.target.kind)
                    && entry.src_rel == src_path
            })
            .or_else(|| {
                self.entries.iter().find(|entry| {
                    entry.artifact_name == artifact && label_matches_target(label, &entry.target.kind)
                })
            });
        if let Some(entry) = matched {
            return Some(entry.target.clone());
        }
        Some(RustTarget {
            package: artifact.clone(),
            kind: fallback_kind.to_string(),
            name: artifact,
        })
    }
}

fn normalize_target_kind(kinds: &[&str]) -> Option<&'static str> {
    if kinds.iter().any(|kind| {
        matches!(
            *kind,
            "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
        )
    }) {
        Some("lib")
    } else if kinds.iter().any(|kind| *kind == "bin") {
        Some("bin")
    } else if kinds.iter().any(|kind| *kind == "test") {
        Some("test")
    } else if kinds.iter().any(|kind| *kind == "bench") {
        Some("bench")
    } else if kinds.iter().any(|kind| *kind == "example") {
        Some("example")
    } else {
        None
    }
}

fn label_kind(label: &str) -> Option<&'static str> {
    match label {
        "unittests" => Some("lib"),
        "tests" => Some("test"),
        "benches" => Some("bench"),
        "examples" => Some("example"),
        _ => None,
    }
}

fn label_matches_target(label: &str, kind: &str) -> bool {
    match label {
        "unittests" => kind == "lib" || kind == "bin",
        "tests" => kind == "test",
        "benches" => kind == "bench",
        "examples" => kind == "example",
        _ => false,
    }
}

fn normalize_text(text: &str) -> String {
    text.replace('\\', "/")
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn artifact_name_from_path(binary_path: &str) -> Option<String> {
    let file = binary_path.rsplit(['/', '\\']).next()?.trim();
    if file.is_empty() {
        return None;
    }
    let stem = if file.len() > 4 && file[file.len() - 4..].eq_ignore_ascii_case(".exe") {
        &file[..file.len() - 4]
    } else {
        file
    };
    let base = match stem.rsplit_once('-') {
        Some((prefix, suffix))
            if !prefix.is_empty()
                && suffix.len() >= 8
                && suffix.chars().all(|ch| ch.is_ascii_hexdigit()) =>
        {
            prefix
        }
        _ => stem,
    };
    Some(base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn two_crate_metadata() -> Value {
        json!({
            "packages": [
                {
                    "name": "a",
                    "manifest_path": "C:/ws/a/Cargo.toml",
                    "targets": [
                        {"name": "a", "kind": ["lib"], "src_path": "C:/ws/a/src/lib.rs"},
                        {"name": "pty", "kind": ["test"], "src_path": "C:/ws/a/tests/pty.rs"}
                    ]
                },
                {
                    "name": "b",
                    "manifest_path": "C:/ws/b/Cargo.toml",
                    "targets": [
                        {"name": "b", "kind": ["lib"], "src_path": "C:/ws/b/src/lib.rs"}
                    ]
                }
            ]
        })
    }

    #[test]
    fn resolves_running_line_to_test_target() {
        let map = TargetMap::from_metadata(&two_crate_metadata());
        let target = map
            .resolve_line("     Running tests\\pty.rs (target\\debug\\deps\\pty-abcdef0123456789.exe)")
            .unwrap();
        assert_eq!(
            target,
            RustTarget {
                package: "a".into(),
                kind: "test".into(),
                name: "pty".into()
            }
        );
        let doc = map.resolve_line("   Doc-tests b").unwrap();
        assert_eq!(doc.package, "b");
        assert_eq!(doc.kind, "doc");
    }
}
