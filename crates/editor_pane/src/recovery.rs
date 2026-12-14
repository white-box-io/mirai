use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn file_key(path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    path.to_string_lossy().hash(&mut hasher);
    format!("{:016x}.txt", hasher.finish())
}

pub fn save(path: &Path, text: &str) {
    let dir = paths::recovery_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let recovery_path = dir.join(file_key(path));
    let content = format!("{}\n---\n{}", path.to_string_lossy(), text);
    let _ = fs::write(recovery_path, content);
}

pub fn clear(path: &Path) {
    let recovery_path = paths::recovery_dir().join(file_key(path));
    let _ = fs::remove_file(recovery_path);
}

pub fn pending() -> Vec<(PathBuf, String)> {
    let dir = paths::recovery_dir();
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut results = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let Some((target_path_str, text)) = content.split_once("\n---\n") else {
            continue;
        };
        let target_path = PathBuf::from(target_path_str);
        let differs = match fs::read_to_string(&target_path) {
            Ok(disk_text) => disk_text != text,
            Err(_) => true,
        };
        if differs {
            results.push((target_path, text.to_string()));
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recovery_lifecycle() {
        let temp_dir = std::env::temp_dir().join(format!("mirai_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let _ = fs::create_dir_all(&temp_dir);
        // Set MIRAI_HOME for paths::mirai_dir()
        unsafe {
            std::env::set_var("MIRAI_HOME", &temp_dir);
        }

        let target_file = temp_dir.join("sample.txt");
        let initial_text = "hello world";

        // 1. save -> pending has it (file on disk doesn't exist yet)
        save(&target_file, initial_text);
        let items = pending();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, target_file);
        assert_eq!(items[0].1, initial_text);

        // 2. write the same text to the real file -> pending empty
        fs::write(&target_file, initial_text).unwrap();
        assert!(pending().is_empty());

        // 3. write different text to recovery -> pending has it
        save(&target_file, "modified text");
        assert_eq!(pending().len(), 1);

        // 4. clear -> recovery file gone
        clear(&target_file);
        assert!(pending().is_empty());
        let recovery_file = paths::recovery_dir().join(file_key(&target_file));
        assert!(!recovery_file.exists());

        // Clean up
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
