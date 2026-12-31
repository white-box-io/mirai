//! VS Code extensions installed under `~/.mirai/vscode-extensions/<publisher.name>/`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::http::get_bytes;
use crate::manifest::{InstalledExtension, read_extension};
use crate::openvsx::{latest, split_id};
use crate::vsix::extract_extension_folder;

/// Where VS Code extensions are installed.
pub fn vscode_extensions_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("vscode-extensions"))
}

/// Downloads the newest version from Open VSX and installs it, replacing an older one.
pub fn install(id: &str) -> Result<InstalledExtension> {
    let root = vscode_extensions_root().context("could not find your home folder")?;
    split_id(id)?;
    let (listing, download) = latest(id)?;
    let bytes = get_bytes(&download, &[])?;
    install_vsix(&root, id, &listing.version, &bytes)
}

/// Unpacks a VSIX into `<root>/<id>`. Nothing is left half-written when it fails.
pub fn install_vsix(root: &Path, id: &str, version: &str, vsix: &[u8]) -> Result<InstalledExtension> {
    install_vsix_from(root, id, version, vsix, "open-vsx")
}

/// Same as `install_vsix`, recording where the VSIX came from in `.mirai-source.json`.
pub(crate) fn install_vsix_from(root: &Path, id: &str, version: &str, vsix: &[u8], source_name: &str) -> Result<InstalledExtension> {
    split_id(id)?;
    let partial = root.join(format!("{id}.partial"));
    let target = root.join(id);
    remove_if_present(&partial)?;
    let unpacked = extract_extension_folder(vsix, &partial).and_then(|()| {
        let source = serde_json::json!({"id": id, "version": version, "source": source_name});
        std::fs::write(partial.join(".mirai-source.json"), serde_json::to_vec_pretty(&source)?)?;
        read_extension(&partial).context("the extension has no readable package.json")
    });
    if let Err(error) = unpacked {
        remove_if_present(&partial).ok();
        return Err(error);
    }
    // An update replaces a folder the extension's own programs may still run from.
    if let Err(error) = crate::remove::remove_folder(&target) {
        remove_if_present(&partial).ok();
        return Err(error).with_context(|| format!("{id} is still in use; restart Mirai and try again"));
    }
    // A reinstall of an extension whose removal was pending keeps the new copy.
    if let Err(error) = crate::remove::set_pending(root, id, false) {
        remove_if_present(&partial).ok();
        return Err(error);
    }
    std::fs::rename(&partial, &target).with_context(|| format!("moving the extension into {}", target.display()))?;
    read_extension(&target)
}

/// Every installed extension that is not disabled, sorted by id: what Mirai loads.
pub fn installed() -> Vec<InstalledExtension> {
    let disabled = crate::disabled::disabled_ids();
    installed_all().into_iter().filter(|extension| !disabled.contains(&extension.id.to_lowercase())).collect()
}

/// Every installed extension, disabled ones too, sorted by id: what the Extensions page lists.
pub fn installed_all() -> Vec<InstalledExtension> {
    vscode_extensions_root().map(|root| installed_in(&root)).unwrap_or_default()
}

/// Every extension installed under `root`, sorted by id. Broken ones are skipped, and so are ones removed while
/// their files were in use (they are deleted on the next start).
pub fn installed_in(root: &Path) -> Vec<InstalledExtension> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    let pending: Vec<String> = crate::remove::pending_ids(root).iter().map(|id| id.to_lowercase()).collect();
    let mut extensions: Vec<InstalledExtension> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("package.json").is_file())
        .filter(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| split_id(name).is_ok() && !pending.contains(&name.to_lowercase())))
        .filter_map(|path| match read_extension(&path) {
            Ok(extension) => Some(extension),
            Err(error) => {
                eprintln!("mirai: skipped VS Code extension {}: {error:#}", path.display());
                None
            }
        })
        .collect();
    extensions.sort_by(|a, b| a.id.cmp(&b.id));
    extensions
}

fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error).with_context(|| format!("removing {}", path.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder;
    use crate::vsix::write_stored;

    #[test]
    fn installs_replaces_and_lists() {
        let root = test_folder("install");
        let first = write_stored(&[("extension/package.json", br#"{"name": "x", "version": "1.0.0"}"#)]);
        let second = write_stored(&[("extension/package.json", br#"{"name": "x", "version": "2.0.0"}"#)]);
        install_vsix(&root, "pub.x", "1.0.0", &first).unwrap();
        let extension = install_vsix(&root, "pub.x", "2.0.0", &second).unwrap();
        std::fs::create_dir_all(root.join("pub.y.partial")).unwrap();
        std::fs::write(root.join("pub.y.partial").join("package.json"), "{}").unwrap();
        let listed = installed_in(&root);
        let source = root.join("pub.x").join(".mirai-source.json").is_file();
        std::fs::remove_dir_all(&root).ok();

        assert_eq!(extension.version, "2.0.0");
        assert_eq!(listed.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["pub.x"]);
        assert!(source);
    }

    #[test]
    fn a_broken_vsix_leaves_nothing_behind() {
        let root = test_folder("install-broken");
        let no_manifest = write_stored(&[("extension/readme.md", b"hi")]);
        assert!(install_vsix(&root, "pub.z", "1.0.0", &no_manifest).is_err());
        let left = (root.join("pub.z").exists(), root.join("pub.z.partial").exists());
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(left, (false, false));
    }

    #[test]
    fn refuses_bad_ids() {
        let root = test_folder("install-id");
        assert!(install_vsix(&root, "../evil.x", "1", b"").is_err());
        std::fs::remove_dir_all(&root).ok();
    }
}
