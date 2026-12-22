//! SVG icons read from the user's extensions folders (`~/.mirai/vscode-extensions`, `~/.mirai/exthost/app`) and the
//! extension icon cache (`~/.mirai/cache/extension-icons`) through `disk:<path>`.

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const DISK_PREFIX: &str = "disk:";
pub(crate) const MAX_SVG_BYTES: u64 = 256 * 1024;

pub(crate) fn allowed_disk_path(raw: &str, extensions_root: &Path) -> Option<PathBuf> {
    let raw_path = raw.strip_prefix(DISK_PREFIX)?;
    if raw_path.contains("..") || !has_svg_extension(raw_path) {
        return None;
    }
    let canonical_path = fs::canonicalize(raw_path).ok()?;
    let canonical_root = fs::canonicalize(extensions_root).ok()?;
    canonical_path
        .starts_with(&canonical_root)
        .then_some(canonical_path)
}

pub(crate) fn load_disk_svg(raw: &str) -> Option<Vec<u8>> {
    let path = allowed_roots().into_iter().find_map(|root| allowed_disk_path(raw, &root))?;
    let size = fs::metadata(&path).ok()?.len();
    if size > MAX_SVG_BYTES {
        return None;
    }
    fs::read(&path).ok()
}

fn allowed_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return Vec::new();
    };
    let mirai_dir = PathBuf::from(home).join(".mirai");
    // The icon cache holds the tinted masks made from extensions' PNG activity icons (workspace `ext_icon_mask.rs`).
    vec![mirai_dir.join("vscode-extensions"), mirai_dir.join("exthost").join("app"), mirai_dir.join("cache").join("extension-icons")]
}

fn has_svg_extension(raw_path: &str) -> bool {
    Path::new(raw_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mirai-disk-assets-{name}-{}", std::process::id()));
        let _ = fs::create_dir_all(&root);
        root
    }

    fn write_file(path: &Path) {
        let written = fs::write(path, b"<svg/>");
        assert!(written.is_ok());
    }

    fn disk_raw(path: &Path) -> String {
        format!("{DISK_PREFIX}{}", path.display())
    }

    #[::core::prelude::v1::test]
    fn disk_assets_accepts_svg_inside_root() {
        let root = make_temp_root("ok");
        let icon = root.join("icon.svg");
        write_file(&icon);
        let expected = fs::canonicalize(&icon).ok();
        let found = allowed_disk_path(&disk_raw(&icon), &root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found, expected);
    }

    #[::core::prelude::v1::test]
    fn disk_assets_rejects_parent_dir_segments() {
        let root = make_temp_root("dotdot");
        let icon = root.join("icon.svg");
        write_file(&icon);
        let raw = format!("{DISK_PREFIX}{}/../icon.svg", root.display());
        let found = allowed_disk_path(&raw, &root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found, None);
    }

    #[::core::prelude::v1::test]
    fn disk_assets_rejects_non_svg_extension() {
        let root = make_temp_root("png");
        let icon = root.join("icon.png");
        write_file(&icon);
        let found = allowed_disk_path(&disk_raw(&icon), &root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found, None);
    }

    #[::core::prelude::v1::test]
    fn disk_assets_rejects_file_outside_root() {
        let root = make_temp_root("inside");
        let outside_dir = make_temp_root("outside");
        let outside_icon = outside_dir.join("icon.svg");
        write_file(&outside_icon);
        let found = allowed_disk_path(&disk_raw(&outside_icon), &root);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside_dir);
        assert_eq!(found, None);
    }

    #[::core::prelude::v1::test]
    fn disk_assets_rejects_missing_file() {
        let root = make_temp_root("missing");
        let missing = root.join("missing.svg");
        let found = allowed_disk_path(&disk_raw(&missing), &root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found, None);
    }
}
