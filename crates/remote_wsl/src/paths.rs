//! `\\wsl.localhost\<distro>\...` and `\\wsl$\<distro>\...` paths, both ways.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WslPath {
    pub distro: String,
    pub linux_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WslPathStyle {
    /// `\\wsl.localhost\<distro>\` (Windows 11 and newer Windows 10).
    Localhost,
    /// `\\wsl$\<distro>\` (older form, still works).
    Dollar,
}

const LOCALHOST: &str = r"\\wsl.localhost\";
const DOLLAR: &str = r"\\wsl$\";

/// True for a Windows path that points inside a WSL distro.
pub fn is_wsl_path(path: &str) -> bool {
    WslPath::parse(path).is_some()
}

impl WslPath {
    pub fn new(distro: impl Into<String>, linux_path: impl AsRef<Path>) -> Self {
        Self { distro: distro.into(), linux_path: linux_path.as_ref().to_path_buf() }
    }

    /// Reads either UNC form, with `\` or `/` separators and any letter case in the prefix.
    pub fn parse(path: &str) -> Option<Self> {
        let path = path.trim().replace('/', "\\");
        let rest = strip_prefix_ignore_case(&path, LOCALHOST).or_else(|| strip_prefix_ignore_case(&path, DOLLAR))?;
        let mut parts = rest.split('\\').filter(|part| !part.is_empty());
        let distro = parts.next()?.to_string();
        let linux = parts.collect::<Vec<_>>().join("/");
        Some(Self::new(distro, normalize_linux_path(&format!("/{linux}"))))
    }

    pub fn to_windows_path(&self, style: WslPathStyle) -> String {
        let prefix = match style {
            WslPathStyle::Localhost => LOCALHOST,
            WslPathStyle::Dollar => DOLLAR,
        };
        let linux = self.linux_path.to_string_lossy();
        let linux = linux.trim_start_matches('/').replace('/', "\\");
        format!("{prefix}{}\\{linux}", self.distro)
    }

    /// The Linux path as text with `/` separators, for passing to `wsl.exe --cd`.
    pub fn linux_str(&self) -> String {
        self.linux_path.to_string_lossy().replace('\\', "/")
    }
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// Resolves `.` and `..` without touching the disk. `..` never climbs above the root.
pub fn normalize_linux_path(path: &str) -> PathBuf {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if path.starts_with('/') { PathBuf::from(format!("/{joined}")) } else { PathBuf::from(joined) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_forms() {
        for text in [r"\\wsl.localhost\Ubuntu\home\me\proj", r"\\wsl$\Ubuntu\home\me\proj", "//wsl.localhost/Ubuntu/home/me/proj", r"\\WSL.LOCALHOST\Ubuntu\home\me\proj\"] {
            let wsl = WslPath::parse(text).unwrap();
            assert_eq!(wsl.distro, "Ubuntu");
            assert_eq!(wsl.linux_str(), "/home/me/proj");
        }
    }

    #[test]
    fn root_and_non_wsl_paths() {
        assert_eq!(WslPath::parse(r"\\wsl$\Ubuntu\").unwrap().linux_str(), "/");
        assert_eq!(WslPath::parse(r"\\wsl.localhost\Ubuntu").unwrap().linux_str(), "/");
        assert!(WslPath::parse(r"\\wsl$\").is_none());
        assert!(!is_wsl_path(r"C:\work\proj"));
        assert!(!is_wsl_path(r"\\server\share"));
    }

    #[test]
    fn round_trips() {
        for (text, style) in [(r"\\wsl.localhost\Ubuntu\home\me\proj", WslPathStyle::Localhost), (r"\\wsl$\Ubuntu\home\me\proj", WslPathStyle::Dollar)] {
            assert_eq!(WslPath::parse(text).unwrap().to_windows_path(style), text);
        }
        assert_eq!(WslPath::new("Ubuntu", "/").to_windows_path(WslPathStyle::Localhost), r"\\wsl.localhost\Ubuntu\");
    }

    #[test]
    fn normalizes_dots() {
        assert_eq!(normalize_linux_path("/home/me/../you"), PathBuf::from("/home/you"));
        assert_eq!(normalize_linux_path("/home/./me"), PathBuf::from("/home/me"));
        assert_eq!(normalize_linux_path("/../.."), PathBuf::from("/"));
        assert_eq!(normalize_linux_path("home/me"), PathBuf::from("home/me"));
    }
}
