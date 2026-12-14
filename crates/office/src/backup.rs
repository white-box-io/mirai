//! Local backups: `<backup root>/<project>/<yyyy-mm-dd>/<HH-MM-SS>/<relative path>`, tree kept, nothing overwritten.

use anyhow::Result;
use std::path::{Path, PathBuf};

use crate::Connection;

/// `2026-11-22\13-40-30` in local time.
pub fn timestamp_folder() -> PathBuf {
    let now = chrono::Local::now();
    PathBuf::from(now.format("%Y-%m-%d").to_string()).join(now.format("%H-%M-%S").to_string())
}

pub struct BackupResult {
    pub folder: PathBuf,
    /// (file as given, where it was copied). Files that do not exist locally are skipped.
    pub copied: Vec<(String, PathBuf)>,
    pub skipped: Vec<String>,
}

/// Copies each existing local file into one new timestamped backup folder.
pub fn backup_files(connection: &Connection, files: &[String]) -> Result<BackupResult> {
    let folder = connection.backup_root().join(&connection.name).join(timestamp_folder());
    let mut result = BackupResult { folder: folder.clone(), copied: Vec::new(), skipped: Vec::new() };
    for file in files {
        let local = connection.local_path(file);
        if !local.is_file() {
            result.skipped.push(file.clone());
            continue;
        }
        let target = folder.join(connection.relative_path(file)?);
        copy_with_folders(&local, &target)?;
        result.copied.push((file.clone(), target));
    }
    Ok(result)
}

pub fn copy_with_folders(source: &Path, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(source, target)?;
    Ok(())
}

/// Every backup of one file, oldest first: (date, time, path).
pub fn list_backups(connection: &Connection, file: &str) -> Result<Vec<(String, String, PathBuf)>> {
    let relative = connection.relative_path(file)?;
    let project_folder = connection.backup_root().join(&connection.name);
    let mut found = Vec::new();
    let Ok(dates) = std::fs::read_dir(&project_folder) else { return Ok(found) };
    let mut dates: Vec<_> = dates.flatten().filter(|entry| entry.path().is_dir()).collect();
    dates.sort_by_key(|entry| entry.file_name());
    for date in dates {
        let Ok(times) = std::fs::read_dir(date.path()) else { continue };
        let mut times: Vec<_> = times.flatten().collect();
        times.sort_by_key(|entry| entry.file_name());
        for time in times {
            let candidate = time.path().join(&relative);
            if candidate.is_file() {
                found.push((date.file_name().to_string_lossy().into_owned(), time.file_name().to_string_lossy().into_owned(), candidate));
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_copies_into_a_timestamped_tree() {
        let root = std::env::temp_dir().join(format!("mirai-backup-test-{}", std::process::id()));
        let project = root.join("project");
        std::fs::create_dir_all(project.join("admin")).unwrap();
        std::fs::write(project.join("admin").join("a.php"), "one").unwrap();
        let connection = Connection {
            name: "demo".into(),
            local_root: project.to_string_lossy().into_owned(),
            backup_root: root.join("backups").to_string_lossy().into_owned(),
            ..Default::default()
        };
        let result = backup_files(&connection, &["admin/a.php".into(), "missing.php".into()]).unwrap();
        assert_eq!(result.copied.len(), 1);
        assert_eq!(result.skipped, vec!["missing.php".to_string()]);
        assert_eq!(std::fs::read_to_string(&result.copied[0].1).unwrap(), "one");
        assert_eq!(list_backups(&connection, "admin/a.php").unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }
}
