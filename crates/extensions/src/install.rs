use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::manifest::{Manifest, read_manifest};

const DOWNLOAD_URL: &str = "https://api.zed.dev/extensions";

pub fn extensions_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("extensions"))
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_')
}

fn is_safe_entry_path(path: &Path) -> bool {
    path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

pub fn installed_manifests(root: &Path) -> Vec<Manifest> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut manifests: Vec<Manifest> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().join("extension.toml").is_file())
        .filter_map(|entry| read_manifest(&entry.path()).ok().map(|manifest| fix_id(manifest, &entry.file_name().to_string_lossy())))
        .collect();
    manifests.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    manifests
}

fn fix_id(mut manifest: Manifest, folder_name: &str) -> Manifest {
    manifest.id = folder_name.to_string();
    manifest
}

pub fn install_extension(root: &Path, id: &str) -> Result<()> {
    if !is_valid_id(id) {
        bail!("bad extension id");
    }
    let url = format!("{DOWNLOAD_URL}/{id}/download?min_schema_version=0&max_schema_version=1");
    let archive = crate::http::get_bytes(&url, &[])?;
    unpack_archive(root, id, &archive)
}

pub fn unpack_archive(root: &Path, id: &str, archive: &[u8]) -> Result<()> {
    if !is_valid_id(id) {
        bail!("bad extension id");
    }
    let staging = root.join(format!(".installing-{id}"));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).context("could not create the extensions folder")?;
    let result = unpack_into(&staging, archive).and_then(|()| replace_folder(&staging, &root.join(id)));
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

fn unpack_into(folder: &Path, archive: &[u8]) -> Result<()> {
    let mut tarball = tar::Archive::new(GzDecoder::new(archive));
    for entry in tarball.entries().context("archive is not a tar.gz")? {
        let mut entry = entry.context("broken archive entry")?;
        let entry_path = entry.path().context("bad entry path")?.into_owned();
        if !is_safe_entry_path(&entry_path) {
            bail!("unsafe path in archive: {}", entry_path.display());
        }
        entry.unpack_in(folder).context("could not unpack a file")?;
    }
    if !folder.join("extension.toml").is_file() {
        bail!("archive has no extension.toml");
    }
    Ok(())
}

fn replace_folder(staging: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        fs::remove_dir_all(target).context("could not remove the old version")?;
    }
    fs::rename(staging, target).context("could not move the extension into place")
}

pub fn uninstall_extension(root: &Path, id: &str) -> Result<()> {
    if !is_valid_id(id) {
        bail!("bad extension id");
    }
    let target = root.join(id);
    if target.exists() {
        fs::remove_dir_all(&target).context("could not remove the extension")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;

    fn sample_archive() -> Vec<u8> {
        let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, text) in [("extension.toml", "id = \"sample\"\nname = \"Sample\"\nversion = \"1.0.0\"\n"), ("themes/a.json", "{}")] {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            builder.append_data(&mut header, name, text.as_bytes()).expect("append");
        }
        builder.into_inner().expect("tar").finish().expect("gzip")
    }

    fn test_root() -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or_default();
        std::env::temp_dir().join(format!("mirai-extensions-{}-{nanos}", std::process::id()))
    }

    #[::core::prelude::v1::test]
    fn installs_lists_and_uninstalls() {
        let root = test_root();
        unpack_archive(&root, "sample", &sample_archive()).expect("install");
        assert!(root.join("sample").join("themes").join("a.json").is_file());
        assert!(!root.join(".installing-sample").exists());
        let installed = installed_manifests(&root);
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].id, "sample");
        uninstall_extension(&root, "sample").expect("uninstall");
        assert!(installed_manifests(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[::core::prelude::v1::test]
    fn rejects_bad_ids_and_paths() {
        assert!(!is_valid_id("../evil"));
        assert!(!is_valid_id(""));
        assert!(is_valid_id("catppuccin-icons"));
        assert!(!is_safe_entry_path(Path::new("../x")));
        assert!(!is_safe_entry_path(Path::new("/etc/x")));
        assert!(is_safe_entry_path(Path::new("themes/a.json")));
        assert!(unpack_archive(&test_root(), "..", &[]).is_err());
    }
}
