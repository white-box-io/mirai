//! Turns an import named in a file (`scan::import_specs`) into the project file it points at.
//! Only local files: packages from outside the project are never followed.

use std::collections::{HashMap, HashSet};

const SCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte", "php", "css", "scss", "html"];

pub struct Resolver<'a> {
    files: HashSet<&'a str>,
    by_name: HashMap<String, Vec<&'a str>>,
}

impl<'a> Resolver<'a> {
    pub fn new(files: impl IntoIterator<Item = &'a str>) -> Self {
        let files: HashSet<&str> = files.into_iter().collect();
        let mut by_name: HashMap<String, Vec<&str>> = HashMap::new();
        for file in &files {
            by_name.entry(file.rsplit('/').next().unwrap_or(file).to_ascii_lowercase()).or_default().push(file);
        }
        Resolver { files, by_name }
    }

    pub fn resolve(&self, from: &str, spec: &str) -> Option<&'a str> {
        let (kind, value) = spec.split_once(':')?;
        match kind {
            "mod" => self.rust_mod(from, value),
            "rs" => self.rust_use(from, value),
            "rel" => self.relative(from, value),
            "ns" => self.by_suffix(&value.split('\\').collect::<Vec<_>>(), "php"),
            "py" => self.python(from, value),
            _ => None,
        }
    }

    fn first(&self, candidates: impl IntoIterator<Item = String>) -> Option<&'a str> {
        candidates.into_iter().find_map(|candidate| self.files.get(candidate.as_str()).copied())
    }

    fn rust_mod(&self, from: &str, name: &str) -> Option<&'a str> {
        let (dir, stem) = (parent(from), stem(from));
        let nested = [join(dir, &format!("{stem}/{name}.rs")), join(dir, &format!("{stem}/{name}/mod.rs"))];
        let beside = [join(dir, &format!("{name}.rs")), join(dir, &format!("{name}/mod.rs"))];
        if matches!(stem, "mod" | "lib" | "main") { self.first(beside.into_iter().chain(nested)) } else { self.first(nested.into_iter().chain(beside)) }
    }

    fn rust_use(&self, from: &str, path: &str) -> Option<&'a str> {
        let segments: Vec<&str> = path.split("::").collect();
        let from_crate = segments.first() == Some(&"crate");
        let (base, rest) = if from_crate {
            (self.crate_src(from)?, &segments[1..])
        } else {
            let supers = segments.iter().take_while(|segment| **segment == "super").count();
            let mut base = parent(from).to_string();
            for _ in 1..supers + usize::from(stem(from) == "mod") {
                base = parent(&base).to_string();
            }
            (base, &segments[supers..])
        };
        let found = (1..=rest.len()).rev().find_map(|count| {
            let module = join(&base, &rest[..count].join("/"));
            self.first([format!("{module}.rs"), format!("{module}/mod.rs")])
        });
        // `super::Item`: the item lives in the parent module's own file.
        found.or_else(|| if from_crate || base.is_empty() { None } else { self.first([format!("{base}.rs"), format!("{base}/mod.rs")]) })
    }

    /// `<package>/src` of the nearest folder above `from` holding a Cargo.toml.
    fn crate_src(&self, from: &str) -> Option<String> {
        let mut dir = parent(from);
        loop {
            if self.files.contains(join(dir, "Cargo.toml").as_str()) {
                return Some(join(dir, "src"));
            }
            if dir.is_empty() {
                return None;
            }
            dir = parent(dir);
        }
    }

    fn relative(&self, from: &str, spec: &str) -> Option<&'a str> {
        let bases = if let Some(from_root) = spec.strip_prefix('/') { vec![from_root.to_string()] } else { vec![join(parent(from), spec), spec.to_string()] };
        bases.iter().filter_map(|base| normalize(base)).find_map(|base| {
            let with_extension = SCRIPT_EXTENSIONS.iter().map(|extension| format!("{base}.{extension}"));
            let index = ["ts", "tsx", "js", "jsx"].iter().map(|extension| format!("{base}/index.{extension}"));
            self.first(std::iter::once(base.clone()).chain(with_extension).chain(index))
        })
    }

    fn python(&self, from: &str, module: &str) -> Option<&'a str> {
        let dots = module.chars().take_while(|character| *character == '.').count();
        let rest = module[dots..].replace('.', "/");
        if dots > 0 {
            let mut base = parent(from).to_string();
            for _ in 1..dots {
                base = parent(&base).to_string();
            }
            let module_path = join(&base, &rest);
            return self.first([format!("{module_path}.py"), format!("{module_path}/__init__.py"), parent(&module_path).to_string() + ".py"]);
        }
        let found = [String::new(), parent(from).to_string()].into_iter().find_map(|base| {
            let module_path = join(&base, &rest);
            self.first([format!("{module_path}.py"), format!("{module_path}/__init__.py")])
        });
        found.or_else(|| self.by_suffix(&module.split('.').collect::<Vec<_>>(), "py"))
    }

    /// The one file whose path ends with the most trailing segments (`App\Models\User` → `…/Models/User.php`).
    fn by_suffix(&self, segments: &[&str], extension: &str) -> Option<&'a str> {
        let last = segments.last()?;
        let candidates = self.by_name.get(&format!("{last}.{extension}").to_ascii_lowercase())?;
        let score = |file: &str| {
            let lower = file.to_ascii_lowercase();
            let mut parts = lower.trim_end_matches(&format!(".{extension}")).rsplit('/').collect::<Vec<_>>().into_iter();
            segments.iter().rev().take_while(|segment| parts.next() == Some(segment.to_ascii_lowercase().as_str())).count()
        };
        let best = candidates.iter().map(|file| score(file)).max()?;
        let mut winners = candidates.iter().filter(|file| score(file) == best);
        let winner = winners.next()?;
        winners.next().is_none().then_some(*winner)
    }
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(head, _)| head)
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(head, _)| head)
}

