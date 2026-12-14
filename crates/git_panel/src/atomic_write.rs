//! Saves that cannot leave a half-written file: write `<file>.mirai-tmp` next to it, then rename over the target.

use std::io;
use std::path::{Path, PathBuf};

const TEMP_SUFFIX: &str = ".mirai-tmp";

fn temp_path_for(target: &Path) -> PathBuf {
    let mut name = target.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(TEMP_SUFFIX);
    target.with_file_name(name)
}

fn real_target(path: &Path) -> PathBuf {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink());
    if is_link { std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()) } else { path.to_path_buf() }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = real_target(path);
    let temp = temp_path_for(&target);
    if let Err(error) = std::fs::write(&temp, bytes).and_then(|()| std::fs::rename(&temp, &target)) {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn replaces_the_file_and_leaves_no_temp() {
        let folder = std::env::temp_dir().join(format!("mirai-git-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("conflict.txt");
        std::fs::write(&file, "<<<<<<< old").unwrap();
        write_atomic(&file, b"resolved").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "resolved");
        assert!(!temp_path_for(&file).exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
