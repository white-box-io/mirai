//! Installs a `.vsix` file picked from disk.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::install::{install_vsix_from, vscode_extensions_root};
use crate::manifest::InstalledExtension;
use crate::vsix::read_entry;

const SOURCE_VSIX_FILE: &str = "vsix";

/// Installs the VSIX at `path` under `~/.mirai/vscode-extensions`, replacing an older version.
pub fn install_vsix_file(path: &Path) -> Result<InstalledExtension> {
    let root = vscode_extensions_root().context("could not find your home folder")?;
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    install_vsix_bytes(&root, &bytes)
}

fn install_vsix_bytes(root: &Path, bytes: &[u8]) -> Result<InstalledExtension> {
    let (id, version) = identify(bytes)?;
    install_vsix_from(root, &id, &version, bytes, SOURCE_VSIX_FILE)
}

fn identify(bytes: &[u8]) -> Result<(String, String)> {
    let manifest = read_entry(bytes, "extension/package.json")?.context("this file has no extension/package.json, so it is not a VSIX")?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).context("extension/package.json is not valid JSON")?;
    let field = |name: &str| manifest.get(name).and_then(|value| value.as_str()).map(str::trim).filter(|value| !value.is_empty());
    let (Some(publisher), Some(name)) = (field("publisher"), field("name")) else {
        bail!("extension/package.json needs both a publisher and a name");
    };
    Ok((format!("{publisher}.{name}"), field("version").unwrap_or("0.0.0").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder;
    use crate::vsix::write_stored;

    #[test]
    fn installs_a_vsix_file_with_the_vsix_source() {
        let root = test_folder("install-file");
        let vsix = write_stored(&[("extension/package.json", br#"{"publisher": "pub", "name": "x", "version": "3.1.0"}"#)]);
        let extension = install_vsix_bytes(&root, &vsix).unwrap();
        let source = std::fs::read_to_string(root.join("pub.x").join(".mirai-source.json")).unwrap();
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(extension.id, "pub.x");
        assert_eq!(extension.version, "3.1.0");
        assert!(source.contains("\"vsix\""));
    }

    #[test]
    fn explains_a_missing_publisher_or_manifest() {
        let root = test_folder("install-file-bad");
        let no_publisher = write_stored(&[("extension/package.json", br#"{"name": "x"}"#)]);
        let no_manifest = write_stored(&[("extension/readme.md", b"hi")]);
        let publisher_error = install_vsix_bytes(&root, &no_publisher).unwrap_err().to_string();
        let manifest_error = install_vsix_bytes(&root, &no_manifest).unwrap_err().to_string();
        std::fs::remove_dir_all(&root).ok();
        assert!(publisher_error.contains("publisher"));
        assert!(manifest_error.contains("package.json"));
    }
}