fn join(dir: &str, rest: &str) -> String {
    if dir.is_empty() { rest.to_string() } else { format!("{dir}/{rest}") }
}

/// Folds `.` and `..`; None when the path climbs above the project.
pub fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[&str] = &[
        "crates/a/Cargo.toml",
        "crates/a/src/lib.rs",
        "crates/a/src/store.rs",
        "crates/a/src/thread.rs",
        "crates/a/src/thread/turns.rs",
        "crates/a/src/net/mod.rs",
        "web/app.ts",
        "web/util/index.ts",
        "web/style.css",
        "src/Models/User.php",
        "src/Http/User.php",
        "includes/db.php",
        "tool/run.py",
        "tool/helpers.py",
    ];

    #[test]
    fn rust_modules_and_crate_paths() {
        let resolver = Resolver::new(FILES.iter().copied());
        assert_eq!(resolver.resolve("crates/a/src/lib.rs", "mod:store"), Some("crates/a/src/store.rs"));
        assert_eq!(resolver.resolve("crates/a/src/lib.rs", "mod:net"), Some("crates/a/src/net/mod.rs"));
        assert_eq!(resolver.resolve("crates/a/src/thread.rs", "mod:turns"), Some("crates/a/src/thread/turns.rs"));
        assert_eq!(resolver.resolve("crates/a/src/thread/turns.rs", "rs:crate::store::Store"), Some("crates/a/src/store.rs"));
        assert_eq!(resolver.resolve("crates/a/src/thread/turns.rs", "rs:super::Thread"), Some("crates/a/src/thread.rs"));
        assert_eq!(resolver.resolve("crates/a/src/thread/turns.rs", "rs:super::super::store::Store"), Some("crates/a/src/store.rs"));
    }

    #[test]
    fn scripts_php_and_python() {
        let resolver = Resolver::new(FILES.iter().copied());
        assert_eq!(resolver.resolve("web/app.ts", "rel:./util"), Some("web/util/index.ts"));
        assert_eq!(resolver.resolve("web/app.ts", "rel:./style.css"), Some("web/style.css"));
        assert_eq!(resolver.resolve("web/app.ts", "rel:../../outside"), None);
        assert_eq!(resolver.resolve("src/Models/User.php", "rel:includes/db.php"), Some("includes/db.php"));
        assert_eq!(resolver.resolve("index.php", "ns:App\\Models\\User"), Some("src/Models/User.php"));
        assert_eq!(resolver.resolve("index.php", "ns:Other\\User"), None);
        assert_eq!(resolver.resolve("tool/run.py", "py:.helpers"), Some("tool/helpers.py"));
        assert_eq!(resolver.resolve("tool/run.py", "py:tool.helpers"), Some("tool/helpers.py"));
    }
}
